# Phase 3: Streaming & Tool Use - Context

**Gathered:** 2026-04-27
**Status:** Ready for planning

<domain>
## Phase Boundary

实现 SSE 流式响应和工具调用（Tool Use）的双向协议转换。Claude Code 发送带 `stream: true` 的请求时，代理实时转换 OpenAI 的 SSE chunks 为 Anthropic 的 typed events。Claude Code 发送工具定义时，代理将 Anthropic tools 格式转换为 OpenAI function 格式，并将后端的工具调用响应转换回 Anthropic tool_use content block。

**Requirements:** PROT-03, PROT-04, TOOL-01, TOOL-02, TOOL-03, TOOL-04

</domain>

<decisions>
## Implementation Decisions

### SSE Streaming Architecture
- **D-01:** 当 Anthropic 请求包含 `stream: true` 时，proxy.rs 切换到流式处理模式：
  - 请求仍用 `anthropic_to_openai_request()` 转换（已有的 `stream` 字段透传到 OpenAI 请求）
  - 使用 reqwest 的 `bytes_stream()` 获取后端的 SSE 流
  - 用 tokio channel 逐块读取 OpenAI SSE 行，实时转换为 Anthropic SSE event，写入客户端响应
- **D-02:** 流式转换使用逐行解析（line-by-line）：每个 `data: {...}` 行解析为 OpenAI chunk，转换为 Anthropic event 后立即发送给客户端
- **D-03:** 新增 `src/streaming.rs` 模块处理 SSE 流式转换逻辑，保持 protocol.rs 负责非流式转换
- **D-04:** proxy.rs 中根据 `anthropic_req.stream == Some(true)` 分支到流式处理器或非流式处理器
- **D-05:** 流式响应使用 Axum 的 `Sse<impl Stream>` 返回类型，Content-Type 设为 `text/event-stream`

### SSE Event Mapping
- **D-06:** Anthropic 流式事件序列（按顺序发送）：
  1. `event: message_start` — 包含完整消息元数据（id, model, role, usage）
  2. `event: content_block_start` — 内容块开始（index=0, type="text"）
  3. `event: content_block_delta` — 文本增量（每个 OpenAI delta 对应一个）
  4. `event: content_block_stop` — 内容块结束
  5. `event: message_delta` — 最终 stop_reason 和 usage
  6. `event: message_stop` — 消息结束
- **D-07:** OpenAI `data: [DONE]` 转换为：先发 `content_block_stop`、`message_delta`（stop_reason）、最后 `message_stop`
- **D-08:** `message_start` 中的 `id` 使用 Phase 2 相同的 `msg_` 前缀 ID 生成
- **D-09:** `usage` 在 `message_start` 中包含 `input_tokens`（从请求估算或设为 0），在 `message_delta` 中包含最终 `output_tokens`
- **D-10:** 每个 SSE event 格式为 `event: <type>\ndata: <json>\n\n`（标准 SSE 格式）

### Tool Definition Conversion
- **D-11:** Anthropic tools 格式转换：
  ```json
  // Anthropic: {"name": "get_weather", "description": "...", "input_schema": {"type": "object", ...}}
  // → OpenAI:  {"type": "function", "function": {"name": "get_weather", "description": "...", "parameters": {"type": "object", ...}}}
  ```
- **D-12:** `input_schema` 字段重命名为 `parameters`，`name` 和 `description` 移入嵌套的 `function` 对象
- **D-13:** Anthropic 的 `tool_choice` 字段映射：
  - `{"type": "auto"}` → `"auto"`
  - `{"type": "any"}` → `"required"`
  - `{"type": "tool", "name": "X"}` → `{"type": "function", "function": {"name": "X"}}`
  - 无 tool_choice → 不设置（OpenAI 默认 auto）

### Tool Response Conversion
- **D-14:** OpenAI 响应中的 `tool_calls` 转换为 Anthropic 的 `tool_use` content block：
  ```json
  // OpenAI:    {"tool_calls": [{"id": "call_123", "function": {"name": "get_weather", "arguments": "{...}"}}]}
  // → Anthropic: [{"type": "tool_use", "id": "call_123", "name": "get_weather", "input": {...}}]
  ```
