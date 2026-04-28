use axum::response::sse::Event;
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::HashMap;
use std::convert::Infallible;

// ── Anthropic Streaming Event Serialization Types ─────────────────────────────

#[derive(Serialize)]
struct MessageStartMessage {
    id: String,
    #[serde(rename = "type")]
    r#type: String,
    role: String,
    content: Vec<serde_json::Value>,
    model: String,
    stop_reason: Option<serde_json::Value>,
    stop_sequence: Option<serde_json::Value>,
    usage: StreamUsage,
}

#[derive(Serialize)]
struct StreamUsage {
    input_tokens: u32,
    output_tokens: u32,
}

#[derive(Serialize)]
struct MessageStartEvent {
    #[serde(rename = "type")]
    event_type: String,
    message: MessageStartMessage,
}

#[derive(Serialize)]
struct ContentBlockInfo {
    #[serde(rename = "type")]
    block_type: String,
    text: String,
}

#[derive(Serialize)]
struct ContentBlockStartEvent {
    #[serde(rename = "type")]
    event_type: String,
    index: u32,
    content_block: ContentBlockInfo,
}

#[derive(Serialize)]
struct ContentBlockDeltaEvent {
    #[serde(rename = "type")]
    event_type: String,
    index: u32,
    delta: serde_json::Value,
}

#[derive(Serialize)]
struct ContentBlockStopEvent {
    #[serde(rename = "type")]
    event_type: String,
    index: u32,
}

#[derive(Serialize)]
struct MessageDeltaDelta {
    stop_reason: String,
    stop_sequence: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct MessageDeltaUsage {
    output_tokens: u32,
}

#[derive(Serialize)]
struct MessageDeltaEvent {
    #[serde(rename = "type")]
    event_type: String,
    delta: MessageDeltaDelta,
    usage: MessageDeltaUsage,
}

#[derive(Serialize)]
struct MessageStopEvent {
    #[serde(rename = "type")]
    event_type: String,
}

#[derive(Serialize)]
struct StreamErrorEvent {
    #[serde(rename = "type")]
    event_type: String,
    error: StreamErrorDetail,
}

#[derive(Serialize)]
struct StreamErrorDetail {
    #[serde(rename = "type")]
    error_type: String,
    message: String,
}

// ── OpenAI Stream Chunk Deserialization Types ──────────────────────────────────

#[derive(serde::Deserialize)]
struct OpenAIStreamChunk {
    choices: Vec<OpenAIStreamChoice>,
}

#[derive(serde::Deserialize)]
struct OpenAIStreamChoice {
    delta: OpenAIStreamDelta,
    finish_reason: Option<String>,
}

#[derive(serde::Deserialize)]
struct OpenAIStreamDelta {
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAIStreamToolCallDelta>>,
}

#[derive(serde::Deserialize)]
struct OpenAIStreamToolCallDelta {
    pub index: u32,
    pub id: Option<String>,
    pub r#type: Option<String>,
    pub function: Option<OpenAIStreamFunctionDelta>,
}

#[derive(serde::Deserialize)]
struct OpenAIStreamFunctionDelta {
    pub name: Option<String>,
    pub arguments: Option<String>,
}

// ── SSE Helper ────────────────────────────────────────────────────────────────

/// Intermediate SSE event representation that can be tested without Event's opaque Debug.
struct SseEventData {
    event_type: String,
    data_json: String,
}

impl SseEventData {
    fn parse_data(&self) -> serde_json::Value {
        serde_json::from_str(&self.data_json).unwrap_or(serde_json::Value::Null)
    }
}

fn make_sse_data(event_type: &str, data: &impl Serialize) -> SseEventData {
    SseEventData {
        event_type: event_type.to_string(),
        data_json: serde_json::to_string(data).unwrap_or_default(),
    }
}

fn sse_data_to_event(sse: SseEventData) -> Event {
    Event::default().event(&sse.event_type).data(sse.data_json)
}

fn make_sse_event(event_type: &str, data: &impl Serialize) -> Event {
    sse_data_to_event(make_sse_data(event_type, data))
}

fn make_error_event(message: String) -> Event {
    make_sse_event(
        "error",
        &StreamErrorEvent {
            event_type: "error".to_string(),
            error: StreamErrorDetail {
                error_type: "api_error".to_string(),
                message,
            },
        },
    )
}

fn error_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut current = error.source();
    while let Some(source) = current {
        parts.push(source.to_string());
        current = source.source();
    }
    parts.join(": ")
}

