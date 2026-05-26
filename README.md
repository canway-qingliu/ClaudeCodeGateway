# anthropic-proxy

[![Rust](https://img.shields.io/badge/rust-1.80+-orange.svg)](https://www.rust-lang.org)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

本地 Anthropic → OpenAI 协议代理。启动一个 Anthropic 兼容的 API 服务，把 Claude Code 的请求实时转成 OpenAI 格式发给后端，再把响应转回来。零依赖部署，一个二进制搞定。

```
Claude Code ──Anthropic──▶  anthropic-proxy  ──OpenAI──▶  后端网关
  (本地)      /v1/messages    (127.0.0.1:8080)  /v1/chat/    (OpenAI 兼容)
                                                      completions
```

## 目录

- [快速开始](#快速开始)
- [配置方式](#配置方式)
  - [环境变量（零文件）](#环境变量零文件)
  - [配置文件（推荐）](#配置文件推荐)
- [配置项详解](#配置项详解)
- [手动测试](#手动测试)
- [构建与安装](#构建与安装)
- [排错指南](#排错指南)
- [技术栈](#技术栈)
- [开发命令](#开发命令)

## 快速开始

```bash
# 设置后端地址
export OPENAI_BASE_URL="https://api.openai.com"

# 启动代理
cargo run
```

代理监听 `http://127.0.0.1:8080`。验证：

```bash
curl http://127.0.0.1:8080/health   # → OK
```

### 接入 Claude Code

```bash
export ANTHROPIC_BASE_URL="http://127.0.0.1:8080"
export ANTHROPIC_API_KEY="你的后端 API Key"
claude
```

代理自动将 `x-api-key` 头转为 `Authorization: Bearer <key>` 发给后端。

> **注意**：`ANTHROPIC_BASE_URL` 填根地址（不带 `/v1/messages`），除非你的 Claude Code 版本要求完整路径。

## 配置方式

### 环境变量（零文件）

至少需要一个后端地址即可启动，无需任何配置文件：

```bash
export OPENAI_BASE_URL="https://api.openai.com"   # 必填
```

完整变量列表：

| 变量 | 说明 | 默认值 |
|------|------|--------|
| `PROXY_BACKEND_URL` | 后端基础 URL（优先级最高） | - |
| `OPENAI_BASE_URL` | 后端基础 URL | - |
| `PROXY_HOST` | 监听地址 | `127.0.0.1` |
| `PROXY_PORT` | 监听端口 | `8080` |
| `PROXY_LOG_FILE` | 日志文件路径 | 仅终端 |
| `PROXY_URL` | HTTP 代理地址 | - |

> **优先级**：`PROXY_BACKEND_URL` > `OPENAI_BASE_URL`。所有环境变量覆盖配置文件同名项。未设置 `PROXY_URL` 时，自动检测 `HTTPS_PROXY` / `ALL_PROXY` / `HTTP_PROXY`。

### 配置文件（推荐）

```bash
cp config.example.toml config.toml
```

```toml
[server]
host = "127.0.0.1"
port = 8080

[backend]
url = "https://api.openai.com"

[logging]
log_file = "logs/proxy.log"

[proxy]
# 需要代理访问后端时取消注释
# url = "http://127.0.0.1:7897"

[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
"claude-opus-4-7" = "gpt-4o"
```

```bash
cargo run                           # 默认读取 config.toml
cargo run -- --config my.toml       # 指定配置文件
```

## 配置项详解

### `[server]` — 监听地址与端口

默认 `127.0.0.1:8080`。不建议改为 `0.0.0.0` 除非明确需要局域网访问。

### `[backend]` — 后端网关

代理将请求转发到 `<backend.url>/v1/chat/completions`。任何 OpenAI 兼容网关均可接入。

### `[model_mapping]` — 模型名映射

Claude Code 发的是 Anthropic 模型名（如 `claude-sonnet-4-6`），如果后端只认 OpenAI 模型名，在此配置映射。未匹配的模型名原样透传。

### `[proxy]` — HTTP 代理

网络需要代理才能到达后端时配置。等价于 `PROXY_URL` 环境变量。

### `[logging]` — 文件日志

配置后日志同时输出到终端和文件。运行时可用 `RUST_LOG=debug` 开启详细日志。

## 功能概览

- Anthropic Messages API → OpenAI Chat Completions 双向转换
- SSE 流式输出（含 `message_start` / `content_block_delta` / `message_stop` 等完整事件序列）
- Tool Use 定义与调用转换，支持并行工具调用
- 模型名映射 + 请求/响应字段适配
- `x-api-key` → `Authorization: Bearer` 自动转换
- 调试 dump：解析失败的响应和发送失败的请求自动保存到 `/tmp/`
- 仅监听 `127.0.0.1`，本地安全

## 手动测试

### 健康检查

```bash
curl http://127.0.0.1:8080/health
```

### 非流式请求

```bash
curl http://127.0.0.1:8080/v1/messages \
  -H "Content-Type: application/json" \
  -H "x-api-key: $ANTHROPIC_API_KEY" \
  -d '{
    "model": "claude-sonnet-4-6",
    "max_tokens": 128,
    "messages": [{"role": "user", "content": "用一句话打个招呼。"}]
  }'
```

### 流式请求

```bash
curl -N http://127.0.0.1:8080/v1/messages \
  -H "Content-Type: application/json" \
  -H "x-api-key: $ANTHROPIC_API_KEY" \
  -d '{
    "model": "claude-sonnet-4-6",
    "max_tokens": 128,
    "stream": true,
    "messages": [{"role": "user", "content": "从 1 数到 5。"}]
  }'
```

## 构建与安装

```bash
cargo run                                    # 开发运行
cargo build --release                        # Release 构建
./target/release/anthropic-proxy --config config.toml  # 运行

cargo install --path .                       # 安装到系统
anthropic-proxy --config config.toml         # 全局运行
```

## 排错指南

### 后端连接超时

```
tcp connect error: Operation timed out
```

**排查**：`backend.url` 是否正确 → 网络和 DNS → 后端服务是否可达 → 是否需要配置 `PROXY_URL`。

### 响应解析失败

```
Failed to parse OpenAI response: expected value at line 1 column 1
```

HTTP 200 但 body 不是合法 JSON。常见原因：

- `backend.url` 配成了网页地址而非 API 地址
- 后端返回了 HTML / 纯文本 / 空响应
- API Key 无效，网关用 HTTP 200 包装了错误
- 映射后的模型名后端不支持

代理会将问题响应的原始内容保存到 `/tmp/gsd-resp-*-parse-error.bin`，并在日志打印 content-type、字节数和前 500 字符预览。

### 请求体 dump

后端发送失败时，转换后的 OpenAI 请求体会保存到：

```
/tmp/gsd-req-<id>-send-error.json
/tmp/gsd-req-<id>-stream-send-error.json
```

可直接用于 `curl` 复现。

## 技术栈

| 组件 | 选型 |
|------|------|
| 语言 | Rust (edition 2021) |
| 异步运行时 | Tokio |
| HTTP 服务 | Axum 0.8 |
| HTTP 客户端 | reqwest 0.12 |
| 序列化 | serde + serde_json |
| 配置 | TOML + clap |
| 日志 | tracing + tracing-subscriber |
| 流式处理 | futures-util + async-stream |

## 开发命令

```bash
cargo fmt                  # 格式化
cargo fmt --check          # 检查格式
cargo clippy               # Lint
cargo test --bin anthropic-proxy   # 单元测试
cargo test                 # 全部测试（集成测试需 TEST_API_KEY）
```

## 安全

- 默认仅监听 `127.0.0.1`，不暴露到网络
- API Key 不落盘，运行时透传
- `/tmp/gsd-*` 调试文件含请求内容，排查后建议清理
