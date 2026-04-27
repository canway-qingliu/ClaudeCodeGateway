# Roadmap: Anthropic-to-OpenAI Protocol Proxy

## Overview

Build a Rust proxy that makes Claude Code believe it is talking to an Anthropic API server while the proxy transparently converts all requests to OpenAI format and forwards them to a compatible backend gateway. The journey goes: first stand up the server infrastructure, then implement the core message conversion cycle, then tackle the two hardest protocol features (SSE streaming and tool use), and finally add multimodal support with production deployment.

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

- [x] **Phase 1: Foundation** - Server runs, accepts connections, reads config, proxies requests
- [x] **Phase 2: Core Protocol** - Non-streaming message conversion works end-to-end
- [x] **Phase 3: Streaming & Tool Use** - SSE streaming and tool calling work correctly
- [ ] **Phase 4: Multimodal & Deployment** - Images work, Docker deployment ready

## Phase Details

### Phase 1: Foundation
**Goal**: The proxy server runs, reads its configuration, and can accept and forward HTTP requests with proper logging and health checks
**Depends on**: Nothing (first phase)
**Requirements**: CONF-01, CONF-02, AUTH-01, LOGS-01, HEAL-01
**Success Criteria** (what must be TRUE):
  1. Running `cargo run` starts the proxy server and it listens on the configured port
  2. The proxy reads a config file with model name mappings and backend gateway URL
  3. A request to `/health` returns HTTP 200
  4. Requests include the client's API key in the Authorization header forwarded to the backend
  5. Each request logs the path, response status code, and elapsed time to stdout
**Plans**: 2 plans

Plans:
- [x] 01-01-PLAN.md -- Project scaffold, config module, CLI args, TOML parsing with env var override
- [x] 01-02-PLAN.md -- HTTP server, pass-through proxy, model mapping, request logging, health check

### Phase 2: Core Protocol
**Goal**: Claude Code can send a non-streaming Anthropic Messages API request and receive a correctly formatted Anthropic response, with all text and system message content properly converted
**Depends on**: Phase 1
**Requirements**: PROT-01, PROT-02, CONT-01, CONT-02, CONT-03, ERRO-01
**Success Criteria** (what must be TRUE):
  1. Claude Code sends a simple text message request and receives a valid Anthropic-format text response
  2. Multi-turn conversations with user/assistant messages convert correctly in both directions
  3. System prompts specified in the Anthropic `system` field appear as system role messages to the backend
  4. When the backend returns an error, Claude Code receives a properly formatted Anthropic error response
**Plans**: 2 plans

Plans:
- [x] 02-01-PLAN.md -- Type definitions + request conversion (types.rs, protocol.rs)
- [x] 02-02-PLAN.md -- Response conversion + error handling + proxy integration

### Phase 3: Streaming & Tool Use
**Goal**: Claude Code's streaming responses and tool calls work transparently through the proxy, which are the two most critical features for real Claude Code usage
**Depends on**: Phase 2
**Requirements**: PROT-03, PROT-04, TOOL-01, TOOL-02, TOOL-03, TOOL-04
**Success Criteria** (what must be TRUE):
  1. Claude Code receives streaming responses with Anthropic typed SSE events (content_block_delta, message_stop, etc.)
  2. OpenAI's `data: [DONE]` stream terminator converts to Anthropic's `message_stop` event
  3. Claude Code sends a tool definition and the backend receives a valid OpenAI function definition
  4. The backend's tool call response reaches Claude Code as a valid Anthropic tool_use content block
  5. Multiple parallel tool calls in a single response all convert correctly to Anthropic format
**Plans**: 3 plans

Plans:
- [x] 03-01-PLAN.md -- Tool use types + conversion (types.rs, protocol.rs, Cargo.toml)
- [x] 03-02-PLAN.md -- SSE streaming state machine + proxy integration
- [x] 03-03-PLAN.md -- Streaming tool calls + integration tests

### Phase 4: Multimodal & Deployment
**Goal**: The proxy handles image content and is ready for production deployment via Docker
**Depends on**: Phase 3
**Requirements**: CONT-04, DOCK-01, DOCK-02
**Success Criteria** (what must be TRUE):
  1. Claude Code sends an image (base64 or URL) and the backend receives it in OpenAI image_url format
  2. Running `docker build` produces a working container image
  3. Sending SIGTERM to the proxy process completes in-flight requests before exiting
**Plans**: TBD

Plans:
- [ ] 04-01: TBD
- [ ] 04-02: TBD

## Coverage Validation

| Category | Requirements | Phase 1 | Phase 2 | Phase 3 | Phase 4 |
|----------|-------------|---------|---------|---------|---------|
| Protocol Conversion | PROT-01..04 | | PROT-01,02 | PROT-03,04 | |
| Tool Use | TOOL-01..04 | | | TOOL-01..04 | |
| Content Conversion | CONT-01..04 | | CONT-01..03 | | CONT-04 |
| Infrastructure | CONF-01,02, AUTH-01, ERRO-01, LOGS-01, DOCK-01,02, HEAL-01 | CONF-01,02, AUTH-01, LOGS-01, HEAL-01 | ERRO-01 | | DOCK-01,02 |

**Total mapped: 20/20** -- No orphans, no duplicates.

## Progress

**Execution Order:**
Phases execute in numeric order: 1 -> 2 -> 3 -> 4

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Foundation | 2/2 | Complete | 2026-04-27 |
| 2. Core Protocol | 2/2 | Complete | 2026-04-27 |
| 3. Streaming & Tool Use | 3/3 | Complete | 2026-04-27 |
| 4. Multimodal & Deployment | 0/? | Not started | - |