fn response_preview(body: &[u8], max_chars: usize) -> String {
    String::from_utf8_lossy(body)
        .chars()
        .take(max_chars)
        .collect()
}

// ── Stream Converter State Machine ────────────────────────────────────────────

pub struct StreamConverter {
    message_id: String,
    model: String,
    block_index: u32,
    block_started: bool,
    current_block_type: Option<String>, // "text" or "tool_use"
    output_token_count: u32,
    done: bool,
    /// Track active tool calls by OpenAI index: (tool_id, tool_name, anthropic_block_index)
    active_tool_calls: HashMap<u32, (String, String, u32)>,
}

impl StreamConverter {
    pub fn new(model: String) -> Self {
        let id = format!("msg_{}", generate_message_id());
        StreamConverter {
            message_id: id,
            model,
            block_index: 0,
            block_started: false,
            current_block_type: None,
            output_token_count: 0,
            done: false,
            active_tool_calls: HashMap::new(),
        }
    }

    /// Generate the initial message_start event.
    pub fn message_start_event(&self) -> SseEventData {
        make_sse_data(
            "message_start",
            &MessageStartEvent {
                event_type: "message_start".to_string(),
                message: MessageStartMessage {
                    id: self.message_id.clone(),
                    r#type: "message".to_string(),
                    role: "assistant".to_string(),
                    content: vec![],
                    model: self.model.clone(),
                    stop_reason: None,
                    stop_sequence: None,
                    usage: StreamUsage {
                        input_tokens: 0,
                        output_tokens: 0,
                    },
                },
            },
        )
    }

