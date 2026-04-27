---
phase: 02-core-protocol
verified: 2026-04-27T13:10:00Z
status: human_needed
score: 4/4 must-haves verified
overrides_applied: 0
re_verification: false
human_verification:
  - test: "Send a real Anthropic-format request through the proxy to a live OpenAI backend and verify the response is valid Anthropic format"
    expected: "Response has type=message, role=assistant, content array with text block, id with msg_ prefix, usage with input_tokens/output_tokens"
    why_human: "Requires a running proxy, backend gateway, and valid TEST_API_KEY -- end-to-end integration cannot be verified statically"
  - test: "Send a request with a multi-turn conversation (user/assistant/user) through the proxy"
    expected: "Backend receives messages with correct roles in correct order; response maps back correctly"
    why_human: "Requires running proxy with live backend to confirm real HTTP request/response cycle"
  - test: "Trigger a backend error (invalid API key) and verify Anthropic-format error response"
    expected: "Response has type=error, error.type=authentication_error, error.message with details"
    why_human: "Requires live backend to generate real error response"
---

# Phase 2: Core Protocol Verification Report

**Phase Goal:** Claude Code can send a non-streaming Anthropic Messages API request and receive a correctly formatted Anthropic response, with all text and system message content properly converted
**Verified:** 2026-04-27T13:10:00Z
**Status:** human_needed
**Re-verification:** No -- initial verification

## Goal Achievement

### Observable Truths

| # | Truth (from ROADMAP Success Criteria) | Status | Evidence |
|---|--------------------------------------|--------|----------|
| 1 | Claude Code sends a simple text message request and receives a valid Anthropic-format text response | VERIFIED | `anthropic_to_openai_request()` converts text content (protocol.rs:9-61), `openai_to_anthropic_response()` wraps response string into content block array (protocol.rs:127-167). proxy.rs wires full pipeline (proxy.rs:38-149). 28 unit tests pass including `test_basic_text_request` and `test_basic_response_conversion`. |
| 2 | Multi-turn conversations with user/assistant messages convert correctly in both directions | VERIFIED | `test_multi_turn_conversation` verifies 3 messages (user/assistant/user) map with correct roles and order (protocol.rs:357-386). Roles map directly in conversion loop (protocol.rs:40-46). Response conversion always sets role=assistant (protocol.rs:159). |
| 3 | System prompts specified in the Anthropic `system` field appear as system role messages to the backend | VERIFIED | `extract_system_text()` handles both string and block array forms (protocol.rs:96-110). System message prepended to OpenAI messages array (protocol.rs:31-37). `test_system_prompt_string` and `test_system_prompt_array` both pass (protocol.rs:317-355). |
| 4 | When the backend returns an error, Claude Code receives a properly formatted Anthropic error response | VERIFIED | `openai_error_to_anthropic()` maps HTTP status to Anthropic error types (protocol.rs:201-227). `backend_unreachable_error()` handles connection failures (protocol.rs:230-238). `anthropic_error_response()` serializes to JSON with application/json content type (protocol.rs:241-254). proxy.rs error paths (proxy.rs:152-199) all route through these functions. 7 error tests pass. |

