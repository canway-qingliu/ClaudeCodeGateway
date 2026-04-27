# Research Summary: Anthropic-to-OpenAI Protocol Proxy

**Synthesized:** 2026-04-27

## Stack

- **Runtime**: Tokio 1.x (异步标准)
- **HTTP Server**: Axum 0.8.x (Tokio 团队维护，SSE 支持好)
- **HTTP Client**: reqwest 0.12.x (支持 streaming)
- **Serialization**: serde + serde_json
- **Logging**: tracing + tracing-subscriber
- **Config**: TOML/YAML + serde
- **CLI**: clap

## Table Stakes

1. **消息格式双向转换** — Anthropic Messages ↔ OpenAI Chat Completions
2. **SSE 流式响应转换** — 两端事件格式完全不同，必须精确映射
3. **Tool Use 转换** — 格式差异最大，Claude Code 核心依赖
4. **多模态内容转换** — 图片的 base64/URL 格式差异
5. **模型名称配置映射** — 配置文件驱动
6. **API Key 透传** — 直接转发认证头
7. **错误格式转换** — 两端错误格式不同

## Architecture

```
Claude Code → Axum Server → Protocol Translator → reqwest Client → OpenAI Gateway
```

4 层架构：HTTP Server → Protocol Translator → Backend Client → Config Manager

## Watch Out For

1. **SSE 事件格式差异** — Anthropic 用 typed events，OpenAI 用 data chunks (极高)
2. **Tool Use 格式差异** — 最大的转换挑战 (极高)
3. **消息内容结构差异** — string vs content blocks (高)
4. **流中错误处理** — 流式传输中的错误转换 (高)
5. **并发连接管理** — 50+ SSE 长连接的资源控制 (中)

## Build Order

1. Config + 项目骨架 → 2. HTTP Server → 3. 基础消息转换 → 4. SSE 流式 → 5. Tool Use → 6. 多模态 → 7. 错误处理 → 8. Docker 部署

---
*Research synthesized: 2026-04-27*
