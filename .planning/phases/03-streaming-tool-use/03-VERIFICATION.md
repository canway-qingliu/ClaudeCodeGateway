---
phase: 03-streaming-tool-use
verified: 2026-04-27T16:30:00Z
status: human_needed
score: 5/5 must-haves verified
overrides_applied: 0
human_verification:
  - test: "Start proxy with a live OpenAI-compatible backend and send a streaming request with tools"
    expected: "Claude Code receives correctly formatted Anthropic SSE events with tool_use blocks, and tool_result round-trip completes"
    why_human: "End-to-end streaming + tool call cycle requires a running proxy and live backend; cannot be verified programmatically"
  - test: "Send a streaming request that triggers parallel tool calls"
    expected: "Multiple tool_use content blocks appear in the SSE stream with correct indices and proper block_start/delta/stop sequencing"
    why_human: "Parallel tool call behavior depends on backend model response; unit tests cover the conversion logic but live behavior requires external service"
---

# Phase 3: Streaming & Tool Use Verification Report

**Phase Goal:** Claude Code's streaming responses and tool calls work transparently through the proxy, which are the two most critical features for real Claude Code usage
**Verified:** 2026-04-27T16:30:00Z
**Status:** human_needed
**Re-verification:** No -- initial verification

## Goal Achievement

### Observable Truths

Truths derived from ROADMAP.md Phase 3 Success Criteria:

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Claude Code receives streaming responses with Anthropic typed SSE events (content_block_delta, message_stop, etc.) | VERIFIED | streaming.rs emits all 6 Anthropic event types (message_start, content_block_start, content_block_delta, content_block_stop, message_delta, message_stop). proxy.rs branches on stream=true (line 136) and returns Sse with KeepAlive. |
| 2 | OpenAI's `data: [DONE]` stream terminator converts to Anthropic's `message_stop` event | VERIFIED | streaming.rs line 470 handles `data == "[DONE]"`, calls done_events() which emits content_block_stop + message_delta + message_stop sequence. No "[DONE]" leaks to client (integration test asserts this). |
| 3 | Claude Code sends a tool definition and the backend receives a valid OpenAI function definition | VERIFIED | protocol.rs lines 106-118: AnthropicTool -> OpenAITool conversion wraps in function object, renames input_schema to parameters. 7 request-side tool tests pass. |
| 4 | The backend's tool call response reaches Claude Code as a valid Anthropic tool_use content block | VERIFIED | protocol.rs lines 258-283: OpenAIToolCall -> AnthropicContentBlock with type "tool_use", parses arguments JSON to input object with fallback. 6 response-side tool tests pass including arguments parse failure. |
| 5 | Multiple parallel tool calls in a single response all convert correctly to Anthropic format | VERIFIED | Non-streaming: protocol.rs iterates all tool_calls (test_parallel_tool_calls verifies 2 tool_use blocks). Streaming: streaming.rs active_tool_calls HashMap tracks per-index tool calls with independent block indices (test_streaming_parallel_tool_calls verifies 2 tool calls with correct content_block_stop/start transitions). |

