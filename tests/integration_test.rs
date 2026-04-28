// Integration tests for anthropic-proxy
//
// Prerequisites:
//   1. Proxy is running: cargo run -- -c config.example.toml
//   2. Set TEST_API_KEY with a valid key
//
// Run:
//   TEST_API_KEY=sk-xxx cargo test --test integration_test
//
// Tests requiring a live backend are marked #[ignore].
// Run with: cargo test --test integration_test -- --include-ignored

use std::time::Duration;

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap()
}

fn api_key() -> String {
    std::env::var("TEST_API_KEY").expect("Set TEST_API_KEY")
}

fn proxy_url() -> String {
    std::env::var("PROXY_URL").unwrap_or_else(|_| "http://localhost:8080".to_string())
}

#[test]
fn test_health_check() {
    let resp = client()
        .get(&format!("{}/health", proxy_url()))
        .send()
        .expect("Failed to connect — is proxy running?");

    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().unwrap(), "OK");
}

#[test]
fn test_proxy_forwards_anthropic_request() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 50,
            "messages": [{"role": "user", "content": "Say hello in one word"}]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body: serde_json::Value = r.json().unwrap();
            println!("Status: {status}");
            println!("Body: {body:#?}");
            assert!(
                status.is_success(),
                "Request failed: {status}, body: {body}"
            );
            // Response should be in Anthropic format
            assert_eq!(body["type"], "message");
            assert_eq!(body["role"], "assistant");
            // ID should have msg_ prefix
            assert!(body["id"].as_str().unwrap_or("").starts_with("msg_"));
            // Content should be an array of text blocks
            let content = body["content"].as_array().expect("content should be array");
            assert!(!content.is_empty());
            assert_eq!(content[0]["type"], "text");
        }
        Err(e) => panic!("Request failed: {e} — is proxy running on port 8080?"),
    }
}

#[test]
fn test_proxy_handles_invalid_json() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .body("not valid json")
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body: serde_json::Value = r.json().unwrap_or_default();
            println!("Status: {status}");
            // Proxy should return 400 with Anthropic error format
            assert_eq!(status, 400, "Expected 400 for invalid JSON, got: {status}");
            assert_eq!(body["type"], "error");
            assert_eq!(body["error"]["type"], "invalid_request_error");
        }
        Err(e) => panic!("Proxy crashed on invalid JSON: {e}"),
    }
}

#[test]
fn test_proxy_streams_response() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 50,
            "stream": true,
            "messages": [{"role": "user", "content": "Say hi"}]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body = r.text().unwrap();
            println!("Status: {status}");
            assert!(status.is_success(), "Stream request failed: {status}");
            // SSE events should contain "event:" lines
            assert!(
                body.contains("event:") || body.contains("data:"),
                "Expected SSE stream, got: {}",
                &body[..body.len().min(200)]
            );
        }
        Err(e) => panic!("Stream request failed: {e}"),
    }
}

#[test]
fn test_proxy_streams_with_anthropic_events() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 50,
            "stream": true,
            "messages": [{"role": "user", "content": "Say hi"}]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            assert!(status.is_success(), "Stream request failed: {status}");

            // Verify Content-Type contains text/event-stream
            let content_type = r
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            assert!(
                content_type.contains("text/event-stream"),
                "Expected text/event-stream Content-Type, got: {}",
                content_type
            );

            let body = r.text().unwrap();

            // Verify Anthropic streaming event sequence
            assert!(
                body.contains("event: message_start"),
                "Missing message_start event"
            );
            assert!(
                body.contains("event: content_block_start"),
                "Missing content_block_start event"
            );
            assert!(
                body.contains("event: content_block_delta"),
                "Missing content_block_delta event"
            );
            assert!(
                body.contains("event: content_block_stop"),
                "Missing content_block_stop event"
            );
            assert!(
                body.contains("event: message_delta"),
                "Missing message_delta event"
            );
            assert!(
                body.contains("event: message_stop"),
                "Missing message_stop event"
            );
        }
        Err(e) => panic!("Stream request failed: {e}"),
    }
}

#[test]
fn test_proxy_stream_done_conversion() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 50,
            "stream": true,
            "messages": [{"role": "user", "content": "Say hello"}]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            assert!(status.is_success(), "Stream request failed: {status}");
            let body = r.text().unwrap();

            // Response should end with event: message_stop, not "data: [DONE]"
            assert!(
                body.contains("event: message_stop"),
                "Expected message_stop event in response"
            );
            assert!(
                !body.contains("[DONE]"),
                "OpenAI [DONE] should not appear in Anthropic-format stream"
            );
        }
        Err(e) => panic!("Stream request failed: {e}"),
    }
}