    /// Process one data line from the OpenAI SSE stream.
    /// Returns a vector of Anthropic SSE events to emit.
    pub fn process_chunk(&mut self, data: &str) -> Vec<SseEventData> {
        let chunk: OpenAIStreamChunk = match serde_json::from_str(data) {
            Ok(c) => c,
            Err(_) => return vec![],
        };

        let mut events = Vec::new();

        if let Some(choice) = chunk.choices.first() {
            // Handle tool_calls in the delta
            if let Some(ref tool_calls) = choice.delta.tool_calls {
                for tc_delta in tool_calls {
                    let tc_index = tc_delta.index;

                    // Check if this is a new tool call (has id and/or name)
                    let is_new_tool = tc_delta.id.is_some()
                        || (tc_delta
                            .function
                            .as_ref()
                            .and_then(|f| f.name.as_ref())
                            .is_some()
                            && !self.active_tool_calls.contains_key(&tc_index));

                    if is_new_tool {
                        // Close any currently open block (text or previous tool_use)
                        if self.block_started {
                            events.push(make_sse_data(
                                "content_block_stop",
                                &ContentBlockStopEvent {
                                    event_type: "content_block_stop".to_string(),
                                    index: self.block_index,
                                },
                            ));
                            self.block_index += 1;
                        }

                        // Extract id and name for this tool call
                        let tool_id = tc_delta
                            .id
                            .clone()
                            .unwrap_or_else(|| format!("call_{}", tc_index));
                        let tool_name = tc_delta
                            .function
                            .as_ref()
                            .and_then(|f| f.name.clone())
                            .unwrap_or_else(|| "unknown".to_string());

                        // Start a new tool_use content block
                        let block_idx = self.block_index;
                        events.push(make_sse_data(
                            "content_block_start",
                            &serde_json::json!({
                                "type": "content_block_start",
                                "index": block_idx,
                                "content_block": {
                                    "type": "tool_use",
                                    "id": tool_id,
                                    "name": tool_name,
                                    "input": {}
                                }
                            }),
                        ));

                        self.block_started = true;
                        self.current_block_type = Some("tool_use".to_string());
                        self.active_tool_calls
                            .insert(tc_index, (tool_id, tool_name, block_idx));

                        // If the first chunk also has arguments, emit them as input_json_delta
                        if let Some(ref func) = tc_delta.function {
                            if let Some(ref args) = func.arguments {
                                if !args.is_empty() {
                                    events.push(make_sse_data(
                                        "content_block_delta",
                                        &ContentBlockDeltaEvent {
                                            event_type: "content_block_delta".to_string(),
                                            index: block_idx,
                                            delta: serde_json::json!({
                                                "type": "input_json_delta",
                                                "partial_json": args
                                            }),
                                        },
                                    ));
                                }
                            }
                        }
                    } else if self.active_tool_calls.contains_key(&tc_index) {
                        // Continuing an existing tool call — emit argument fragments
                        if let Some(ref func) = tc_delta.function {
                            if let Some(ref args) = func.arguments {
                                if !args.is_empty() {
                                    let &(_, _, block_idx) =
                                        self.active_tool_calls.get(&tc_index).unwrap();
                                    events.push(make_sse_data(
                                        "content_block_delta",
                                        &ContentBlockDeltaEvent {
                                            event_type: "content_block_delta".to_string(),
                                            index: block_idx,
                                            delta: serde_json::json!({
                                                "type": "input_json_delta",
                                                "partial_json": args
                                            }),
                                        },
                                    ));
                                }
                            }
                        }
                    }
                }
            } else if let Some(ref content) = choice.delta.content {
                // Handle regular text content
                if !content.is_empty() {
                    self.output_token_count += 1;

                    if !self.block_started {
                        // First content: emit content_block_start + content_block_delta
                        events.push(make_sse_data(
                            "content_block_start",
                            &ContentBlockStartEvent {
                                event_type: "content_block_start".to_string(),
                                index: self.block_index,
                                content_block: ContentBlockInfo {
                                    block_type: "text".to_string(),
                                    text: String::new(),
                                },
                            },
                        ));
                        self.block_started = true;
                        self.current_block_type = Some("text".to_string());
                    }

                    // Emit content_block_delta for each non-empty content
                    events.push(make_sse_data(
                        "content_block_delta",
                        &ContentBlockDeltaEvent {
                            event_type: "content_block_delta".to_string(),
                            index: self.block_index,
                            delta: serde_json::json!({
                                "type": "text_delta",
                                "text": content
                            }),
                        },
                    ));
                }
            }
        }

        events
    }

    /// Generate closing events when [DONE] is received.
    /// Returns events: [content_block_stop?], message_delta, message_stop.
    pub fn done_events(&mut self, finish_reason: Option<&str>) -> Vec<SseEventData> {
        if self.done {
            return vec![];
        }
        self.done = true;

        let mut events = Vec::new();

        // If a content block was started, close it
        if self.block_started {
            events.push(make_sse_data(
                "content_block_stop",
                &ContentBlockStopEvent {
                    event_type: "content_block_stop".to_string(),
                    index: self.block_index,
                },
            ));
        }

        // Map finish_reason to Anthropic stop_reason
        let stop_reason = match finish_reason {
            Some("stop") | None => "end_turn",
            Some("length") => "max_tokens",
            Some("tool_calls") => "tool_use",
            Some("content_filter") => {
                tracing::warn!("content_filter finish_reason mapped to end_turn in streaming");
                "end_turn"
            }
            Some(other) => {
                tracing::warn!("unknown finish_reason in streaming: {}", other);
                "end_turn"
            }
        };

        // Emit message_delta with stop_reason and output_tokens
        events.push(make_sse_data(
            "message_delta",
            &MessageDeltaEvent {
                event_type: "message_delta".to_string(),
                delta: MessageDeltaDelta {
                    stop_reason: stop_reason.to_string(),
                    stop_sequence: None,
                },
                usage: MessageDeltaUsage {
                    output_tokens: self.output_token_count,
                },
            },
        ));

        // Emit message_stop
        events.push(make_sse_data(
            "message_stop",
            &MessageStopEvent {
                event_type: "message_stop".to_string(),
            },
        ));

        events
    }

