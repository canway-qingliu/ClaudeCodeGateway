# Pitfalls Research: Anthropic-to-OpenAI Protocol Proxy

**Researched:** 2026-04-27
**Domain:** LLM API Protocol Proxy

## Critical Pitfalls

### 1. 消息格式差异 (严重程度: 高)

**问题**: Anthropic 和 OpenAI 的消息格式有根本性差异
- Anthropic: `content` 可以是字符串或 content block 数组 (`[{type: "text", text: "..."}]`)
- OpenAI: `content` 通常是字符串，工具调用在单独的 `tool_calls` 字段
- Anthropic 有独立的 `system` 字段，OpenAI 将 system 消息放在 messages 数组中

**Warning Signs**: 转换后消息丢失内容或格式错误
**Prevention**: 为每种消息类型建立完整的双向映射表，用测试覆盖所有变体
**Phase**: Phase 1 (基础转换)

### 2. SSE 流式事件格式差异 (严重程度: 极高)

**问题**: 两端的 SSE 事件格式完全不同
- Anthropic: 使用 typed events (`event: message_start`, `event: content_block_delta`, `event: message_stop`)
- OpenAI: 使用 `data: {"choices": [{"delta": {...}}]}` 格式，以 `data: [DONE]` 结束
- Anthropic 的 usage 信息分散在 `message_start` 和 `message_delta` 中
- OpenAI 的 usage 在最终 chunk 中

**Warning Signs**: Claude Code 收到流式响应后解析失败或显示异常
**Prevention**: 完整映射所有 SSE 事件类型，特别注意 delta 事件的转换
**Phase**: Phase 2 (流式转换)

### 3. Tool Use 格式差异 (严重程度: 极高)

**问题**: 工具调用的格式差异是最大的转换挑战
- Anthropic: 工具定义在 `tools` 数组中，调用结果作为 `tool_result` content block 返回
- OpenAI: 工具定义在 `tools` 数组中但格式不同，调用结果通过 `tool` role message 返回
- Anthropic 的 `tool_use` content block vs OpenAI 的 `tool_calls` 数组
- 函数参数的 JSON 格式化方式不同
- 并行工具调用 (parallel tool calls) 的处理方式不同

**Warning Signs**: Claude Code 的工具调用无响应或参数错误
**Prevention**: 详细对比两端的 tool use 文档，建立完整的转换矩阵
**Phase**: Phase 2 (核心功能)

### 4. 图片/多模态格式差异 (严重程度: 中)

**问题**: 图片内容的传递方式不同
- Anthropic: `{type: "image", source: {type: "base64", media_type: "...", data: "..."}}`
- OpenAI: `{type: "image_url", image_url: {url: "data:image/...;base64,..."}}`
- URL 引用的图片格式也不同

**Warning Signs**: 图片内容在转换后丢失或无法识别
**Prevention**: 统一处理 base64 和 URL 两种图片源
**Phase**: Phase 3 (高级功能)

### 5. 流式响应中的错误处理 (严重程度: 高)

**问题**: 流式传输中后端可能返回错误
- OpenAI 可能在流中间返回错误 JSON
- 需要将 OpenAI 错误格式转换为 Anthropic 错误格式
- 流中断的处理（网络问题、超时）
- `data: [DONE]` 信号的处理

**Warning Signs**: 流中错误导致 Claude Code 崩溃或挂起
**Prevention**: 在流式转换器中添加错误拦截和格式转换逻辑
**Phase**: Phase 2 (流式转换)

### 6. 模型能力不匹配 (严重程度: 中)

**问题**: 后端模型可能不支持 Anthropic 模型的某些能力
- Tool use 能力差异
- 上下文窗口大小差异
- 输出 token 限制差异
- 思考模式 (thinking/extended thinking) 的转换

**Warning Signs**: 请求被后端拒绝，或响应质量不符合预期
**Prevention**: 在配置中明确定义能力映射，对不兼容的功能做优雅降级
**Phase**: Phase 1 (配置和基础)

### 7. 并发连接管理 (严重程度: 中)

**问题**: 50+ 并发下的资源管理
- 长连接 (SSE) 占用资源
- 后端慢响应导致的连接堆积
- 内存使用（流式缓冲区）

**Warning Signs**: 高并发时代理响应变慢或 OOM
**Prevention**: 设置连接超时、限制并发数、使用背压机制
**Phase**: Phase 1 (基础设施)

### 8. Token 计数差异 (严重程度: 低)

**问题**: 两端的 token 计数格式不同
- Anthropic: 在 `usage` 字段中报告 input_tokens/output_tokens
- OpenAI: 在 `usage` 字段中报告 prompt_tokens/completion_tokens/total_tokens

**Warning Signs**: Token 统计显示不准确（功能性问题，不影响核心）
**Prevention**: 在响应转换时映射 token 字段
**Phase**: Phase 2 (响应转换)

---
*Pitfalls research: 2026-04-27*
