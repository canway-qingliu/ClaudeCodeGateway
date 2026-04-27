use crate::types::*;
use std::collections::HashMap;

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
        return Err(invalid_request_error("messages is required and must not be empty"));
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
        });
    }

    // Convert each Anthropic message
    for msg in &anthropic_req.messages {
        let content = extract_text_content(&msg.content);
        messages.push(OpenAIMessage {
            role: msg.role.clone(),
            content: Some(content),
        });
    }

    // Build stop sequences if present
    let stop = anthropic_req
        .stop_sequences
        .map(|seqs| StopSequences::Multiple(seqs));

    Ok(OpenAIRequest {
        model,
        messages,
        max_completion_tokens: anthropic_req.max_tokens,
        temperature: anthropic_req.temperature,
        top_p: anthropic_req.top_p,
        stop,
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