- **D-15:** `arguments`（JSON 字符串）解析为 `input`（JSON 对象）。解析失败时记录警告并使用空对象 `{}`
- **D-16:** 支持并行工具调用——OpenAI 的多个 `tool_calls` 全部转换为 Anthropic 的多个 `tool_use` content block
- **D-17:** Anthropic 请求中的 `tool_result` content block 转换为 OpenAI 的 `tool` role 消息：
  ```json
  // Anthropic: {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "call_123", "content": "..."}]}
  // → OpenAI:  {"role": "tool", "tool_call_id": "call_123", "content": "..."}
  ```
- **D-18:** `finish_reason: "tool_calls"` → `stop_reason: "tool_use"`（Phase 2 已预留此映射）

### Streaming + Tool Use Combined
- **D-19:** 流式模式下的工具调用：OpenAI 流中的 `tool_calls` delta 累积为完整的 tool_call，在 `content_block_start`/`delta`/`stop` 中以 `tool_use` 类型输出
- **D-20:** 如果 OpenAI 流中出现 `finish_reason: "tool_calls"`，在 `message_delta` 中使用 `stop_reason: "tool_use"`

### Types Extension
- **D-21:** 在 types.rs 中新增类型：
  - Anthropic 流式事件类型：`AnthropicStreamEvent`（enum 或结构体）
  - OpenAI 流式 chunk 类型：`OpenAIStreamChunk`
  - Tool 相关类型：`AnthropicTool`, `OpenAITool`, `AnthropicToolChoice`, `OpenAIToolChoice`
  - `tool_use` 和 `tool_result` content block 类型
- **D-22:** AnthropicRequest 新增 `tools: Option<Vec<AnthropicTool>>` 和 `tool_choice: Option<AnthropicToolChoice>` 字段
- **D-23:** OpenAI 请求消息新增 `tool` role 和 `tool_calls` 字段支持

### Claude's Discretion
- 流式事件解析的具体实现方式
- tokio channel 的 buffer 大小
- 错误恢复策略（流中途断开）
- 精确的 serde 结构体字段定义

</decisions>

<specifics>
## Specific Ideas

- No specific requirements — open to standard approaches

</specifics>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Project Context
- `.planning/PROJECT.md` — 项目愿景、核心价值、约束
- `.planning/REQUIREMENTS.md` — Phase 3 需求：PROT-03, PROT-04, TOOL-01, TOOL-02, TOOL-03, TOOL-04
- `.planning/ROADMAP.md` — Phase 3 定义和成功标准
- `.planning/phases/01-foundation/01-CONTEXT.md` — Phase 1 决策
- `.planning/phases/02-core-protocol/02-CONTEXT.md` — Phase 2 决策（类型结构、转换模式、模块组织）

### Codebase (Phase 2 Output)
- `src/types.rs` — 现有 Anthropic/OpenAI 类型定义（需扩展）
- `src/protocol.rs` — 现有非流式转换函数（需扩展工具转换）
- `src/proxy.rs` — 现有代理处理器（需添加流式分支）
- `src/config.rs` — 配置结构
- `src/main.rs` — 入口（需添加 mod streaming）

### Protocol References
- Anthropic Messages API Streaming — SSE event types: message_start, content_block_start/delta/stop, message_delta, message_stop
- Anthropic Tool Use — tools 数组、tool_use content block、tool_result content block
- OpenAI Chat Completions Streaming — SSE delta chunks、data: [DONE]
- OpenAI Function Calling — tools with function definitions、tool_calls response、tool role messages

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/types.rs` — AnthropicRequest 已有 `stream: Option<bool>` 字段，可直接使用
- `src/protocol.rs` — 请求/响应转换函数已实现，工具转换可并行添加
- `src/proxy.rs` — 代理处理器结构清晰，可添加 `stream` 分支
- `Cargo.toml` — reqwest 已启用 `stream` feature

### Established Patterns
- 扁平模块结构（每文件一个模块）
- serde Deserialize/Serialize 用于类型转换
- tracing 用于日志
- Axum State 模式共享配置和 HTTP 客户端
- `mod types; mod protocol;` 在 main.rs 中声明

### Integration Points
- `proxy.rs::proxy_handler` — 添加 stream=true 分支
- `protocol.rs` — 扩展 `anthropic_to_openai_request()` 处理 tools/tool_choice
- `types.rs` — 扩展现有类型，新增流式和工具类型
- 新模块 `streaming.rs` — 流式 SSE 转换逻辑
- `main.rs` — 添加 `mod streaming;`

</code_context>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope

</deferred>

---

*Phase: 03-streaming-tool-use*
*Context gathered: 2026-04-27*