    pub fn is_done(&self) -> bool {
        self.done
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

/// Create an SSE stream that consumes an OpenAI streaming response and converts
/// it to Anthropic SSE events.
pub fn create_anthropic_stream(
    response: reqwest::Response,
    model: String,
    request_id: String,
) -> impl futures_util::Stream<Item = Result<Event, Infallible>> {
    let mut converter = StreamConverter::new(model);

    async_stream::stream! {
        // Yield message_start first
        yield Ok(sse_data_to_event(converter.message_start_event()));

        let mut buffer = String::new();
        let mut stream = response.bytes_stream();
        let mut last_finish_reason: Option<String> = None;
        let mut chunk_count: u32 = 0;
        let stream_start = std::time::Instant::now();

        while let Some(chunk_result) = stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    buffer.push_str(&String::from_utf8_lossy(&bytes));

                    // Process complete lines from buffer
                    loop {
                        let sse_line;
                        if let Some((raw_line, rest)) = buffer.split_once('\n') {
                            sse_line = raw_line.trim_end_matches('\r').to_string();
                            buffer = rest.to_string();
                        } else {
                            break;
                        };

                        if !sse_line.starts_with("data: ") {
                            continue;
                        }

                        let data = &sse_line[6..]; // Skip "data: "

                        if data == "[DONE]" {
                            let finish_reason = last_finish_reason.as_deref();
                            for sse in converter.done_events(finish_reason) {
                                yield Ok(sse_data_to_event(sse));
                            }
                            let elapsed = stream_start.elapsed();
                            tracing::info!(
                                "[req:{request_id}] ✓ Stream complete: {chunk_count} chunks in {:.0}ms (stop_reason={})",
                                elapsed.as_secs_f64() * 1000.0,
                                finish_reason.unwrap_or("unknown")
                            );
                            return;
                        }

                        chunk_count += 1;

                        // Capture finish_reason from the chunk for later use in done_events
                        if let Ok(parsed) = serde_json::from_str::<OpenAIStreamChunk>(data) {
                            if let Some(choice) = parsed.choices.first() {
                                if choice.finish_reason.is_some() {
                                    last_finish_reason = choice.finish_reason.clone();
                                }
                            }
                        }

                        // Process the chunk and yield events
                        for sse in converter.process_chunk(data) {
                            yield Ok(sse_data_to_event(sse));
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(
                        "[req:{request_id}] Stream read error after {chunk_count} chunks: {e}"
                    );
                    let finish_reason = last_finish_reason.as_deref();
                    for sse in converter.done_events(finish_reason) {
                        yield Ok(sse_data_to_event(sse));
                    }
                    tracing::info!(
                        "[req:{request_id}] ✗ Stream aborted after {:.0}ms ({chunk_count} chunks)",
                        stream_start.elapsed().as_secs_f64() * 1000.0
                    );
                    return;
                }
            }
        }

        // Stream ended without [DONE] — emit closing events anyway
        if !converter.is_done() {
            tracing::warn!(
                "[req:{request_id}] Stream ended without [DONE] after {chunk_count} chunks, emitting closing events"
            );
            let finish_reason = last_finish_reason.as_deref();
            for sse in converter.done_events(finish_reason) {
                yield Ok(sse_data_to_event(sse));
            }
        }
    }
}

pub fn create_anthropic_stream_from_request(
    client: reqwest::Client,
    method: reqwest::Method,
    url: String,
    headers: reqwest::header::HeaderMap,
    body: Vec<u8>,
    model: String,
    request_id: String,
) -> impl futures_util::Stream<Item = Result<Event, Infallible>> {
    let mut converter = StreamConverter::new(model);

    async_stream::stream! {
        yield Ok(sse_data_to_event(converter.message_start_event()));

        let stream_start = std::time::Instant::now();
        let response = match client
            .request(method, &url)
            .headers(headers)
            .body(body.clone())
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                let error_detail = error_chain(&error);
                let dump_path = format!("/tmp/gsd-req-{}-stream-send-error.json", request_id);
                if std::fs::write(&dump_path, &body).is_ok() {
                    tracing::warn!(
                        "[req:{request_id}] Request body dumped to {dump_path} after stream send error ({} bytes)",
                        body.len()
                    );
                }
                tracing::error!(
                    "[req:{request_id}] Stream backend request error after {:.0}ms: {}",
                    stream_start.elapsed().as_secs_f64() * 1000.0,
                    error_detail
                );
                yield Ok(make_error_event(error_detail));
                return;
            }
        };

