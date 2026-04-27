# Phase 2: Core Protocol - Context

**Gathered:** 2026-04-27
**Status:** Ready for planning

<domain>
## Phase Boundary

实现 Anthropic Messages API 与 OpenAI Chat Completions API 的双向非流式协议转换。Claude Code 发送 Anthropic 格式请求，代理转换为 OpenAI 格式转发给后端，再将 OpenAI 响应转换回 Anthropic 格式返回。覆盖文本消息、system 提示词、多轮对话和错误响应。

**Requirements:** PROT-01, PROT-02, CONT-01, CONT-02, CONT-03, ERRO-01

</domain>

<decisions>
## Implementation Decisions

### Module Structure
- **D-01:** 新增两个模块：`src/types.rs`（Anthropic/OpenAI 数据类型定义）和 `src/protocol.rs`（转换逻辑）。保持 Phase 1 的扁平模块结构风格
- **D-02:** `types.rs` 中使用 serde 结构体定义 Anthropic 和 OpenAI 的请求/响应格式，便于 serde 自动序列化/反序列化
- **D-03:** `protocol.rs` 提供两个核心函数：`anthropic_to_openai_request()` 和 `openai_to_anthropic_response()`
- **D-04:** 修改 `proxy.rs`：在转发前调用请求转换，收到后端响应后调用响应转换

### Conversion Robustness
- **D-05:** 宽容策略（lenient）——已知的 Anthropic 字段正确转换，未识别的字段静默丢弃（不传给后端）
- **D-06:** 如果请求缺少必要字段（如 model 或 messages），返回 Anthropic 格式的 invalid_request_error
- **D-07:** 响应转换同理——已知 OpenAI 字段正确转换，未知字段忽略，确保返回有效的 Anthropic 响应

### Message Conversion
- **D-08:** Anthropic 的 `content` 数组中的文本块（`{"type": "text", "text": "..."}`）合并为 OpenAI 的 `content` 字符串
- **D-09:** OpenAI 响应的 `content` 字符串包装为 Anthropic 的单元素 content 数组 `[{"type": "text", "text": "..."}]`
- **D-10:** Anthropic 的 `system` 字段（顶级字段，字符串或 content block 数组）转换为 OpenAI 的 `system` role 消息放在 messages 数组开头
- **D-11:** OpenAI 的 `system` role 消息提取为 Anthropic 的顶级 `system` 字段
- **D-12:** 多轮对话中 `user` 和 `assistant` 角色直接映射，两边格式一致
- **D-13:** Phase 2 不处理 `image`、`tool_use`、`tool_result` 类型的 content block——遇到这些类型时保留在转换中但标记为待实现（Phase 3/4 处理）

### Error Format
- **D-14:** OpenAI 错误响应按类型映射到 Anthropic 错误类型：
  - `invalid_request_error` → 400
  - `authentication_error` → 401
  - `permission_error` → 403
  - `not_found_error` → 404
  - `rate_limit_error` → 429
  - `api_error` → 500（所有未识别的错误类型）
- **D-15:** Anthropic 错误响应格式：`{"type": "error", "error": {"type": "<error_type>", "message": "<msg>"}}`
- **D-16:** 后端不可达或超时时，返回 `api_error` 类型的 Anthropic 错误（与 Phase 1 当前行为一致但格式改为 Anthropic 标准）

### Stop Reason Mapping
- **D-17:** OpenAI `finish_reason` → Anthropic `stop_reason` 映射：
  - `stop` → `end_turn`
  - `length` → `max_tokens`
  - `tool_calls` → `tool_use`（Phase 3 实现，Phase 2 预留映射）
  - `content_filter` → `end_turn`（带日志警告）

### Claude's Discretion
- 精确的 serde 结构体字段定义和 Option 标注
- 具体转换函数的内部实现细节
- 单元测试的组织方式
- 是否需要额外的辅助函数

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
- `.planning/REQUIREMENTS.md` — Phase 2 需求：PROT-01, PROT-02, CONT-01, CONT-02, CONT-03, ERRO-01
- `.planning/ROADMAP.md` — Phase 2 定义和成功标准
- `.planning/phases/01-foundation/01-CONTEXT.md` — Phase 1 决策（配置格式、模块结构、模型映射规则）

### Protocol References
- Anthropic Messages API 规范 (2023-06-01+) — 请求/响应格式、content block 类型、错误格式
- OpenAI Chat Completions API 规范 (v1) — 请求/响应格式、finish_reason 值、错误格式

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/proxy.rs` — 已有 JSON 解析和模型映射逻辑，转换逻辑直接嵌入此处
- `src/config.rs` — Config 结构体和 AppState 可复用
- `src/server.rs` — 路由结构，`fallback(proxy_handler)` 已拦截所有请求
- `Cargo.toml` — 已有 serde, serde_json, reqwest, axum 依赖

### Established Patterns
- 扁平模块结构（每文件一个模块）
- serde Deserialize 用于解析，Serialize 用于构造
- tracing 用于日志
- Axum State 模式共享配置和 HTTP 客户端

### Integration Points
- `proxy.rs::proxy_handler` — 主要修改点，插入请求/响应转换逻辑
- `config.rs::model_mapping` — 模型映射已实现，转换模块在此基础上工作
- 新模块 `types.rs` 和 `protocol.rs` 需在 `main.rs` 中声明

</code_context>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope

</deferred>

---

*Phase: 02-core-protocol*
*Context gathered: 2026-04-27*
