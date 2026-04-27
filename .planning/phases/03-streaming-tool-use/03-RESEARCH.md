# Phase 3: Streaming & Tool Use - Research

**Researched:** 2026-04-27
**Phase:** 03-streaming-tool-use
**Requirements:** PROT-03, PROT-04, TOOL-01, TOOL-02, TOOL-03, TOOL-04

## 1. Anthropic SSE Streaming Events

SSE 格式：`event: <type>\ndata: <json>\n\n`

### 完整事件序列（文本响应）

```
event: message_start
data: {"type":"message_start","message":{"id":"msg_01XFDUDYJgAACzvnptvVoYEL","type":"message","role":"assistant","content":[],"model":"claude-3-7-sonnet-20250219","stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":25,"output_tokens":1}}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

event: ping
data: {"type":"ping"}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" world"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":15}}

event: message_stop
data: {"type":"message_stop"}
```

### 事件类型汇总

| Event | 何时发送 | 关键字段 |
|-------|---------|---------|
| `message_start` | 始终第一个 | `message`（完整消息对象，content 为空数组） |
| `content_block_start` | 每个内容块开始 | `index`, `content_block` |
| `content_block_delta` | 增量内容更新 | `index`, `delta` |
| `content_block_stop` | 每个内容块结束 | `index` |
| `message_delta` | message_stop 之前 | `delta`（stop_reason）, `usage` |
| `message_stop` | 始终最后一个 | `type` |
| `ping` | 可选 | `type` |
| `error` | 流错误 | `error` 对象 |

### Delta 类型

| Delta type | 用途 | 字段 |
|------------|------|------|
| `text_delta` | 文本 | `text` |
| `input_json_delta` | 工具参数 | `partial_json` |

### tool_use 流式序列

```
event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_01A","name":"get_weather","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"lo"}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"cation\": \""}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}
```

### 并行工具调用：多个 content_block_start/delta/stop 组，递增 index

## 2. OpenAI SSE Streaming

### 格式

```
data: {"id":"chatcmpl-abc","object":"chat.completion.chunk","created":...,"model":"gpt-4o","choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}

data: {"id":"chatcmpl-abc","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}

data: {"id":"chatcmpl-abc","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}

data: [DONE]
```

### Delta 变体

**首个 chunk（role）：** `{"delta": {"role": "assistant", "content": ""}, "finish_reason": null}`

**文本：** `{"delta": {"content": "Hello"}, "finish_reason": null}`

**最终：** `{"delta": {}, "finish_reason": "stop"}`

**工具调用首个 chunk：** `{"delta": {"tool_calls": [{"index": 0, "id": "call_abc", "type": "function", "function": {"name": "get_weather", "arguments": ""}}]}}`

**工具调用参数片段：** `{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "{\"lo"}}]}}}`

### 关键差异

| 方面 | OpenAI | Anthropic |
|------|--------|-----------|
| 事件类型 | 无（只有 data:） | 有（event: + data:） |
| 终止符 | `data: [DONE]` | `event: message_stop` |
| 工具参数 | 累积 `function.arguments` | `input_json_delta.partial_json` |
| 多工具 | `tool_calls` 数组 + `index` | 独立 content blocks + `index` |

## 3. Anthropic Tool Use 格式

### 工具定义

```json
{"name": "get_weather", "description": "Get weather", "input_schema": {"type": "object", "properties": {"location": {"type": "string"}}, "required": ["location"]}}
```

### tool_choice 映射

| Anthropic | OpenAI |
|-----------|--------|
| `{"type": "auto"}` | `"auto"` |
| `{"type": "any"}` | `"required"` |
| `{"type": "tool", "name": "X"}` | `{"type": "function", "function": {"name": "X"}}` |

### tool_use 响应

```json
{"type": "tool_use", "id": "toolu_01A", "name": "get_weather", "input": {"location": "SF"}}
```

### tool_result（用户消息）

```json
{"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_01A", "content": "15C"}]}
```

→ OpenAI: `{"role": "tool", "tool_call_id": "toolu_01A", "content": "15C"}`

## 4. OpenAI Function Calling 格式

### 工具定义

```json
{"type": "function", "function": {"name": "get_weather", "description": "...", "parameters": {"type": "object", "properties": {...}, "required": [...]}}}
```

转换：`input_schema` → `parameters`，`name/description` 移入 `function` 对象

### tool_calls 响应

```json
{"tool_calls": [{"id": "call_abc", "type": "function", "function": {"name": "get_weather", "arguments": "{\"location\":\"SF\"}"}}]}
```

转换：`arguments`（字符串）→ `input`（JSON 对象），`finish_reason: "tool_calls"` → `stop_reason: "tool_use"`

### tool 结果

```json
{"role": "tool", "tool_call_id": "call_abc", "content": "15C"}
```

## 5. 流式 + 工具调用

### OpenAI 流式工具调用累积

1. 第一个 chunk 带 `id` 和 `name`
2. 后续 chunks 累积 `function.arguments` 片段
3. 最终 chunk 带 `finish_reason: "tool_calls"`
4. 代理实时转发：`id+name` → `content_block_start`，`arguments` 片段 → `input_json_delta`

### 状态机

```
START → TEXT_BLOCK → FINISHING
START → TOOL_USE_BLOCK → FINISHING
TEXT_BLOCK → TOOL_USE_BLOCK（当 delta 出现 tool_calls）
TOOL_USE_BLOCK(index 0) → TOOL_USE_BLOCK(index 1)（并行工具调用）
```

## 6. Axum SSE 实现

### 依赖

```toml
futures-util = "0.3"   # StreamExt
async-stream = "0.3"    # stream! { yield ... } 宏
tokio-stream = "0.1"    # ReceiverStream（可选）
```

### 关键类型

```rust
use axum::response::sse::{Event, KeepAlive, Sse};

Event::default().event("message_start").data(json_string);
Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(30)));
```

### proxy.rs 分支

```rust
if anthropic_req.stream == Some(true) {
    return streaming_proxy(state, anthropic_req, original_model).await.into_response();
}
// 非流式路径（已有代码）
```

## 7. reqwest SSE 消费

### bytes_stream() + 行缓冲

```rust
let mut buffer = String::new();
while let Some(chunk) = response.bytes_stream().next().await {
    buffer.push_str(&String::from_utf8_lossy(&chunk?));
    while let Some((line, rest)) = buffer.split_once('\n') {
        buffer = rest.to_string();
        let line = line.trim_end_matches('\r');
        if line.starts_with("data: ") {
            // 处理 SSE 行
        }
    }
}
```

### 需要新增的 types.rs 字段

- AnthropicRequest: `tools`, `tool_choice`
- OpenAIRequest: `stream`, `tools`, `tool_choice`
- OpenAIMessage: `tool_calls`, `tool_call_id`
- 新类型: `AnthropicTool`, `OpenAITool`, `OpenAIToolCall`
- 流式事件类型（用于序列化）

---

*Sources: Anthropic Messages API Streaming docs, OpenAI Chat Completions Streaming docs, OpenAI Function Calling guide, Axum SSE docs*