        let status = response.status();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("<missing>")
            .to_string();
        tracing::info!(
            "[req:{request_id}] ← Backend stream: {} {} in {:.0}ms (content-type={})",
            status.as_u16(),
            status.canonical_reason().unwrap_or("Unknown"),
            stream_start.elapsed().as_secs_f64() * 1000.0,
            content_type
        );

        if !status.is_success() {
            let error_body = response.bytes().await.unwrap_or_default();
            let error_str = String::from_utf8_lossy(&error_body);
            let dump_path = format!("/tmp/gsd-resp-{}-stream-error.bin", request_id);
            if std::fs::write(&dump_path, &error_body).is_ok() {
                tracing::warn!(
                    "[req:{request_id}] Backend stream error response dumped to {dump_path} ({} bytes)",
                    error_body.len()
                );
            }
            tracing::warn!(
                "[req:{request_id}] Backend stream error response (status={}, content-type={}, bytes={}):\n{}",
                status.as_u16(),
                content_type,
                error_body.len(),
                error_str
            );
            yield Ok(make_error_event(format!(
                "Backend returned {}: {}",
                status.as_u16(),
                error_str
            )));
            return;
        }

        let mut buffer = String::new();
        let mut stream = response.bytes_stream();
        let mut last_finish_reason: Option<String> = None;
        let mut chunk_count: u32 = 0;

        while let Some(chunk_result) = stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    buffer.push_str(&String::from_utf8_lossy(&bytes));

                    if chunk_count == 0 && !buffer.starts_with("data: ") && !buffer.trim_start().starts_with(':') {
                        let dump_path = format!("/tmp/gsd-resp-{}-stream-non-sse.bin", request_id);
                        if std::fs::write(&dump_path, buffer.as_bytes()).is_ok() {
                            tracing::warn!(
                                "[req:{request_id}] Backend stream first chunk is not SSE data; dumped prefix to {dump_path} (content-type={}, preview={:?})",
                                content_type,
                                response_preview(buffer.as_bytes(), 500)
                            );
                        }
                    }