**Score:** 5/5 truths verified

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src/types.rs` | Tool types (AnthropicTool, OpenAITool, tool_choice, tool_calls, extended ContentBlock) | VERIFIED | Lines 118-176: AnthropicTool, OpenAITool, OpenAIFunction, AnthropicToolChoice (tagged enum), OpenAIToolChoice (untagged), OpenAIToolCall, OpenAIFunctionCall. AnthropicContentBlock has id, name, input, tool_use_id, content fields. AnthropicRequest has tools, tool_choice. OpenAIRequest has stream, tools, tool_choice. |
| `src/protocol.rs` | Tool conversion in request/response paths | VERIFIED | Lines 106-128: tool def + tool_choice conversion. Lines 46-87: tool_result -> tool role message. Lines 258-283: tool_calls -> tool_use blocks. 13 tool tests passing (41 total). |
| `src/streaming.rs` | SSE state machine with tool call streaming | VERIFIED | StreamConverter struct with active_tool_calls HashMap. process_chunk handles text deltas and tool_calls deltas. done_events emits closing sequence. create_anthropic_stream entry point with async_stream. 15 tests passing. |
| `src/proxy.rs` | Stream=true branch | VERIFIED | Line 53: is_stream flag. Lines 136-143: streaming branch calls create_anthropic_stream, returns Sse with KeepAlive. |
| `src/main.rs` | mod streaming declaration | VERIFIED | Line 5: `mod streaming;` present. |
| `Cargo.toml` | Streaming dependencies | VERIFIED | Lines 19-21: futures-util, async-stream, tokio-stream present. reqwest has stream feature (line 9). |
| `tests/integration_test.rs` | Integration tests for streaming + tools | VERIFIED | 10 tests total including test_proxy_streams_with_anthropic_events, test_proxy_stream_done_conversion, test_proxy_tool_definition_conversion, test_proxy_tool_use_roundtrip, test_proxy_stream_with_tools, test_proxy_parallel_tool_calls. All require live backend (TEST_API_KEY). |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| proxy.rs (is_stream) | streaming::create_anthropic_stream | `crate::streaming::create_anthropic_stream(resp, original_model)` (line 138) | WIRED | Stream path: request parsed -> is_stream flag -> streaming module -> Sse response |
| streaming.rs | reqwest bytes_stream | `response.bytes_stream()` inside async_stream block (line 449) | WIRED | Consumes backend SSE, line-buffers on '\n', processes "data: " lines |
| streaming.rs [DONE] | done_events() | `if data == "[DONE]"` (line 470) calls `converter.done_events(finish_reason)` | WIRED | Emits content_block_stop + message_delta + message_stop |
| protocol.rs (request) | types.rs (OpenAITool) | `OpenAITool { r#type, function: OpenAIFunction { name, description, parameters: t.input_schema } }` (lines 109-116) | WIRED | input_schema renamed to parameters, wrapped in function object |
| protocol.rs (response) | types.rs (tool_use block) | `AnthropicContentBlock { r#type: "tool_use", id, name, input }` (lines 274-279) | WIRED | Arguments parsed from JSON string to Value object |
| proxy.rs | protocol.rs | `protocol::anthropic_to_openai_request` and `protocol::openai_to_anthropic_response` called in proxy handler | WIRED | Non-streaming path unchanged from Phase 2 |

### Data-Flow Trace (Level 4)

| Artifact | Data Variable | Source | Produces Real Data | Status |
|----------|---------------|--------|--------------------|--------|
| streaming.rs StreamConverter | chunk JSON (process_chunk input) | OpenAI SSE backend via bytes_stream() | Yes -- parsed as OpenAIStreamChunk, content/tool_calls extracted | FLOWING |
| protocol.rs openai_to_anthropic_response | choice.message.tool_calls | OpenAI JSON response body parsed as OpenAIResponse | Yes -- each call.id/name/arguments used to build tool_use block | FLOWING |
| protocol.rs anthropic_to_openai_request | anthropic_req.tools | AnthropicRequest deserialized from client body | Yes -- each tool's input_schema mapped to parameters | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Build compiles | `cargo build 2>&1` | Compiled with 0 errors, 15 warnings (dead code, private interfaces) | PASS |
| Unit tests pass | `cargo test --lib 2>&1` | 56 passed, 0 failed (41 protocol + 15 streaming) | PASS |
| Integration tests compile | `cargo test --test integration_test --no-run 2>&1` | Compiled successfully | PASS |
| Streaming module wired | `grep "mod streaming" src/main.rs` | Found on line 5 | PASS |

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|------------|-------------|--------|----------|
| PROT-03 | 03-02, 03-03 | SSE streaming bidirectional conversion (Anthropic typed events <-> OpenAI data chunks) | SATISFIED | streaming.rs implements full state machine converting OpenAI SSE to Anthropic typed events; all 6 event types emitted |
| PROT-04 | 03-02, 03-03 | OpenAI `data: [DONE]` converts to Anthropic `message_stop` event | SATISFIED | streaming.rs line 470-477: [DONE] triggers done_events() producing content_block_stop + message_delta + message_stop |
| TOOL-01 | 03-01 | Anthropic tools array -> OpenAI function definitions | SATISFIED | protocol.rs lines 106-118: wraps in function object, renames input_schema to parameters; test_tool_definition_conversion passes |
| TOOL-02 | 03-01 | Anthropic tool_use content block -> OpenAI tool_calls | SATISFIED | protocol.rs lines 258-283: creates tool_use block with id, name, input (parsed from arguments JSON); test_tool_calls_response_conversion passes |
| TOOL-03 | 03-01 | OpenAI tool call response -> Anthropic tool_result content block | SATISFIED | protocol.rs lines 46-58: tool_result blocks converted to tool role messages with tool_call_id; test_tool_result_message_conversion passes |
| TOOL-04 | 03-01, 03-03 | Parallel tool calls format conversion | SATISFIED | Non-streaming: protocol.rs iterates all tool_calls (test_parallel_tool_calls). Streaming: active_tool_calls HashMap tracks multiple indices (test_streaming_parallel_tool_calls) |

No orphaned requirements found. All 6 requirements assigned to Phase 3 are claimed by plans and have evidence.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| src/streaming.rs | 133 | `parse_data` method never used outside tests | Info | Test helper, not a stub; used within test module via SseEventData access |
| src/protocol.rs | 148 | `extract_text_content` function never used | Info | Dead code from Phase 2, harmless |
| src/streaming.rs | 127 | `SseEventData` more private than pub methods | Info | Warning only, tests access it within the same module |

No blocker or warning-level anti-patterns. All flagged items are cosmetic warnings (dead code from prior phases, private interface visibility for test-only types).

### Human Verification Required

### 1. End-to-End Streaming + Tool Use Round-Trip

**Test:** Start proxy with a live OpenAI-compatible backend (set TEST_API_KEY). Send a streaming request with tool definitions. Verify Claude Code receives Anthropic-format SSE events.
**Expected:** Full event sequence: message_start -> content_block_start -> content_block_delta -> content_block_stop -> message_delta -> message_stop. Tool definitions arrive at backend as OpenAI function format. Tool results round-trip correctly.
**Why human:** Requires running proxy + live backend. Unit tests verify conversion logic in isolation; integration tests exist but cannot run without external service.

### 2. Parallel Tool Calls in Streaming Mode

**Test:** Send a request likely to trigger parallel tool calls (e.g., "What is the weather in SF and NYC?"). Verify the SSE stream contains multiple tool_use content blocks with correct sequencing.
**Expected:** Multiple content_block_start/delta/stop sequences with incrementing indices. stop_reason "tool_use" in message_delta.
**Why human:** Depends on backend model behavior. Unit tests verify the conversion handles parallel indices correctly.

### 3. Stream Error Recovery

**Test:** Simulate a mid-stream disconnection (e.g., kill backend mid-response). Verify proxy emits closing events rather than hanging.
**Expected:** Stream ends with message_delta + message_stop even on unexpected EOF.
**Why human:** Requires controlling backend lifecycle; unit tests cover the error path in create_anthropic_stream.

### Gaps Summary

No gaps found. All 5 ROADMAP success criteria have substantive implementation evidence:

1. **Streaming with Anthropic typed events** -- StreamConverter state machine generates all 6 event types; proxy.rs wires streaming branch with Sse + KeepAlive
2. **data: [DONE] -> message_stop** -- Explicit handler at streaming.rs:470 that calls done_events() producing the closing event sequence
3. **Tool definition conversion** -- anthropic_to_openai_request wraps tools in function objects, renames input_schema to parameters
4. **Tool call response conversion** -- openai_to_anthropic_response creates tool_use content blocks with parsed arguments; fallback to {} on parse failure
5. **Parallel tool calls** -- Both non-streaming (iteration) and streaming (active_tool_calls HashMap) paths handle multiple tool calls with independent indices

Build: 0 errors. Tests: 56 unit tests passing (41 protocol + 15 streaming). Integration tests: 10 written, require live backend.

---

_Verified: 2026-04-27T16:30:00Z_
_Verifier: Claude (gsd-verifier)_
