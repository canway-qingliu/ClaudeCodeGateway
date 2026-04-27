// Integration tests for anthropic-proxy
//
// Prerequisites:
//   1. Proxy is running: cargo run -- -c config.example.toml
//   2. Set TEST_API_KEY with a valid key
//
// Run:
//   TEST_API_KEY=sk-xxx cargo test --test integration_test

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

#[test]
fn test_health_check() {
    let resp = client()
        .get("http://localhost:8080/health")
        .send()
        .expect("Failed to connect — is proxy running?");

    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().unwrap(), "OK");
}

#[test]
fn test_proxy_forwards_anthropic_request() {
    let resp = client()
        .post("http://localhost:8080/v1/messages")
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
            assert!(status.is_success(), "Request failed: {status}, body: {body}");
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
        .post("http://localhost:8080/v1/messages")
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
        .post("http://localhost:8080/v1/messages")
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
            assert!(body.contains("event:") || body.contains("data:"),
                "Expected SSE stream, got: {}", &body[..body.len().min(200)]);
        }
        Err(e) => panic!("Stream request failed: {e}"),
    }
}