                    loop {
                        let sse_line;
                        if let Some((raw_line, rest)) = buffer.split_once('\n') {
                            sse_line = raw_line.trim_end_matches('\r').to_string();
                            buffer = rest.to_string();
                        } else {
                            break;
                        };

                        if !sse_line.starts_with("data: ") {
                            continue;
                        }

                        let data = &sse_line[6..];

                        if data == "[DONE]" {
                            let finish_reason = last_finish_reason.as_deref();
                            for sse in converter.done_events(finish_reason) {
                                yield Ok(sse_data_to_event(sse));
                            }
                            tracing::info!(
                                "[req:{request_id}] ✓ Stream complete: {chunk_count} chunks in {:.0}ms (stop_reason={})",
                                stream_start.elapsed().as_secs_f64() * 1000.0,
                                finish_reason.unwrap_or("unknown")
                            );
                            return;
                        }

                        chunk_count += 1;

                        if let Ok(parsed) = serde_json::from_str::<OpenAIStreamChunk>(data) {
                            if let Some(choice) = parsed.choices.first() {
                                if choice.finish_reason.is_some() {
                                    last_finish_reason = choice.finish_reason.clone();
                                }
                            }
                        }

                        for sse in converter.process_chunk(data) {
                            yield Ok(sse_data_to_event(sse));
                        }
                    }
                }
                Err(error) => {
                    tracing::error!(
                        "[req:{request_id}] Stream read error after {chunk_count} chunks: {}",
                        error_chain(&error)
                    );
                    let finish_reason = last_finish_reason.as_deref();
                    for sse in converter.done_events(finish_reason) {
                        yield Ok(sse_data_to_event(sse));
                    }
                    return;
                }
            }
        }

        if !converter.is_done() {
            tracing::warn!(
                "[req:{request_id}] Stream ended without [DONE] after {chunk_count} chunks, emitting closing events"
            );
            let finish_reason = last_finish_reason.as_deref();
            for sse in converter.done_events(finish_reason) {
                yield Ok(sse_data_to_event(sse));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_start_event_format() {
        let converter = StreamConverter::new("claude-sonnet-4-6".to_string());
        let sse = converter.message_start_event();

        assert_eq!(sse.event_type, "message_start");
        let data = sse.parse_data();
        assert_eq!(data["type"], "message_start");
        assert!(data["message"]["id"].as_str().unwrap().starts_with("msg_"));
        assert_eq!(data["message"]["role"], "assistant");
        assert_eq!(data["message"]["content"], serde_json::json!([]));
        assert_eq!(data["message"]["model"], "claude-sonnet-4-6");
    }

    #[test]
    fn test_process_chunk_with_content_delta() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        let chunk_json = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}"#;

        let events = converter.process_chunk(chunk_json);

        // First chunk with content should emit 2 events: start + delta
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type, "content_block_start");
        assert_eq!(events[1].event_type, "content_block_delta");

        // Verify delta content
        let delta_data = events[1].parse_data();
        assert_eq!(delta_data["delta"]["text"], "Hello");
    }

    #[test]
    fn test_process_chunk_accumulates_deltas() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // First chunk
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);
        assert_eq!(events1.len(), 2); // start + delta

        // Second chunk — block already started, should emit only delta
        let chunk2 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":" world"},"finish_reason":null}]}"#;
        let events2 = converter.process_chunk(chunk2);
        assert_eq!(events2.len(), 1); // delta only
        assert_eq!(events2[0].event_type, "content_block_delta");

        let delta_data = events2[0].parse_data();
        assert_eq!(delta_data["delta"]["text"], " world");
    }

    #[test]
    fn test_done_events_sequence() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Start a content block first
        let chunk = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hi"},"finish_reason":null}]}"#;
        converter.process_chunk(chunk);

        let events = converter.done_events(Some("stop"));

        // Should emit: content_block_stop, message_delta, message_stop
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event_type, "content_block_stop");
        assert_eq!(events[1].event_type, "message_delta");
        assert_eq!(events[2].event_type, "message_stop");

        // Verify message_delta stop_reason
        let delta_data = events[1].parse_data();
        assert_eq!(delta_data["delta"]["stop_reason"], "end_turn");
    }

    #[test]
    fn test_done_events_without_content() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // No content chunks processed, block not started
        let events = converter.done_events(None);

        // Should emit: message_delta, message_stop (no content_block_stop)
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type, "message_delta");
        assert_eq!(events[1].event_type, "message_stop");
    }

    #[test]
    fn test_finish_reason_length_mapping() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Start a block so we get content_block_stop
        let chunk = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hi"},"finish_reason":null}]}"#;
        converter.process_chunk(chunk);

        let events = converter.done_events(Some("length"));
        // content_block_stop + message_delta + message_stop
        assert_eq!(events.len(), 3);

        let delta_data = events[1].parse_data();
        assert_eq!(delta_data["delta"]["stop_reason"], "max_tokens");
    }

    #[test]
    fn test_full_stream_sequence() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        let mut all_events = vec![converter.message_start_event()];

        // Simulate multiple chunks
        let chunks = vec![
            r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}"#,
            r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}"#,
            r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":" world"},"finish_reason":null}]}"#,
        ];

        for chunk_json in &chunks {
            let events = converter.process_chunk(chunk_json);
            all_events.extend(events);
        }

        // [DONE]
        let done_events = converter.done_events(Some("stop"));
        all_events.extend(done_events);

        // Expected sequence:
        // 1. message_start
        // 2. (empty content from first chunk -> no events)
        // 3. content_block_start (from "Hello" chunk)
        // 4. content_block_delta ("Hello")
        // 5. content_block_delta (" world")
        // 6. content_block_stop
        // 7. message_delta
        // 8. message_stop
        assert_eq!(all_events.len(), 7);
        assert_eq!(all_events[0].event_type, "message_start");
        assert_eq!(all_events[1].event_type, "content_block_start");
        assert_eq!(all_events[2].event_type, "content_block_delta");
        assert_eq!(all_events[3].event_type, "content_block_delta");
        assert_eq!(all_events[4].event_type, "content_block_stop");
        assert_eq!(all_events[5].event_type, "message_delta");
        assert_eq!(all_events[6].event_type, "message_stop");
    }

    #[test]
    fn test_skip_empty_content_delta() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Chunk with empty content string should produce no events
        let chunk = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":""},"finish_reason":null}]}"#;
        let events = converter.process_chunk(chunk);
        assert!(events.is_empty());
    }

    #[test]
    fn test_process_chunk_invalid_json() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        let events = converter.process_chunk("this is not valid json");
        assert!(events.is_empty());
    }

    // ── Streaming tool call tests (Plan 03-03, Task 2) ────────────────────────

    #[test]
    fn test_streaming_tool_call_single() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // First chunk: tool call with id and name
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"get_weather","arguments":""}}]},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);

        // Should emit: content_block_start (tool_use)
        assert_eq!(events1.len(), 1);
        assert_eq!(events1[0].event_type, "content_block_start");
        let start_data = events1[0].parse_data();
        assert_eq!(start_data["content_block"]["type"], "tool_use");
        assert_eq!(start_data["content_block"]["id"], "call_abc");
        assert_eq!(start_data["content_block"]["name"], "get_weather");

        // Argument fragments
        let chunk2 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"lo"}}]},"finish_reason":null}]}"#;
        let events2 = converter.process_chunk(chunk2);

        assert_eq!(events2.len(), 1);
        assert_eq!(events2[0].event_type, "content_block_delta");
        let delta_data = events2[0].parse_data();
        assert_eq!(delta_data["delta"]["type"], "input_json_delta");
        assert_eq!(delta_data["delta"]["partial_json"], "{\"lo");

        // More arguments
        let chunk3 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"cation\": \"SF\"}"}}]},"finish_reason":null}]}"#;
        let events3 = converter.process_chunk(chunk3);

        assert_eq!(events3.len(), 1);
        assert_eq!(events3[0].event_type, "content_block_delta");
        let delta_data3 = events3[0].parse_data();
        assert_eq!(delta_data3["delta"]["type"], "input_json_delta");
        assert_eq!(delta_data3["delta"]["partial_json"], "cation\": \"SF\"}");

        // Done events
        let done_events = converter.done_events(Some("tool_calls"));
        // content_block_stop + message_delta + message_stop
        assert_eq!(done_events.len(), 3);
        assert_eq!(done_events[0].event_type, "content_block_stop");
        assert_eq!(done_events[1].event_type, "message_delta");
        assert_eq!(done_events[2].event_type, "message_stop");

        let msg_delta = done_events[1].parse_data();
        assert_eq!(msg_delta["delta"]["stop_reason"], "tool_use");
    }

    #[test]
    fn test_streaming_tool_call_accumulation() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // First chunk with id and name
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_123","type":"function","function":{"name":"search","arguments":""}}]},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);
        assert_eq!(events1.len(), 1); // content_block_start only (empty arguments)

        // Argument fragment 1
        let chunk2 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"q\":"}}]},"finish_reason":null}]}"#;
        let events2 = converter.process_chunk(chunk2);
        assert_eq!(events2.len(), 1);
        let d2 = events2[0].parse_data();
        assert_eq!(d2["delta"]["partial_json"], "{\"q\":");

        // Argument fragment 2
        let chunk3 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"hello\"}"}}]},"finish_reason":null}]}"#;
        let events3 = converter.process_chunk(chunk3);
        assert_eq!(events3.len(), 1);
        let d3 = events3[0].parse_data();
        assert_eq!(d3["delta"]["partial_json"], "\"hello\"}");
    }

    #[test]
    fn test_streaming_parallel_tool_calls() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // First tool call (index 0)
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_001","type":"function","function":{"name":"get_weather","arguments":""}}]},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);
        assert_eq!(events1.len(), 1);
        assert_eq!(events1[0].event_type, "content_block_start");
        let d1 = events1[0].parse_data();
        assert_eq!(d1["index"], 0);
        assert_eq!(d1["content_block"]["name"], "get_weather");

        // Arguments for tool 0
        let chunk2 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"loc\":\"SF\"}"}}]},"finish_reason":null}]}"#;
        let events2 = converter.process_chunk(chunk2);
        assert_eq!(events2.len(), 1);
        assert_eq!(events2[0].event_type, "content_block_delta");

        // Second tool call (index 1) — should close tool 0's block first
        let chunk3 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"id":"call_002","type":"function","function":{"name":"get_time","arguments":""}}]},"finish_reason":null}]}"#;
        let events3 = converter.process_chunk(chunk3);
        // Should emit: content_block_stop (for tool 0) + content_block_start (for tool 1)
        assert_eq!(events3.len(), 2);
        assert_eq!(events3[0].event_type, "content_block_stop");
        let stop_data = events3[0].parse_data();
        assert_eq!(stop_data["index"], 0);

        assert_eq!(events3[1].event_type, "content_block_start");
        let start_data = events3[1].parse_data();
        assert_eq!(start_data["index"], 1);
        assert_eq!(start_data["content_block"]["name"], "get_time");

        // Arguments for tool 1
        let chunk4 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"function":{"arguments":"{\"tz\":\"PST\"}"}}]},"finish_reason":null}]}"#;
        let events4 = converter.process_chunk(chunk4);
        assert_eq!(events4.len(), 1);
        let d4 = events4[0].parse_data();
        assert_eq!(d4["index"], 1);
        assert_eq!(d4["delta"]["type"], "input_json_delta");
    }

    #[test]
    fn test_streaming_text_then_tool_call() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Text delta
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Let me check."},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);
        assert_eq!(events1.len(), 2); // content_block_start + delta
        assert_eq!(events1[0].event_type, "content_block_start");
        assert_eq!(events1[1].event_type, "content_block_delta");

        // Now a tool_call arrives — text block should be closed
        let chunk2 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"search","arguments":""}}]},"finish_reason":null}]}"#;
        let events2 = converter.process_chunk(chunk2);

        // Should emit: content_block_stop (text) + content_block_start (tool_use)
        assert_eq!(events2.len(), 2);
        assert_eq!(events2[0].event_type, "content_block_stop");
        let stop_data = events2[0].parse_data();
        assert_eq!(stop_data["index"], 0); // text was block 0

        assert_eq!(events2[1].event_type, "content_block_start");
        let start_data = events2[1].parse_data();
        assert_eq!(start_data["index"], 1); // tool_use is block 1
        assert_eq!(start_data["content_block"]["type"], "tool_use");
    }

    #[test]
    fn test_streaming_tool_call_finish_reason() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Tool call
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_abc","type":"function","function":{"name":"test_fn","arguments":"{}"}}]},"finish_reason":null}]}"#;
        converter.process_chunk(chunk1);

        // done_events with tool_calls finish_reason
        let done_events = converter.done_events(Some("tool_calls"));
        assert!(done_events.len() >= 2);

        // Find message_delta event
        let msg_delta_event = done_events
            .iter()
            .find(|e| e.event_type == "message_delta")
            .unwrap();
        let delta_data = msg_delta_event.parse_data();
        assert_eq!(delta_data["delta"]["stop_reason"], "tool_use");
    }

    #[test]
    fn test_streaming_tool_call_empty_arguments() {
        let mut converter = StreamConverter::new("claude-sonnet-4-6".to_string());

        // Tool call with empty arguments string
        let chunk1 = r#"{"id":"chatcmpl-1","object":"chat.completion.chunk","created":1,"model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_empty","type":"function","function":{"name":"no_args","arguments":""}}]},"finish_reason":null}]}"#;
        let events1 = converter.process_chunk(chunk1);

        // Should emit content_block_start only (empty arguments produce no delta)
        assert_eq!(events1.len(), 1);
        assert_eq!(events1[0].event_type, "content_block_start");
        let start_data = events1[0].parse_data();
        assert_eq!(start_data["content_block"]["type"], "tool_use");
        assert_eq!(start_data["content_block"]["name"], "no_args");
    }
}
