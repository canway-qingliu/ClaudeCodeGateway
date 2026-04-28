use crate::types::*;
use axum::response::IntoResponse;
use std::collections::HashMap;

const MAX_TOOL_DESCRIPTION_CHARS: usize = 256;
const MAX_SCHEMA_DESCRIPTION_CHARS: usize = 80;
const MAX_OPENAI_MAX_TOKENS: u32 = 8192;

/// Convert an Anthropic Messages API request to an OpenAI Chat Completions request.
///
/// Applies model name mapping, extracts system prompts, converts content blocks
/// to plain strings, and drops Anthropic-only fields (top_k, metadata, etc.).
pub fn anthropic_to_openai_request(
    anthropic_req: AnthropicRequest,
    model_mapping: &HashMap<String, String>,
) -> Result<OpenAIRequest, AnthropicErrorResponse> {
    // Validate required fields (per D-06)
    if anthropic_req.model.is_empty() {
        return Err(invalid_request_error("model is required"));
    }
    if anthropic_req.messages.is_empty() {
        return Err(invalid_request_error(
            "messages is required and must not be empty",
        ));
    }

    // Model mapping: use mapped value if found, pass through original if not
    let model = model_mapping
        .get(&anthropic_req.model)
        .cloned()
        .unwrap_or(anthropic_req.model);

    // Build OpenAI messages vector
    let mut messages = Vec::new();

    // Extract system prompt if present and prepend as system role message
    if let Some(ref system) = anthropic_req.system {
        let system_text = extract_system_text(system);
        messages.push(OpenAIMessage {
            role: "system".to_string(),
            content: Some(system_text),
            tool_calls: None,
            tool_call_id: None,
        });
    }

    // Convert each Anthropic message
    for msg in &anthropic_req.messages {
        match &msg.content {
            AnthropicContent::Blocks(blocks) => {
                let mut text_parts: Vec<String> = Vec::new();
                let mut tool_result_msgs: Vec<OpenAIMessage> = Vec::new();
                let mut tool_calls: Vec<OpenAIToolCall> = Vec::new();

                for block in blocks {
                    if block.r#type == "tool_result" {
                        let tool_content = extract_tool_result_content(block);
                        tool_result_msgs.push(OpenAIMessage {
                            role: "tool".to_string(),
                            content: Some(tool_content),
                            tool_calls: None,
                            tool_call_id: block.tool_use_id.clone(),
                        });
                    } else if block.r#type == "tool_use" {
                        // Convert Anthropic tool_use blocks to OpenAI tool_calls on assistant messages
                        let arguments = block
                            .input
                            .as_ref()
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "{}".to_string());
                        tool_calls.push(OpenAIToolCall {
                            id: block.id.clone().unwrap_or_default(),
                            r#type: "function".to_string(),
                            function: OpenAIFunctionCall {
                                name: block.name.clone().unwrap_or_default(),
                                arguments,
                            },
                        });
                    } else if block.r#type == "text" {
                        if let Some(ref text) = block.text {
                            text_parts.push(text.clone());
                        }
                    } else {
                        tracing::warn!(
                            block_type = %block.r#type,
                            "Skipping unsupported content block in message conversion"
                        );
                    }
                }

                // Build the primary message for this Anthropic message
                let has_tool_results = !tool_result_msgs.is_empty();
                let has_tool_calls = !tool_calls.is_empty();
                let has_text = !text_parts.is_empty();

                if has_tool_calls {
                    // Assistant message with tool_calls: content is optional text, tool_calls array
                    let content = if has_text {
                        Some(text_parts.join(" "))
                    } else {
                        None
                    };
                    messages.push(OpenAIMessage {
                        role: msg.role.clone(),
                        content,
                        tool_calls: Some(tool_calls),
                        tool_call_id: None,
                    });
                } else if has_tool_results {
                    // User message with tool_results: emit tool role messages first
                    // then any text as a separate user message
                    for tr in tool_result_msgs {
                        messages.push(tr);
                    }
                    if has_text {
                        messages.push(OpenAIMessage {
                            role: msg.role.clone(),
                            content: Some(text_parts.join(" ")),
                            tool_calls: None,
                            tool_call_id: None,
                        });
                    }
                } else {
                    // No tool blocks, just concatenate text
                    messages.push(OpenAIMessage {
                        role: msg.role.clone(),
                        content: Some(text_parts.join(" ")),
                        tool_calls: None,
                        tool_call_id: None,
                    });
                }
            }
            AnthropicContent::String(s) => {
                messages.push(OpenAIMessage {
                    role: msg.role.clone(),
                    content: Some(s.clone()),
                    tool_calls: None,
                    tool_call_id: None,
                });
            }
        }
    }

    // Build stop sequences if present
    let stop = anthropic_req
        .stop_sequences
        .map(|seqs| StopSequences::Multiple(seqs));

    // Convert tool definitions if present (per D-11, D-12)
    let tools = anthropic_req.tools.map(|anthropic_tools| {
        anthropic_tools
            .into_iter()
            .map(|t| OpenAITool {
                r#type: "function".to_string(),
                function: OpenAIFunction {
                    name: t.name,
                    description: t.description.map(|mut description| {
                        truncate_string(&mut description, MAX_TOOL_DESCRIPTION_CHARS);
                        description
                    }),
                    parameters: sanitize_tool_schema(t.input_schema),
                },
            })
            .collect::<Vec<_>>()
    });

    // Convert tool_choice if present (per D-13)
    let tool_choice = anthropic_req.tool_choice.map(|tc| match tc {
        AnthropicToolChoice::Auto => OpenAIToolChoice::String("auto".to_string()),
        AnthropicToolChoice::Any => OpenAIToolChoice::String("required".to_string()),
        AnthropicToolChoice::Tool { name } => OpenAIToolChoice::Object {
            r#type: "function".to_string(),
            function: OpenAIToolChoiceFunction { name },
        },
    });

    Ok(OpenAIRequest {
        model,
        messages,
        max_tokens: anthropic_req
            .max_tokens
            .map(|tokens| tokens.min(MAX_OPENAI_MAX_TOKENS)),
        temperature: anthropic_req.temperature,
        top_p: anthropic_req.top_p,
        stop,
        stream: anthropic_req.stream,
        tools,
        tool_choice,
    })
}

