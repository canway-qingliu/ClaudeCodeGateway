# Anthropic-to-OpenAI Protocol Proxy

## What This Is

一个用 Rust 开发的高性能协议代理服务，对 Claude Code 伪装成 Anthropic API 服务器，将接收到的 Anthropic 协议请求实时转换为 OpenAI 协议格式，转发到第三方 OpenAI 兼容网关。让 Claude Code 能够通过 OpenAI 兼容的后端服务使用 AI 模型。

## Core Value

Claude Code 能透明地通过此代理调用 OpenAI 兼容的后端服务，所有核心功能（对话、工具调用、流式输出）正常工作，用户无感知协议转换。

## Requirements

### Validated

- [x] 支持 SSE 流式响应（Anthropic stream 格式 ↔ OpenAI stream 格式） — Validated in Phase 3: Streaming & Tool Use
- [x] 支持 Tool Use / 函数调用的双向协议转换 — Validated in Phase 3: Streaming & Tool Use

### Active

- [ ] 代理接收 Anthropic Messages API 格式的请求并正确转换为 OpenAI Chat Completions 格式
- [ ] 支持 Tool Use / 函数调用的双向协议转换
- [ ] 支持多模态输入（图片等）的协议转换
- [ ] 支持配置化模型名称映射（如 claude-sonnet-4-6 → gpt-4o）
- [ ] 支持透传认证（Claude Code 发送的 key 直接透传给后端）
- [ ] 云服务部署，支持 50+ 并发连接
- [ ] 基本的请求/错误日志输出

### Out of Scope

- 非 Messages API 的 Anthropic 端点（Completions、Embeddings 等）— Claude Code 主要使用 Messages API
- 内置限流/负载均衡 — 由基础设施层面处理
- 管理界面/Dashboard — v1 只做代理功能
- 请求缓存 — 代理是透明的，不做缓存
- 数据持久化 — 无状态代理，不存储请求

## Context

- **技术栈**: Rust + Tokio (async runtime) + Axum/Actix-web (HTTP server)
- **协议规范**: Anthropic Messages API (2023-06-01+) 和 OpenAI Chat Completions API (v1)
- **使用方式**: Claude Code 通过 `ANTHROPIC_API_BASE` 或类似配置指向代理地址
- **后端**: 第三方 OpenAI 兼容网关（如 one-api、new-api 等）
- **性能要求**: 大规模并发 (50+)，需要连接池和高效的异步处理
- **部署目标**: 云服务器，通过 Docker 或直接二进制部署

## Constraints

- **Tech stack**: Rust — 性能和安全性的核心要求
- **Protocol**: 必须严格兼容 Anthropic Messages API 和 OpenAI Chat Completions API 的规范
- **Compatibility**: 需要与 Claude Code 客户端完全兼容，不能有可见的协议差异
- **Streaming**: SSE 流式输出是 Claude Code 正常工作的硬性要求
- **Tool Use**: Claude Code 的核心功能依赖于工具调用，必须完整支持

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Anthropic → OpenAI 方向 | Claude Code 发送 Anthropic 格式，后端需要 OpenAI 格式 | — Pending |
| 透传认证 | 用户将后端 key 配置为 Claude Code 的 Anthropic key，代理直接透传 | — Pending |
| 配置化模型映射 | 不同后端支持不同模型名，需要灵活配置 | — Pending |
| 云部署大规模并发 | 架构需考虑连接池、优雅关闭等 | — Pending |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-04-27 after Phase 3 completion*
