# Phase 1: Foundation - Context

**Gathered:** 2026-04-27
**Status:** Ready for planning

<domain>
## Phase Boundary

代理服务器基础设施：能启动 HTTP 服务器、读取配置、透传请求到后端、记录日志、提供健康检查端点。Phase 1 不做协议转换，只做透明的请求转发以验证基础设施工作正常。

**Requirements:** CONF-01, CONF-02, AUTH-01, LOGS-01, HEAL-01

</domain>

<decisions>
## Implementation Decisions

### Configuration
- **D-01:** 配置文件使用 TOML 格式
- **D-02:** 配置文件路径通过命令行 `-c` 参数指定（如 `-c config.toml`）
- **D-03:** 支持环境变量覆盖关键字段（如后端 URL、监听端口、API key）
- **D-04:** 配置中包含：服务器监听地址/端口、后端 URL、模型映射规则、日志设置

### Project Structure
- **D-05:** 扁平模块结构，文件包括：`src/main.rs`（入口）、`src/config.rs`（配置管理）、`src/server.rs`（HTTP 服务器）、`src/proxy.rs`（请求转发）
- **D-06:** Phase 1 为纯透传代理，不做任何协议解析或转换，直接转发原始请求体

### Model Mapping
- **D-07:** 精确字符串映射规则（如 `claude-sonnet-4-6 = "gpt-4o"`）
- **D-08:** 请求中的模型名不在映射表中时，直接透传原始模型名给后端

### Logging
- **D-09:** 纯文本日志格式（人可读）
- **D-10:** 日志同时输出到 stdout 和文件（如 `logs/proxy.log`）
- **D-11:** 记录字段：请求路径、HTTP 方法、响应状态码、耗时、模型名

### Claude's Discretion
- 具体配置文件的 TOML 结构设计
- 日志轮转策略
- 错误处理细节
- Cargo 依赖的精确版本选择

</decisions>

<specifics>
## Specific Ideas

- 命令行参数使用 clap 解析
- 使用 tracing + tracing-subscriber 做日志
- 使用 serde + toml 做配置文件解析
- Phase 1 的重点是让服务器能跑起来并透传请求，验证端到端连通性

</specifics>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Project Context
- `.planning/PROJECT.md` — 项目愿景、核心价值、约束
- `.planning/REQUIREMENTS.md` — Phase 1 需求：CONF-01, CONF-02, AUTH-01, LOGS-01, HEAL-01
- `.planning/ROADMAP.md` — Phase 1 定义和成功标准
- `.planning/research/STACK.md` — 技术栈推荐（Axum, Tokio, reqwest, serde）
- `.planning/research/ARCHITECTURE.md` — 系统架构设计

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- 无（greenfield 项目）

### Established Patterns
- 无（第一个阶段）

### Integration Points
- 代理是独立二进制，无外部系统集成点
- Claude Code 通过 `ANTHROPIC_API_BASE` 配置指向代理地址

</code_context>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope

</deferred>

---

*Phase: 01-foundation*
*Context gathered: 2026-04-27*