/// Extract text content from an Anthropic content field.
///
/// Handles both shorthand string content and content block arrays.
/// For block arrays, concatenates all text blocks and logs warnings
/// for non-text blocks (per D-13).
fn extract_text_content(content: &AnthropicContent) -> String {
    match content {
        AnthropicContent::String(s) => s.clone(),
        AnthropicContent::Blocks(blocks) => {
            let mut result = String::new();
            for block in blocks {
                if block.r#type == "text" {
                    if let Some(ref text) = block.text {
                        if !result.is_empty() {
                            result.push(' ');
                        }
                        result.push_str(text);
                    }
                } else {
                    tracing::warn!(
                        block_type = %block.r#type,
                        "Skipping non-text content block (not yet supported)"
                    );
                }
            }
            result
        }
    }
}

/// Extract text from the Anthropic system field.
///
/// Handles both string and text block array forms.
fn extract_system_text(system: &AnthropicSystemContent) -> String {
    match system {
        AnthropicSystemContent::String(s) => s.clone(),
        AnthropicSystemContent::Blocks(blocks) => {
            let mut result = String::new();
            for block in blocks {
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push_str(&block.text);
            }
            result
        }
    }
}

/// Extract text content from a tool_result content block.
///
/// The `content` field can be a string or an array of text blocks.
/// Returns a plain text string suitable for the OpenAI tool role message.
fn extract_tool_result_content(block: &AnthropicContentBlock) -> String {
    match &block.content {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(arr)) => {
            let mut result = String::new();
            for item in arr {
                if let Some(obj) = item.as_object() {
                    if obj.get("type").and_then(|v| v.as_str()) == Some("text") {
                        if let Some(text) = obj.get("text").and_then(|v| v.as_str()) {
                            if !result.is_empty() {
                                result.push(' ');
                            }
                            result.push_str(text);
                        }
                    }
                }
            }
            result
        }
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn sanitize_tool_schema(schema: serde_json::Value) -> serde_json::Value {
    let mut schema = schema;
    sanitize_schema_value(&mut schema);
    if schema.is_object() {
        schema
    } else {
        serde_json::json!({ "type": "object" })
    }
}

fn sanitize_schema_value(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            fold_string_union(map, "anyOf");
            fold_string_union(map, "oneOf");

            if let Some(serde_json::Value::String(description)) = map.get_mut("description") {
                truncate_string(description, MAX_SCHEMA_DESCRIPTION_CHARS);
            }

            if let Some(const_value) = map.remove("const") {
                map.entry("enum".to_string())
                    .or_insert_with(|| serde_json::Value::Array(vec![const_value]));
            }

            for key in [
                "$schema",
                "$id",
                "$defs",
                "$comment",
                "$ref",
                "definitions",
                "additionalProperties",
                "propertyNames",
                "unevaluatedProperties",
                "dependentSchemas",
                "dependentRequired",
                "patternProperties",
                "if",
                "then",
                "else",
                "not",
                "allOf",
                "contains",
                "minContains",
                "maxContains",
                "format",
                "pattern",
                "minLength",
                "maxLength",
                "minimum",
                "maximum",
                "exclusiveMinimum",
                "exclusiveMaximum",
                "multipleOf",
                "minItems",
                "maxItems",
                "uniqueItems",
                "default",
                "examples",
                "deprecated",
                "readOnly",
                "writeOnly",
            ] {
                map.remove(key);
            }

            for child in map.values_mut() {
                sanitize_schema_value(child);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                sanitize_schema_value(item);
            }
        }
        _ => {}
    }
}

fn truncate_string(value: &mut String, max_chars: usize) {
    if value.chars().count() > max_chars {
        *value = value.chars().take(max_chars).collect();
    }
}

