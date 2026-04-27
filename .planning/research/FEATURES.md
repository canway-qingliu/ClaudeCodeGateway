# Features Research: Anthropic-to-OpenAI Protocol Proxy

**Researched:** 2026-04-27
**Domain:** LLM API Protocol Proxy

## Table Stakes (必须有)

### 协议转换
| Feature | Complexity | Notes |
|---------|------------|-------|
| Anthropic Messages → OpenAI Chat Completions 请求转换 | 高 | 消息格式、角色映射、内容结构完全不同 |
| OpenAI Chat Completions → Anthropic Messages 响应转换 | 高 | 响应结构差异大 |
| SSE 流式响应双向转换 | 高 | 事件格式不同（Anthropic 用 typed events，OpenAI 用 data chunks） |
| API Key 透传 | 低 | 直接转发 Authorization header |

### 核心功能
| Feature | Complexity | Notes |
|---------|------------|-------|
| Tool Use / 函数调用转换 | 极高 | Anthropic 和 OpenAI 的工具调用格式差异巨大 |
| 多轮对话上下文转换 | 中 | 消息角色和内容格式映射 |
| 模型名称映射 | 低 | 配置文件中的映射规则 |
| 错误响应转换 | 中 | 两端错误格式不同，需要正确转换 |
| 多模态内容转换（图片） | 中 | Anthropic 用 content blocks，OpenAI 用 image_url |

### 运行能力
| Feature | Complexity | Notes |
|---------|------------|-------|
| HTTP 服务器 | 低 | axum 标准功能 |
| 健康检查端点 | 低 | /health 端点 |
| 优雅关闭 | 低 | 处理完现有连接后关闭 |
| 配置文件 | 低 | TOML/YAML 配置 |

## Differentiators (可选增强)

| Feature | Complexity | Notes |
|---------|------------|-------|
| Token 使用量统计和转换 | 中 | 两端 token 计数格式不同 |
| 请求日志和审计 | 低 | 结构化日志 |
| 多后端负载均衡 | 中 | 支持配置多个后端地址 |
| 速率限制 | 中 | 后端 API 调用频率控制 |
| 缓存支持 | 高 | 相同请求缓存（增加复杂度） |
| Prometheus metrics | 中 | 运行时指标暴露 |
| Docker 一键部署 | 低 | Dockerfile + docker-compose |

## Anti-Features (不应该做)

| Feature | Why Not |
|---------|---------|
| 用户认证/鉴权系统 | 代理是透明层，认证由后端处理 |
| 请求内容存储/持久化 | 无状态代理，不做数据持久化 |
| 自定义模型训练/微调 | 超出代理范围 |
| Web UI 管理界面 | v1 专注代理功能 |
| WebSocket 支持 | Claude Code 使用 SSE，不需要 WebSocket |
| 批处理 API | Claude Code 不使用 Batch API |

## Feature Dependencies

```
基础 HTTP 服务 → 消息格式转换 → 流式响应转换 → Tool Use 转换
                                    ↓
                              多模态转换
                                    ↓
                              错误处理转换
```

构建顺序：先基础 → 再流式 → 再高级功能

---
*Features research: 2026-04-27*
