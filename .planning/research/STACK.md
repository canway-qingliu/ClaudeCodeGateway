# Stack Research: Anthropic-to-OpenAI Protocol Proxy

**Researched:** 2026-04-27
**Domain:** LLM API Protocol Proxy (Rust)

## Recommended Stack

### Core Framework

| Component | Recommendation | Version | Confidence | Rationale |
|-----------|---------------|---------|------------|-----------|
| Async Runtime | Tokio | 1.x (latest) | High | Rust 生态标准异步运行时，生态最完善 |
| HTTP Server | Axum | 0.8.x | High | Tokio 官方团队维护，与 tower 生态无缝集成，SSE 支持优秀 |
| HTTP Client | reqwest | 0.12.x | High | Rust 最成熟的 HTTP 客户端，支持 streaming |
| Serialization | serde + serde_json | 1.x | High | Rust 序列化标准，两个协议都用 JSON |
| SSE Streaming | tokio-stream + axum SSE | latest | High | axum 原生支持 SSE，tokio-stream 处理背压 |
| Logging | tracing + tracing-subscriber | 0.1.x | High | Rust 异步应用标准日志框架，结构化日志支持 |
| Config | config-rs 或 serde deserialize | latest | Medium | 配置文件解析，支持 TOML/YAML/JSON |
| Error Handling | anyhow + thiserror | latest | High | anyhow 用于应用层，thiserror 用于库层 |

### Additional Dependencies

| Component | Library | Purpose |
|-----------|---------|---------|
| CORS | tower-http | 跨域支持（如需要） |
| Graceful Shutdown | tokio signal | 优雅关闭处理 |
| Connection Pool | reqwest connection pool (内置) | HTTP 连接复用 |
| CLI Args | clap | 命令行参数解析 |

### What NOT to Use

| Avoid | Why |
|-------|-----|
| Actix-web | 功能强大但更复杂，axum 更轻量且与 tokio 生态更统一 |
| Hyper (直接使用) | 过于底层，axum 已经提供良好的抽象 |
| Async-std | 生态不如 tokio 完善 |
| 自建 SSE 解析器 | axum/reqwest 已有成熟方案 |

## Build & Deploy

| Tool | Purpose |
|------|---------|
| Cargo | 构建和依赖管理 |
| Docker multi-stage build | 最小化镜像体积 |
| release profile优化 | 二进制性能优化 (opt-level, lto, codegen-units) |

---
*Stack research: 2026-04-27*