fn fold_string_union(map: &mut serde_json::Map<String, serde_json::Value>, key: &str) {
    let Some(serde_json::Value::Array(options)) = map.remove(key) else {
        return;
    };

    let mut enum_values = Vec::new();
    for option in options {
        let serde_json::Value::Object(option_map) = option else {
            return;
        };

        if let Some(value) = option_map.get("const").and_then(|value| value.as_str()) {
            let value = serde_json::Value::String(value.to_string());
            if !enum_values.contains(&value) {
                enum_values.push(value);
            }
            continue;
        }

        let Some(serde_json::Value::Array(values)) = option_map.get("enum") else {
            return;
        };

        for value in values {
            let Some(value) = value.as_str() else {
                return;
            };
            let value = serde_json::Value::String(value.to_string());
            if !enum_values.contains(&value) {
                enum_values.push(value);
            }
        }
    }

    if !enum_values.is_empty() {
        map.insert(
            "type".to_string(),
            serde_json::Value::String("string".to_string()),
        );
        map.insert("enum".to_string(), serde_json::Value::Array(enum_values));
    }
}

/// Create a standard Anthropic invalid_request_error response.
pub fn invalid_request_error(msg: &str) -> AnthropicErrorResponse {
    AnthropicErrorResponse {
        r#type: "error".to_string(),
        error: AnthropicErrorDetail {
            r#type: "invalid_request_error".to_string(),
            message: msg.to_string(),
        },
    }
}

/// Convert an OpenAI Chat Completions response to an Anthropic Messages API response.
///
/// Maps finish_reason to stop_reason, converts content format, maps usage metrics,
/// and generates a synthetic Anthropic-format message ID.
pub fn openai_to_anthropic_response(
    openai: &OpenAIResponse,
    request_model: &str,
) -> AnthropicResponse {
    // Extract first choice; if empty choices, return response with empty content
    let (content, stop_reason) = if let Some(choice) = openai.choices.first() {
        let mut content_blocks: Vec<AnthropicContentBlock> = Vec::new();

        // Add text content block first if present (per D-14: text before tool_use)
        if let Some(text) = &choice.message.content {
            if !text.is_empty() {
                content_blocks.push(AnthropicContentBlock {
                    r#type: "text".to_string(),
                    text: Some(text.clone()),
                    id: None,
                    name: None,
                    input: None,
                    tool_use_id: None,
                    content: None,
                });
            }
        }

        // Convert tool_calls to tool_use content blocks (per D-14, D-15, D-16)
        if let Some(ref tool_calls) = choice.message.tool_calls {
            for call in tool_calls {
                // Parse arguments JSON string to Value (per D-15)
                let input: serde_json::Value = serde_json::from_str(&call.function.arguments)
                    .unwrap_or_else(|e| {
                        tracing::warn!(
                            tool_call_id = %call.id,
                            tool_name = %call.function.name,
                            error = %e,
                            "Failed to parse tool_call arguments as JSON, using empty object"
                        );
                        serde_json::Value::Object(serde_json::Map::new())
                    });

                content_blocks.push(AnthropicContentBlock {
                    r#type: "tool_use".to_string(),
                    text: None,
                    id: Some(call.id.clone()),
                    name: Some(call.function.name.clone()),
                    input: Some(input),
                    tool_use_id: None,
                    content: None,
                });
            }
        }

        let stop_reason = map_stop_reason(choice.finish_reason.as_deref());
        (content_blocks, stop_reason)
    } else {
        (vec![], Some("end_turn".to_string()))
    };

    // Map usage metrics
    let usage = AnthropicUsage {
        input_tokens: openai.usage.prompt_tokens,
        output_tokens: openai.usage.completion_tokens,
    };

    // Generate synthetic Anthropic message ID
    let id = format!("msg_{}", generate_message_id());

    AnthropicResponse {
        id,
        r#type: "message".to_string(),
        role: "assistant".to_string(),
        content,
        model: request_model.to_string(),
        stop_reason,
        stop_sequence: None,
        usage,
    }
}

/// Map OpenAI finish_reason to Anthropic stop_reason (per D-17).
fn map_stop_reason(reason: Option<&str>) -> Option<String> {
    match reason {
        Some("stop") | None => Some("end_turn".to_string()),
        Some("length") => Some("max_tokens".to_string()),
        Some("tool_calls") => Some("tool_use".to_string()),
        Some("content_filter") => {
            tracing::warn!("content_filter finish_reason mapped to end_turn");
            Some("end_turn".to_string())
        }
        Some(other) => {
            tracing::warn!("unknown finish_reason: {}", other);
            Some("end_turn".to_string())
        }
    }
}

