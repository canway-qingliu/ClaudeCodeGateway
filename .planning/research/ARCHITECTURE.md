# Architecture Research: Anthropic-to-OpenAI Protocol Proxy

**Researched:** 2026-04-27
**Domain:** LLM API Protocol Proxy

## System Overview

```
Claude Code
    │
    │ Anthropic Protocol (HTTP/SSE)
    ▼
┌──────────────────────────┐
│     HTTP Server (Axum)    │
│  ┌─────────────────────┐ │
│  │   Request Router     │ │
│  │  /v1/messages →      │ │
│  │   Messages Handler   │ │
│  └─────────┬───────────┘ │
│            │              │
│  ┌─────────▼───────────┐ │
│  │ Protocol Translator  │ │
│  │ ┌─────────────────┐ │ │
│  │ │ Request Conv.   │ │ │  Anthropic → OpenAI
│  │ │ (messages→chat) │ │ │
│  │ ├─────────────────┤ │ │
│  │ │ Response Conv.  │ │ │  OpenAI → Anthropic
│  │ │ (chat→messages) │ │ │
│  │ ├─────────────────┤ │ │
│  │ │ Tool Use Conv.  │ │ │  工具调用双向转换
│  │ ├─────────────────┤ │ │
│  │ │ Streaming Conv. │ │ │  SSE 事件格式转换
│  │ ├─────────────────┤ │ │
│  │ │ Multimodal Conv.│ │ │  图片内容格式转换
│  │ └─────────────────┘ │ │
│  └─────────┬───────────┘ │
│            │              │
│  ┌─────────▼───────────┐ │
│  │  Backend Client      │ │
│  │  (reqwest)           │ │
│  │  - Connection Pool   │ │
│  │  - Streaming         │ │
│  └─────────┬───────────┘ │
│            │              │
│  ┌─────────▼───────────┐ │
│  │  Config Manager      │ │
│  │  - Model Mapping     │ │
│  │  - Backend URL       │ │
│  │  - Server Settings   │ │
│  └─────────────────────┘ │
└──────────────────────────┘
    │
    │ OpenAI Protocol (HTTP/SSE)
    ▼
OpenAI-Compatible Gateway
```

## Component Boundaries

### 1. HTTP Server Layer
- **职责**: 接收 Anthropic 格式的 HTTP 请求
- **路由**: `POST /v1/messages` (核心端点)
- **中间件**: 日志、CORS（可选）、请求ID
- **关键**: 支持 SSE 流式响应

### 2. Protocol Translator Layer
- **职责**: Anthropic ↔ OpenAI 格式转换
- **子组件**:
  - Request Converter: Anthropic Messages → OpenAI Chat Completions
  - Response Converter: OpenAI Chat Completions → Anthropic Messages
  - Tool Use Converter: 工具定义和调用的格式转换
  - Streaming Converter: SSE 事件流格式转换
  - Multimodal Converter: 图片/文件内容格式转换
- **关键**: 无状态转换，纯数据映射

### 3. Backend Client Layer
- **职责**: 与 OpenAI 兼容后端通信
- **功能**: HTTP 请求发送、SSE 响应接收、连接池管理
- **关键**: 高效的 streaming 处理，支持 50+ 并发

### 4. Config Manager
- **职责**: 管理代理配置
- **内容**: 后端 URL、模型映射规则、服务器端口等
- **格式**: TOML 或 YAML 配置文件

## Data Flow

### 非流式请求
```
1. Claude Code → POST /v1/messages (Anthropic format)
2. Server 接收 → 解析 Anthropic 请求体
3. Translator → 转换为 OpenAI Chat Completions 请求
4. Backend Client → POST /v1/chat/completions 到后端
5. Backend 响应 → OpenAI 格式响应
6. Translator → 转换为 Anthropic 格式响应
7. Server → 返回 Anthropic 格式响应给 Claude Code
```

### 流式请求
```
1. Claude Code → POST /v1/messages (stream: true)
2. Server 接收 → 解析请求
3. Translator → 转换请求格式
4. Backend Client → 流式请求到后端
5. Backend → SSE 事件流 (OpenAI format: data: {...})
6. Streaming Converter → 逐事件转换为 Anthropic SSE 格式
7. Server → SSE 流式返回 (Anthropic format: event: xxx\ndata: {...})
```

## Build Order (Suggested)

| Order | Component | Depends On | Reason |
|-------|-----------|------------|--------|
| 1 | Config + 项目骨架 | - | 基础设施先就位 |
| 2 | HTTP Server + 路由 | Config | 能接收和响应请求 |
| 3 | 基础请求/响应转换 | Server | 核心协议转换逻辑 |
| 4 | SSE 流式转换 | 基础转换 | 最关键的流式能力 |
| 5 | Tool Use 转换 | 基础转换 | Claude Code 核心依赖 |
| 6 | 多模态转换 | 基础转换 | 图片等内容转换 |
| 7 | 错误处理 + 完善 | 所有 | 全链路错误处理 |
| 8 | Docker + 部署 | 所有 | 部署就绪 |

---
*Architecture research: 2026-04-27*
