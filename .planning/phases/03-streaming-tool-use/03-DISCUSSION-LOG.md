# Phase 3: Streaming & Tool Use - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions captured in CONTEXT.md — this log preserves the discussion.

**Date:** 2026-04-27
**Phase:** 03-streaming-tool-use
**Mode:** default

## Discussion Flow

### Gray Areas Presented

User was presented with 4 areas:
1. SSE 流式架构 — 流式处理的切换和实现方式
2. Tool 定义转换 — Anthropic tools 与 OpenAI functions 的映射
3. 流式事件映射 — OpenAI chunks → Anthropic typed events
4. 跳过讨论 — 全部由 Claude 决定

### User Selection

User selected all 4 options, effectively delegating all decisions to Claude.

## Claude's Decisions

### SSE Streaming Architecture
- 新增 `src/streaming.rs` 模块
- proxy.rs 根据 stream=true 分支到流式处理器
- 逐行解析 OpenAI SSE，实时转换为 Anthropic events
- 使用 Axum SSE 返回类型

### SSE Event Mapping
- 6 种 Anthropic 事件按顺序发送
- OpenAI `data: [DONE]` 触发终止事件序列
- 标准 SSE 格式 `event: type\ndata: json\n\n`

### Tool Definition Conversion
- Anthropic tools → OpenAI function definitions
- input_schema → parameters, name/description 移入 function 嵌套
- tool_choice 三种模式映射

### Tool Response Conversion
- tool_calls → tool_use content blocks
- arguments 字符串解析为 input JSON 对象
- 支持并行工具调用
- tool_result → tool role 消息

## Corrections Made

No corrections — all decisions were Claude's recommendations.

## Deferred Ideas

None.
