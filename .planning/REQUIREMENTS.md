# Requirements: Anthropic-to-OpenAI Protocol Proxy

**Defined:** 2026-04-27
**Core Value:** Claude Code 能透明地通过此代理调用 OpenAI 兼容的后端服务，所有核心功能正常工作，用户无感知协议转换

## v1 Requirements

### Protocol Conversion

- [x] **PROT-01**: Proxy 接收 Anthropic Messages API 格式的请求并正确转换为 OpenAI Chat Completions 格式
- [x] **PROT-02**: Proxy 将 OpenAI Chat Completions 响应正确转换为 Anthropic Messages API 格式返回给客户端
- [ ] **PROT-03**: Proxy 支持 SSE 流式响应的双向转换（Anthropic typed events ↔ OpenAI data chunks）
- [ ] **PROT-04**: Proxy 正确处理流式响应的结束信号（OpenAI `data: [DONE]` → Anthropic `message_stop` event）

### Tool Use

- [ ] **TOOL-01**: Proxy 将 Anthropic 的工具定义（tools 数组）转换为 OpenAI 的函数定义格式
- [ ] **TOOL-02**: Proxy 将 Anthropic 的 tool_use content block 转换为 OpenAI 的 tool_calls 格式
- [ ] **TOOL-03**: Proxy 将 OpenAI 的工具调用响应转换为 Anthropic 的 tool_result content block
- [ ] **TOOL-04**: Proxy 支持并行工具调用（parallel tool calls）的格式转换

### Content Conversion

- [x] **CONT-01**: Proxy 正确转换文本消息（Anthropic content blocks ↔ OpenAI content string）
- [x] **CONT-02**: Proxy 正确转换 system 消息（Anthropic 独立 system 字段 ↔ OpenAI system role message）
- [x] **CONT-03**: Proxy 正确转换多轮对话上下文（消息角色和内容格式的双向映射）
- [ ] **CONT-04**: Proxy 正确转换图片内容（Anthropic image source block ↔ OpenAI image_url format）

### Infrastructure

- [ ] **CONF-01**: Proxy 支持通过配置文件定义模型名称映射规则
- [ ] **CONF-02**: Proxy 支持配置后端 OpenAI 兼容网关的 URL 和端口
- [ ] **AUTH-01**: Proxy 透传客户端发送的 API Key 到后端（不做密钥转换）
- [x] **ERRO-01**: Proxy 将 OpenAI 格式的错误响应转换为 Anthropic 格式的错误响应
- [ ] **LOGS-01**: Proxy 输出基本的请求日志（请求路径、状态码、耗时）
- [ ] **DOCK-01**: Proxy 提供 Dockerfile 支持一键构建和部署
- [ ] **DOCK-02**: Proxy 支持优雅关闭（处理完现有连接后退出）
- [ ] **HEAL-01**: Proxy 提供 /health 健康检查端点

## v2 Requirements

### Advanced Features

- **ADV-01**: Token 使用量统计和格式转换（input_tokens ↔ prompt_tokens）
- **ADV-02**: 多后端负载均衡（支持配置多个后端地址）
- **ADV-03**: 请求速率限制
- **ADV-04**: Prometheus metrics 暴露
- **ADV-05**: 请求追踪和链路 ID

## Out of Scope

| Feature | Reason |
|---------|--------|
| 用户认证/鉴权系统 | 代理是透明层，认证由后端处理 |
| 请求内容存储/持久化 | 无状态代理，不做数据持久化 |
| Web UI 管理界面 | v1 专注代理功能 |
| WebSocket 支持 | Claude Code 使用 SSE |
| Batch API 转换 | Claude Code 不使用 Batch API |
| Embeddings API 转换 | 不在 Messages API 范围内 |
| 响应缓存 | 代理应透明，不做缓存 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| PROT-01 | Phase 2 | Complete (02-01) |
| PROT-02 | Phase 2 | Complete (02-02) |
| PROT-03 | Phase 3 | Pending |
| PROT-04 | Phase 3 | Pending |
| TOOL-01 | Phase 3 | Pending |
| TOOL-02 | Phase 3 | Pending |
| TOOL-03 | Phase 3 | Pending |
| TOOL-04 | Phase 3 | Pending |
| CONT-01 | Phase 2 | Complete (02-01) |
| CONT-02 | Phase 2 | Complete (02-01) |
| CONT-03 | Phase 2 | Complete (02-01) |
| CONT-04 | Phase 4 | Pending |
| CONF-01 | Phase 1 | Pending |
| CONF-02 | Phase 1 | Pending |
| AUTH-01 | Phase 1 | Pending |
| ERRO-01 | Phase 2 | Complete (02-02) |
| LOGS-01 | Phase 1 | Pending |
| DOCK-01 | Phase 4 | Pending |
| DOCK-02 | Phase 4 | Pending |
| HEAL-01 | Phase 1 | Pending |

**Coverage:**
- v1 requirements: 20 total
- Mapped to phases: 20
- Unmapped: 0

---
*Requirements defined: 2026-04-27*
*Last updated: 2026-04-27 after initial definition*