**Score:** 4/4 truths verified

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src/types.rs` | All Anthropic/OpenAI serde structs for requests, responses, errors | VERIFIED | 174 lines. Contains AnthropicRequest, AnthropicMessage, AnthropicContent, AnthropicContentBlock, AnthropicSystemContent, AnthropicTextBlock, OpenAIRequest, OpenAIMessage, StopSequences, OpenAIResponse, OpenAIChoice, OpenAIResponseMessage, OpenAIUsage, AnthropicResponse, AnthropicUsage, AnthropicErrorResponse, AnthropicErrorDetail, OpenAIErrorResponse, OpenAIErrorDetail. All with correct serde derives. |
| `src/protocol.rs` | Request conversion, response conversion, error conversion, helpers, unit tests | VERIFIED | 722 lines. Contains `anthropic_to_openai_request()`, `extract_text_content()`, `extract_system_text()`, `invalid_request_error()`, `openai_to_anthropic_response()`, `map_stop_reason()`, `generate_message_id()`, `openai_error_to_anthropic()`, `backend_unreachable_error()`, `anthropic_error_response()`. 28 unit tests. |
| `src/proxy.rs` | Integrated pipeline: Anthropic request in, OpenAI forward, Anthropic response back | VERIFIED | 202 lines. Complete rewrite from pass-through. Parses AnthropicRequest (line 38), converts via `anthropic_to_openai_request()` (line 53), path rewrites /v1/messages to /v1/chat/completions (line 68), header transforms x-api-key to Authorization Bearer (lines 72-101), response conversion via `openai_to_anthropic_response()` (line 139), error handling via `openai_error_to_anthropic()` (line 166). |
| `src/main.rs` | Module declarations for types and protocol | VERIFIED | Lines 2-3: `mod protocol;` and `mod types;` present. |
| `tests/integration_test.rs` | Integration tests using Anthropic-format headers | VERIFIED | Uses `x-api-key` header (line 38), posts to `/v1/messages` (line 37), asserts Anthropic response format (lines 56-63). Updated per SUMMARY. |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| proxy.rs | types.rs | `use crate::types::AnthropicRequest` (line 9) | WIRED | AnthropicRequest imported and used for parsing request body (line 38) |
| proxy.rs | protocol.rs | `use crate::protocol` (line 8) | WIRED | All protocol functions called: `anthropic_to_openai_request` (line 53), `openai_to_anthropic_response` (line 139), `openai_error_to_anthropic` (line 166), `backend_unreachable_error` (line 155), `anthropic_error_response` (lines 30, 42, 59, 154, 167, 196) |
| proxy.rs | config.rs | `state.config.model_mapping` (line 55) | WIRED | model_mapping HashMap passed to conversion function |
| proxy.rs | backend | reqwest HTTP client (lines 110-116) | WIRED | POST to rewritten URL with transformed headers and converted body |
| server.rs | proxy.rs | `proxy_handler` fallback route (line 9) | WIRED | All requests routed to proxy_handler |

### Data-Flow Trace (Level 4)

| Artifact | Data Variable | Source | Produces Real Data | Status |
|----------|--------------|--------|--------------------|--------|
| proxy.rs (request path) | `openai_req` | `serde_json::from_slice` -> `anthropic_to_openai_request()` | Real parsed Anthropic request fields, not hardcoded | FLOWING |
| proxy.rs (response path) | `anthropic_resp` | `resp.bytes()` -> `serde_json::from_str::<OpenAIResponse>` -> `openai_to_anthropic_response()` | Real backend response bytes, not static | FLOWING |
| proxy.rs (error path) | `error` | `resp.bytes()` -> `openai_error_to_anthropic()` | Real error body from backend or connection error | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| 28 unit tests pass | `cargo test --lib 2>&1` | 28 passed, 0 failed | PASS |
| Project compiles without errors | `cargo check 2>&1` | Compiles with 8 warnings (dead_code for unused fields -- expected) | PASS |
| Old pass-through logic removed | `grep 'serde_json::from_slice::<serde_json::Value>' src/proxy.rs` | No matches | PASS |
| Old error format removed | `grep 'backend unreachable' src/proxy.rs` | No matches | PASS |

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|------------|-------------|--------|----------|
| PROT-01 | 02-01-PLAN | Anthropic Messages API request -> OpenAI Chat Completions format | SATISFIED | `anthropic_to_openai_request()` in protocol.rs (lines 9-61). Model mapping, system extraction, content conversion, field mapping all implemented. 13 request tests pass. |
| PROT-02 | 02-02-PLAN | OpenAI Chat Completions response -> Anthropic Messages API format | SATISFIED | `openai_to_anthropic_response()` in protocol.rs (lines 127-167). Stop reason mapping, usage mapping, ID generation, content wrapping. 8 response tests pass. |
| CONT-01 | 02-01-PLAN | Text message content conversion (content blocks <-> string) | SATISFIED | `extract_text_content()` concatenates text blocks to string (protocol.rs:68-91). Response conversion wraps string to content block array (protocol.rs:134-138). Tests: `test_content_block_array`, `test_basic_response_conversion`. |
| CONT-02 | 02-01-PLAN | System message conversion (Anthropic system field <-> OpenAI system role) | SATISFIED | `extract_system_text()` handles both forms (protocol.rs:96-110). Prepended as system role message (protocol.rs:31-37). Tests: `test_system_prompt_string`, `test_system_prompt_array`. |
| CONT-03 | 02-01-PLAN | Multi-turn conversation role mapping | SATISFIED | Roles map directly in conversion loop (protocol.rs:40-46). Test: `test_multi_turn_conversation` verifies user/assistant/user sequence. |
| ERRO-01 | 02-02-PLAN | OpenAI error -> Anthropic error format conversion | SATISFIED | `openai_error_to_anthropic()` maps by HTTP status (protocol.rs:201-227). `backend_unreachable_error()` for connection failures (protocol.rs:230-238). Tests: `test_error_400`, `test_error_401`, `test_error_429`, `test_error_500`, `test_error_malformed_body`, `test_backend_unreachable_error`. |

No orphaned requirements found. All 6 requirements (PROT-01, PROT-02, CONT-01, CONT-02, CONT-03, ERRO-01) from ROADMAP.md are claimed by plans and verified in code.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (none) | - | - | - | No TODO/FIXME/placeholder/stub patterns found |

No anti-patterns detected. All functions have substantive implementations. No empty returns or placeholder code.

8 compiler warnings are all `dead_code` warnings for fields that are required by serde deserialization but not read in application code (e.g., `top_k`, `stream`, `metadata` on AnthropicRequest are deserialized for lenient handling but intentionally dropped). These are expected and benign.

### Decisions Honored (from 02-CONTEXT.md)

| Decision | Honored? | Evidence |
|----------|----------|----------|
| D-01: New modules types.rs and protocol.rs | YES | Both files exist, declared in main.rs |
| D-02: Serde struct-based type definitions | YES | All types use serde derives in types.rs |
| D-03: Two core functions in protocol.rs | YES | `anthropic_to_openai_request()` and `openai_to_anthropic_response()` implemented |
| D-04: proxy.rs modified for conversion | YES | Complete rewrite from pass-through to conversion pipeline |
| D-05/D-06: Lenient strategy with validation | YES | Unknown fields silently dropped; missing model/messages return `invalid_request_error` |
| D-08: Text block concatenation | YES | `extract_text_content()` concatenates with space separator |
| D-09: String to content block array | YES | Response conversion wraps string as `vec![AnthropicContentBlock{...}]` |
| D-10: System field to system role message | YES | Prepended as first message in OpenAI messages array |
| D-12: Direct role mapping | YES | user/assistant map directly in conversion loop |
| D-13: Non-text blocks logged and skipped | YES | `tracing::warn!` for non-text blocks in `extract_text_content()` |
| D-14: Error type mapping by HTTP status | YES | `openai_error_to_anthropic()` maps 400/401/403/404/429/500+ |
| D-15: Anthropic error JSON format | YES | `{type:"error", error:{type:"...", message:"..."}}` |
| D-16: Backend unreachable returns api_error | YES | `backend_unreachable_error()` returns `api_error` type |
| D-17: Stop reason mapping | YES | `map_stop_reason()`: stop->end_turn, length->max_tokens, tool_calls->tool_use, content_filter->end_turn with warn |

### Human Verification Required

### 1. End-to-End Request/Response Cycle

**Test:** Start the proxy with a valid config, set TEST_API_KEY, run `cargo test --test integration_test` with a live backend
**Expected:** `test_proxy_forwards_anthropic_request` passes -- response has `type=message`, `role=assistant`, content array with text block, id with `msg_` prefix
**Why human:** Requires running proxy, backend gateway, and valid API key -- cannot be verified statically

### 2. Multi-Turn Conversation Through Proxy

**Test:** Send a request with user/assistant/user messages through the proxy to a live backend
**Expected:** Backend receives messages with correct roles in order; response converts back to Anthropic format correctly
**Why human:** Requires running proxy with live backend to confirm real HTTP request/response cycle

### 3. Error Response Format

**Test:** Send a request with an invalid API key through the proxy
**Expected:** Response has `type=error`, `error.type=authentication_error`, `error.message` with details
**Why human:** Requires live backend to generate a real error response

### Gaps Summary

No code gaps found. All 4 ROADMAP success criteria have substantive, wired, data-flowing implementations with 28 passing unit tests. The only remaining verification is end-to-end integration testing which requires a running proxy, backend gateway, and valid API key.

---

_Verified: 2026-04-27T13:10:00Z_
_Verifier: Claude (gsd-verifier)_