/// Generate a unique message ID for Anthropic response format.
fn generate_message_id() -> String {
    format!(
        "{:024x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

/// Convert an OpenAI error response body to an Anthropic error response.
///
/// Maps HTTP status codes to Anthropic error types per D-14.
/// Handles both parseable OpenAI error JSON and malformed bodies.
pub fn openai_error_to_anthropic(status: u16, openai_body: &str) -> AnthropicErrorResponse {
    // Try to extract the error message from OpenAI format
    let message = if let Ok(openai_err) = serde_json::from_str::<OpenAIErrorResponse>(openai_body) {
        openai_err.error.message
    } else {
        "Backend returned an error".to_string()
    };

    // Map HTTP status to Anthropic error type
    let error_type = match status {
        400 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        429 => "rate_limit_error",
        500..=599 => "api_error",
        _ => "api_error",
    };

    AnthropicErrorResponse {
        r#type: "error".to_string(),
        error: AnthropicErrorDetail {
            r#type: error_type.to_string(),
            message,
        },
    }
}

/// Create an Anthropic api_error for backend unreachable scenarios (per D-16).
pub fn backend_unreachable_error(msg: &str) -> AnthropicErrorResponse {
    AnthropicErrorResponse {
        r#type: "error".to_string(),
        error: AnthropicErrorDetail {
            r#type: "api_error".to_string(),
            message: msg.to_string(),
        },
    }
}

/// Serialize an Anthropic error into an Axum response with the given HTTP status code.
pub fn anthropic_error_response(
    error: &AnthropicErrorResponse,
    status: axum::http::StatusCode,
) -> axum::response::Response {
    let body = serde_json::to_string(error).unwrap_or_else(|_| {
        r#"{"type":"error","error":{"type":"api_error","message":"Internal serialization error"}}"#.to_string()
    });
    (
        status,
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basic_request() -> AnthropicRequest {
        AnthropicRequest {
            model: "claude-sonnet-4-20250514".to_string(),
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::String("Hello".to_string()),
            }],
            max_tokens: Some(1024),
            system: None,
            temperature: None,
            top_p: None,
            top_k: None,
            stop_sequences: None,
            stream: None,
            metadata: None,
            tools: None,
            tool_choice: None,
        }
    }

    #[test]
    fn test_basic_text_request() {
        let req = basic_request();
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.model, "claude-sonnet-4-20250514");
        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].role, "user");
        assert_eq!(result.messages[0].content, Some("Hello".to_string()));
        assert_eq!(result.max_tokens, Some(1024));
    }

    #[test]
    fn test_content_block_array() {
        let req = AnthropicRequest {
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::Blocks(vec![
                    AnthropicContentBlock {
                        r#type: "text".to_string(),
                        text: Some("Hello".to_string()),
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: None,
                        content: None,
                    },
                    AnthropicContentBlock {
                        r#type: "text".to_string(),
                        text: Some(" World".to_string()),
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: None,
                        content: None,
                    },
                ]),
            }],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].content, Some("Hello  World".to_string()));
    }

    #[test]
    fn test_system_prompt_string() {
        let req = AnthropicRequest {
            system: Some(AnthropicSystemContent::String(
                "You are helpful".to_string(),
            )),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 2);
        assert_eq!(result.messages[0].role, "system");
        assert_eq!(
            result.messages[0].content,
            Some("You are helpful".to_string())
        );
        assert_eq!(result.messages[1].role, "user");
    }

    #[test]
    fn test_system_prompt_array() {
        let req = AnthropicRequest {
            system: Some(AnthropicSystemContent::Blocks(vec![
                AnthropicTextBlock {
                    r#type: "text".to_string(),
                    text: "You are helpful.".to_string(),
                },
                AnthropicTextBlock {
                    r#type: "text".to_string(),
                    text: "Be concise.".to_string(),
                },
            ])),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 2);
        assert_eq!(result.messages[0].role, "system");
        assert_eq!(
            result.messages[0].content,
            Some("You are helpful. Be concise.".to_string())
        );
    }

    #[test]
    fn test_multi_turn_conversation() {
        let req = AnthropicRequest {
            messages: vec![
                AnthropicMessage {
                    role: "user".to_string(),
                    content: AnthropicContent::String("What is 2+2?".to_string()),
                },
                AnthropicMessage {
                    role: "assistant".to_string(),
                    content: AnthropicContent::String("4".to_string()),
                },
                AnthropicMessage {
                    role: "user".to_string(),
                    content: AnthropicContent::String("And 3+3?".to_string()),
                },
            ],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 3);
        assert_eq!(result.messages[0].role, "user");
        assert_eq!(result.messages[1].role, "assistant");
        assert_eq!(result.messages[2].role, "user");
        assert_eq!(result.messages[0].content, Some("What is 2+2?".to_string()));
        assert_eq!(result.messages[1].content, Some("4".to_string()));
        assert_eq!(result.messages[2].content, Some("And 3+3?".to_string()));
    }

    #[test]
    fn test_model_mapping() {
        let req = basic_request();
        let mut mapping = HashMap::new();
        mapping.insert("claude-sonnet-4-20250514".to_string(), "gpt-4o".to_string());
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.model, "gpt-4o");
    }

    #[test]
    fn test_model_unmapped() {
        let req = basic_request();
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.model, "claude-sonnet-4-20250514");
    }

    #[test]
    fn test_missing_model_error() {
        let req = AnthropicRequest {
            model: "".to_string(),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping);

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.r#type, "error");
        assert_eq!(err.error.r#type, "invalid_request_error");
    }

    #[test]
    fn test_empty_messages_error() {
        let req = AnthropicRequest {
            messages: vec![],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping);

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.error.r#type, "invalid_request_error");
    }

    #[test]
    fn test_non_text_blocks_skipped() {
        let req = AnthropicRequest {
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::Blocks(vec![
                    AnthropicContentBlock {
                        r#type: "image".to_string(),
                        text: None,
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: None,
                        content: None,
                    },
                    AnthropicContentBlock {
                        r#type: "text".to_string(),
                        text: Some("Hello".to_string()),
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: None,
                        content: None,
                    },
                ]),
            }],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        // Only text block extracted, image block skipped without panic
        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].content, Some("Hello".to_string()));
    }

    #[test]
    fn test_optional_fields_passthrough() {
        let req = AnthropicRequest {
            temperature: Some(0.5),
            top_p: Some(0.9),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.temperature, Some(0.5));
        assert_eq!(result.top_p, Some(0.9));
    }

    #[test]
    fn test_stop_sequences_mapped() {
        let req = AnthropicRequest {
            stop_sequences: Some(vec!["STOP".to_string()]),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        match result.stop {
            Some(StopSequences::Multiple(seqs)) => {
                assert_eq!(seqs, vec!["STOP"]);
            }
            _ => panic!("Expected stop sequences"),
        }
    }

    #[test]
    fn test_max_tokens_mapped() {
        let req = AnthropicRequest {
            max_tokens: Some(2048),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.max_tokens, Some(2048));
    }

    #[test]
    fn test_max_tokens_capped_for_backend_compatibility() {
        let req = AnthropicRequest {
            max_tokens: Some(32000),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.max_tokens, Some(MAX_OPENAI_MAX_TOKENS));
    }

    // ── Response conversion tests (Plan 02-02) ─────────────────────────────

    fn basic_openai_response() -> OpenAIResponse {
        OpenAIResponse {
            id: "chatcmpl-test123".to_string(),
            object: "chat.completion".to_string(),
            created: 1741569952,
            model: "gpt-4o".to_string(),
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: Some("Hello!".to_string()),
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
            }],
            usage: OpenAIUsage {
                prompt_tokens: 10,
                completion_tokens: 5,
                total_tokens: 15,
            },
        }
    }

    #[test]
    fn test_basic_response_conversion() {
        let openai = basic_openai_response();
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.r#type, "message");
        assert_eq!(result.role, "assistant");
        assert_eq!(result.content.len(), 1);
        assert_eq!(result.content[0].r#type, "text");
        assert_eq!(result.content[0].text, Some("Hello!".to_string()));
        assert_eq!(result.stop_reason, Some("end_turn".to_string()));
        assert!(result.id.starts_with("msg_"));
    }

    #[test]
    fn test_null_content_response() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content, vec![]);
    }

    #[test]
    fn test_length_finish_reason() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                finish_reason: Some("length".to_string()),
                ..basic_openai_response().choices.into_iter().next().unwrap()
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.stop_reason, Some("max_tokens".to_string()));
    }

    #[test]
    fn test_content_filter_finish_reason() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                finish_reason: Some("content_filter".to_string()),
                ..basic_openai_response().choices.into_iter().next().unwrap()
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.stop_reason, Some("end_turn".to_string()));
    }

    #[test]
    fn test_usage_mapping() {
        let openai = OpenAIResponse {
            usage: OpenAIUsage {
                prompt_tokens: 100,
                completion_tokens: 50,
                total_tokens: 150,
            },
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.usage.input_tokens, 100);
        assert_eq!(result.usage.output_tokens, 50);
    }

    #[test]
    fn test_response_id_format() {
        let openai = basic_openai_response();
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert!(result.id.starts_with("msg_"));
        // ID should be msg_ followed by 24 hex chars
        let id_part = &result.id[4..];
        assert_eq!(id_part.len(), 24);
        assert!(id_part.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_response_uses_original_model() {
        let openai = basic_openai_response();
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.model, "claude-sonnet-4-6");
        // Should NOT be the backend model from the OpenAI response
        assert_ne!(result.model, "gpt-4o");
    }

    #[test]
    fn test_empty_choices() {
        let openai = OpenAIResponse {
            choices: vec![],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content, vec![]);
        assert_eq!(result.stop_reason, Some("end_turn".to_string()));
    }

    // ── Tool conversion tests (Plan 03-01) ──────────────────────────────────

    #[test]
    fn test_tool_definition_conversion() {
        let req = AnthropicRequest {
            tools: Some(vec![AnthropicTool {
                name: "get_weather".to_string(),
                description: Some("Get weather for a location".to_string()),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "location": {"type": "string"}
                    },
                    "required": ["location"]
                }),
            }]),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        let tools = result.tools.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].r#type, "function");
        assert_eq!(tools[0].function.name, "get_weather");
        assert_eq!(
            tools[0].function.description,
            Some("Get weather for a location".to_string())
        );
        assert_eq!(tools[0].function.parameters["type"], "object");
        assert!(tools[0].function.parameters["properties"]["location"].is_object());
    }

    #[test]
    fn test_claude_code_tool_schema_sanitization() {
        let req = AnthropicRequest {
            tools: Some(vec![AnthropicTool {
                name: "TaskUpdate".to_string(),
                description: None,
                input_schema: serde_json::json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "additionalProperties": false,
                    "type": "object",
                    "properties": {
                        "metadata": {
                            "type": "object",
                            "description": "Arbitrary metadata to attach to the task",
                            "additionalProperties": {},
                            "propertyNames": { "type": "string" },
                            "default": {}
                        },
                        "status": {
                            "description": "New status for the task",
                            "anyOf": [
                                { "type": "string", "enum": ["pending", "in_progress", "completed"] },
                                { "type": "string", "const": "deleted" }
                            ]
                        }
                    },
                    "required": ["status"]
                }),
            }]),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();
        let tool = &result.tools.as_ref().unwrap()[0];
        let params = &tool.function.parameters;

        assert!(params.get("$schema").is_none());
        assert!(params.get("additionalProperties").is_none());
        assert!(tool.function.description.is_none());

        let metadata = &params["properties"]["metadata"];
        assert!(metadata.get("additionalProperties").is_none());
        assert!(metadata.get("propertyNames").is_none());
        assert!(metadata.get("default").is_none());

        let status = &params["properties"]["status"];
        assert!(status.get("anyOf").is_none());
        assert_eq!(status["type"], "string");
        assert_eq!(
            status["enum"],
            serde_json::json!(["pending", "in_progress", "completed", "deleted"])
        );

        let serialized = serde_json::to_value(tool).unwrap();
        assert!(serialized["function"].get("description").is_none());
    }

    #[test]
    fn test_tool_descriptions_are_truncated_for_backend_compatibility() {
        let req = AnthropicRequest {
            tools: Some(vec![AnthropicTool {
                name: "Bash".to_string(),
                description: Some("a".repeat(MAX_TOOL_DESCRIPTION_CHARS + 1)),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "b".repeat(MAX_SCHEMA_DESCRIPTION_CHARS + 1),
                            "minLength": 1,
                            "pattern": "^.+$"
                        }
                    },
                    "required": ["command"]
                }),
            }]),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();
        let tool = &result.tools.as_ref().unwrap()[0];
        let command = &tool.function.parameters["properties"]["command"];

        assert_eq!(
            tool.function.description.as_ref().unwrap().chars().count(),
            MAX_TOOL_DESCRIPTION_CHARS
        );
        assert_eq!(
            command["description"].as_str().unwrap().chars().count(),
            MAX_SCHEMA_DESCRIPTION_CHARS
        );
        assert!(command.get("minLength").is_none());
        assert!(command.get("pattern").is_none());
    }

    #[test]
    fn test_tool_choice_deserializes_anthropic_lowercase() {
        let req: AnthropicRequest = serde_json::from_value(serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 1024,
            "messages": [{"role": "user", "content": "Hello"}],
            "tool_choice": {"type": "tool", "name": "Read"}
        }))
        .unwrap();

        match req.tool_choice {
            Some(AnthropicToolChoice::Tool { name }) => assert_eq!(name, "Read"),
            _ => panic!("Expected AnthropicToolChoice::Tool"),
        }
    }

    #[test]
    fn test_tool_choice_auto() {
        let req = AnthropicRequest {
            tool_choice: Some(AnthropicToolChoice::Auto),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        match result.tool_choice {
            Some(OpenAIToolChoice::String(s)) => assert_eq!(s, "auto"),
            _ => panic!("Expected OpenAIToolChoice::String(\"auto\")"),
        }
    }

    #[test]
    fn test_tool_choice_any() {
        let req = AnthropicRequest {
            tool_choice: Some(AnthropicToolChoice::Any),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        match result.tool_choice {
            Some(OpenAIToolChoice::String(s)) => assert_eq!(s, "required"),
            _ => panic!("Expected OpenAIToolChoice::String(\"required\")"),
        }
    }

    #[test]
    fn test_tool_choice_specific_tool() {
        let req = AnthropicRequest {
            tool_choice: Some(AnthropicToolChoice::Tool {
                name: "get_weather".to_string(),
            }),
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        match result.tool_choice {
            Some(OpenAIToolChoice::Object { r#type, function }) => {
                assert_eq!(r#type, "function");
                assert_eq!(function.name, "get_weather");
            }
            _ => panic!("Expected OpenAIToolChoice::Object"),
        }
    }

    #[test]
    fn test_no_tools_no_tool_choice() {
        let req = basic_request();
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert!(result.tools.is_none());
        assert!(result.tool_choice.is_none());
    }

    #[test]
    fn test_tool_result_message_conversion() {
        let req = AnthropicRequest {
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::Blocks(vec![AnthropicContentBlock {
                    r#type: "tool_result".to_string(),
                    text: None,
                    id: None,
                    name: None,
                    input: None,
                    tool_use_id: Some("toolu_01A".to_string()),
                    content: Some(serde_json::Value::String("15C".to_string())),
                }]),
            }],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 1);
        assert_eq!(result.messages[0].role, "tool");
        assert_eq!(
            result.messages[0].tool_call_id,
            Some("toolu_01A".to_string())
        );
        assert_eq!(result.messages[0].content, Some("15C".to_string()));
    }

    #[test]
    fn test_tool_result_with_text_blocks() {
        let req = AnthropicRequest {
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::Blocks(vec![
                    AnthropicContentBlock {
                        r#type: "text".to_string(),
                        text: Some("Here is the result".to_string()),
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: None,
                        content: None,
                    },
                    AnthropicContentBlock {
                        r#type: "tool_result".to_string(),
                        text: None,
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: Some("toolu_01A".to_string()),
                        content: Some(serde_json::Value::String("15C".to_string())),
                    },
                ]),
            }],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        // Should have 2 messages: tool result + user text
        assert_eq!(result.messages.len(), 2);
        // First: tool result
        assert_eq!(result.messages[0].role, "tool");
        assert_eq!(
            result.messages[0].tool_call_id,
            Some("toolu_01A".to_string())
        );
        // Second: user text
        assert_eq!(result.messages[1].role, "user");
        assert_eq!(
            result.messages[1].content,
            Some("Here is the result".to_string())
        );
    }

    #[test]
    fn test_tool_calls_response_conversion() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_abc123".to_string(),
                        r#type: "function".to_string(),
                        function: OpenAIFunctionCall {
                            name: "get_weather".to_string(),
                            arguments: r#"{"location":"SF"}"#.to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content.len(), 1);
        assert_eq!(result.content[0].r#type, "tool_use");
        assert_eq!(result.content[0].id, Some("call_abc123".to_string()));
        assert_eq!(result.content[0].name, Some("get_weather".to_string()));
        assert_eq!(
            result.content[0].input,
            Some(serde_json::json!({"location": "SF"}))
        );
        assert_eq!(result.stop_reason, Some("tool_use".to_string()));
    }

    #[test]
    fn test_parallel_tool_calls() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: Some(vec![
                        OpenAIToolCall {
                            id: "call_001".to_string(),
                            r#type: "function".to_string(),
                            function: OpenAIFunctionCall {
                                name: "get_weather".to_string(),
                                arguments: r#"{"location":"SF"}"#.to_string(),
                            },
                        },
                        OpenAIToolCall {
                            id: "call_002".to_string(),
                            r#type: "function".to_string(),
                            function: OpenAIFunctionCall {
                                name: "get_time".to_string(),
                                arguments: r#"{"timezone":"PST"}"#.to_string(),
                            },
                        },
                    ]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content.len(), 2);
        assert_eq!(result.content[0].r#type, "tool_use");
        assert_eq!(result.content[0].id, Some("call_001".to_string()));
        assert_eq!(result.content[0].name, Some("get_weather".to_string()));
        assert_eq!(result.content[1].r#type, "tool_use");
        assert_eq!(result.content[1].id, Some("call_002".to_string()));
        assert_eq!(result.content[1].name, Some("get_time".to_string()));
    }

    #[test]
    fn test_tool_calls_arguments_parse_failure() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_bad".to_string(),
                        r#type: "function".to_string(),
                        function: OpenAIFunctionCall {
                            name: "broken_tool".to_string(),
                            arguments: "not valid json".to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content.len(), 1);
        assert_eq!(result.content[0].r#type, "tool_use");
        // Fallback to empty object
        assert_eq!(result.content[0].input, Some(serde_json::json!({})));
    }

    #[test]
    fn test_tool_calls_finish_reason() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_abc".to_string(),
                        r#type: "function".to_string(),
                        function: OpenAIFunctionCall {
                            name: "get_weather".to_string(),
                            arguments: "{}".to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.stop_reason, Some("tool_use".to_string()));
    }

    #[test]
    fn test_mixed_text_and_tool_calls() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: Some("Let me check the weather.".to_string()),
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_abc".to_string(),
                        r#type: "function".to_string(),
                        function: OpenAIFunctionCall {
                            name: "get_weather".to_string(),
                            arguments: r#"{"location":"SF"}"#.to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content.len(), 2);
        // Text block first
        assert_eq!(result.content[0].r#type, "text");
        assert_eq!(
            result.content[0].text,
            Some("Let me check the weather.".to_string())
        );
        // Then tool_use block
        assert_eq!(result.content[1].r#type, "tool_use");
        assert_eq!(result.content[1].name, Some("get_weather".to_string()));
    }

    #[test]
    fn test_tool_calls_with_empty_arguments() {
        let openai = OpenAIResponse {
            choices: vec![OpenAIChoice {
                index: 0,
                message: OpenAIResponseMessage {
                    role: "assistant".to_string(),
                    content: None,
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_empty".to_string(),
                        r#type: "function".to_string(),
                        function: OpenAIFunctionCall {
                            name: "no_args_tool".to_string(),
                            arguments: "{}".to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            ..basic_openai_response()
        };
        let result = openai_to_anthropic_response(&openai, "claude-sonnet-4-6");

        assert_eq!(result.content.len(), 1);
        assert_eq!(result.content[0].r#type, "tool_use");
        assert_eq!(result.content[0].input, Some(serde_json::json!({})));
    }

    #[test]
    fn test_tool_use_in_assistant_message() {
        // When Claude Code sends a multi-turn history where the assistant
        // previously made tool calls, those appear as tool_use content blocks
        // on the assistant message. They must convert to OpenAI tool_calls.
        let req = AnthropicRequest {
            messages: vec![
                AnthropicMessage {
                    role: "user".to_string(),
                    content: AnthropicContent::String("What's the weather?".to_string()),
                },
                AnthropicMessage {
                    role: "assistant".to_string(),
                    content: AnthropicContent::Blocks(vec![
                        AnthropicContentBlock {
                            r#type: "text".to_string(),
                            text: Some("Let me check.".to_string()),
                            id: None,
                            name: None,
                            input: None,
                            tool_use_id: None,
                            content: None,
                        },
                        AnthropicContentBlock {
                            r#type: "tool_use".to_string(),
                            text: None,
                            id: Some("toolu_01A".to_string()),
                            name: Some("get_weather".to_string()),
                            input: Some(serde_json::json!({"location": "SF"})),
                            tool_use_id: None,
                            content: None,
                        },
                    ]),
                },
                AnthropicMessage {
                    role: "user".to_string(),
                    content: AnthropicContent::Blocks(vec![AnthropicContentBlock {
                        r#type: "tool_result".to_string(),
                        text: None,
                        id: None,
                        name: None,
                        input: None,
                        tool_use_id: Some("toolu_01A".to_string()),
                        content: Some(serde_json::Value::String("15C sunny".to_string())),
                    }]),
                },
            ],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let result = anthropic_to_openai_request(req, &mapping).unwrap();

        assert_eq!(result.messages.len(), 3);

        // Message 0: user text
        assert_eq!(result.messages[0].role, "user");
        assert_eq!(
            result.messages[0].content,
            Some("What's the weather?".to_string())
        );

        // Message 1: assistant with tool_calls
        assert_eq!(result.messages[1].role, "assistant");
        assert_eq!(
            result.messages[1].content,
            Some("Let me check.".to_string())
        );
        let calls = result.messages[1].tool_calls.as_ref().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "toolu_01A");
        assert_eq!(calls[0].function.name, "get_weather");
        assert_eq!(calls[0].function.arguments, r#"{"location":"SF"}"#);

        // Message 2: tool result
        assert_eq!(result.messages[2].role, "tool");
        assert_eq!(
            result.messages[2].tool_call_id,
            Some("toolu_01A".to_string())
        );
        assert_eq!(result.messages[2].content, Some("15C sunny".to_string()));
    }

    #[test]
    fn test_openai_request_serialization_format() {
        // Verify max_tokens is used (widely compatible with third-party gateways)
        let req = AnthropicRequest {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(1024),
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: AnthropicContent::String("Hello".to_string()),
            }],
            ..basic_request()
        };
        let mapping = HashMap::new();
        let openai_req = anthropic_to_openai_request(req, &mapping).unwrap();
        let json = serde_json::to_string(&openai_req).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();

        // Should use max_tokens (widely compatible with third-party gateways)
        assert!(parsed.get("max_tokens").is_some());
        assert!(parsed.get("max_completion_tokens").is_none());
        assert_eq!(parsed["model"], "claude-sonnet-4-6");
        assert!(parsed["messages"].is_array());
    }

    // ── Error conversion tests (Plan 02-02) ────────────────────────────────

    #[test]
    fn test_error_400() {
        let body = r#"{"error":{"message":"Bad request","type":"invalid_request_error","param":null,"code":null}}"#;
        let result = openai_error_to_anthropic(400, body);

        assert_eq!(result.r#type, "error");
        assert_eq!(result.error.r#type, "invalid_request_error");
        assert_eq!(result.error.message, "Bad request");
    }

    #[test]
    fn test_error_401() {
        let body = r#"{"error":{"message":"Invalid API key","type":"authentication_error"}}"#;
        let result = openai_error_to_anthropic(401, body);

        assert_eq!(result.error.r#type, "authentication_error");
        assert_eq!(result.error.message, "Invalid API key");
    }

    #[test]
    fn test_error_429() {
        let body = r#"{"error":{"message":"Rate limit exceeded","type":"rate_limit_error"}}"#;
        let result = openai_error_to_anthropic(429, body);

        assert_eq!(result.error.r#type, "rate_limit_error");
    }

    #[test]
    fn test_error_500() {
        let body = r#"{"error":{"message":"Internal error","type":"server_error"}}"#;
        let result = openai_error_to_anthropic(500, body);

        assert_eq!(result.error.r#type, "api_error");
        assert_eq!(result.error.message, "Internal error");
    }

    #[test]
    fn test_error_malformed_body() {
        let body = "this is not json at all";
        let result = openai_error_to_anthropic(500, body);

        assert_eq!(result.r#type, "error");
        assert_eq!(result.error.r#type, "api_error");
        assert_eq!(result.error.message, "Backend returned an error");
    }

    #[test]
    fn test_backend_unreachable_error() {
        let result = backend_unreachable_error("connection refused");

        assert_eq!(result.r#type, "error");
        assert_eq!(result.error.r#type, "api_error");
        assert_eq!(result.error.message, "connection refused");
    }

    #[test]
    fn test_error_response_json_format() {
        let error = AnthropicErrorResponse {
            r#type: "error".to_string(),
            error: AnthropicErrorDetail {
                r#type: "invalid_request_error".to_string(),
                message: "test error".to_string(),
            },
        };
        let response = anthropic_error_response(&error, axum::http::StatusCode::BAD_REQUEST);

        // Verify the response status
        assert_eq!(response.status(), 400);

        // We can't easily inspect the body of an Axum Response in tests,
        // but we can verify it was constructed without panic
        // and verify the error serializes correctly
        let json = serde_json::to_string(&error).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "error");
        assert_eq!(parsed["error"]["type"], "invalid_request_error");
        assert_eq!(parsed["error"]["message"], "test error");
    }
}