#[test]
fn test_proxy_tool_definition_conversion() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 200,
            "messages": [{"role": "user", "content": "What is the weather in SF?"}],
            "tools": [{
                "name": "get_weather",
                "description": "Get weather for a location",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "location": {"type": "string"}
                    },
                    "required": ["location"]
                }
            }]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body: serde_json::Value = r.json().unwrap();
            println!("Tool response: {body:#?}");
            assert!(
                status.is_success(),
                "Tool request failed: {status}, body: {body}"
            );
            // Response should be valid Anthropic format
            assert_eq!(body["type"], "message");
            assert_eq!(body["role"], "assistant");
        }
        Err(e) => panic!("Tool request failed: {e}"),
    }
}

#[test]
fn test_proxy_tool_use_roundtrip() {
    // First request: ask with tools, get potentially a tool_use response
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 200,
            "messages": [{"role": "user", "content": "What is the weather in San Francisco?"}],
            "tools": [{
                "name": "get_weather",
                "description": "Get the current weather in a given location",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "location": {"type": "string", "description": "City name"}
                    },
                    "required": ["location"]
                }
            }]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body: serde_json::Value = r.json().unwrap();
            assert!(
                status.is_success(),
                "Tool use request failed: {status}, body: {body}"
            );

            // If response has tool_use, send tool_result back
            let content = body["content"].as_array().expect("content should be array");
            let tool_use_block = content.iter().find(|b| b["type"] == "tool_use");

            if let Some(tool_block) = tool_use_block {
                let tool_id = tool_block["id"].as_str().expect("tool_use should have id");

                // Send tool_result back
                let resp2 = client()
                    .post(&format!("{}/v1/messages", proxy_url()))
                    .header("x-api-key", api_key())
                    .header("Content-Type", "application/json")
                    .header("anthropic-version", "2023-06-01")
                    .json(&serde_json::json!({
                        "model": "claude-sonnet-4-6",
                        "max_tokens": 200,
                        "messages": [
                            {"role": "user", "content": "What is the weather in San Francisco?"},
                            body,
                            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": tool_id, "content": "72F and sunny"}]}
                        ],
                        "tools": [{
                            "name": "get_weather",
                            "description": "Get the current weather in a given location",
                            "input_schema": {
                                "type": "object",
                                "properties": {
                                    "location": {"type": "string"}
                                },
                                "required": ["location"]
                            }
                        }]
                    }))
                    .send();

                match resp2 {
                    Ok(r2) => {
                        let status2 = r2.status();
                        let body2: serde_json::Value = r2.json().unwrap();
                        assert!(
                            status2.is_success(),
                            "Tool result request failed: {status2}, body: {body2}"
                        );
                        assert_eq!(body2["type"], "message");
                    }
                    Err(e) => panic!("Tool result request failed: {e}"),
                }
            }
        }
        Err(e) => panic!("Tool use request failed: {e}"),
    }
}

#[test]
fn test_proxy_stream_with_tools() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 200,
            "stream": true,
            "messages": [{"role": "user", "content": "Say hello"}],
            "tools": [{
                "name": "get_weather",
                "description": "Get weather for a location",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "location": {"type": "string"}
                    },
                    "required": ["location"]
                }
            }]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            assert!(status.is_success(), "Stream+tools request failed: {status}");

            let content_type = r
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            assert!(
                content_type.contains("text/event-stream"),
                "Expected text/event-stream, got: {}",
                content_type
            );

            let body = r.text().unwrap();
            // Verify valid SSE events
            assert!(
                body.contains("event: message_start"),
                "Missing message_start"
            );
            assert!(body.contains("event: message_stop"), "Missing message_stop");
        }
        Err(e) => panic!("Stream+tools request failed: {e}"),
    }
}

#[test]
fn test_proxy_parallel_tool_calls() {
    let resp = client()
        .post(&format!("{}/v1/messages", proxy_url()))
        .header("x-api-key", api_key())
        .header("Content-Type", "application/json")
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": "claude-sonnet-4-6",
            "max_tokens": 300,
            "messages": [{"role": "user", "content": "What is the weather in both SF and NYC?"}],
            "tools": [{
                "name": "get_weather",
                "description": "Get the current weather in a given location",
                "input_schema": {
                    "type": "object",
                    "properties": {
                        "location": {"type": "string"}
                    },
                    "required": ["location"]
                }
            }]
        }))
        .send();

    match resp {
        Ok(r) => {
            let status = r.status();
            let body: serde_json::Value = r.json().unwrap();
            println!("Parallel tool response: {body:#?}");
            assert!(
                status.is_success(),
                "Parallel tool request failed: {status}, body: {body}"
            );
            assert_eq!(body["type"], "message");

            // Check if response has multiple tool_use blocks
            let content = body["content"].as_array().expect("content should be array");
            let tool_use_blocks: Vec<_> =
                content.iter().filter(|b| b["type"] == "tool_use").collect();
            // If backend returns multiple tool calls, verify they are all properly converted
            for block in &tool_use_blocks {
                assert!(
                    block["id"].as_str().unwrap_or("").len() > 0,
                    "tool_use should have id"
                );
                assert!(
                    block["name"].as_str().unwrap_or("").len() > 0,
                    "tool_use should have name"
                );
            }
        }
        Err(e) => panic!("Parallel tool request failed: {e}"),
    }
}
