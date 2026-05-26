# anthropic-proxy

本地 Anthropic 到 OpenAI 协议代理，让 Claude Code 可以通过 OpenAI 兼容后端运行。

它会在本机启动一个 Anthropic 兼容 API 服务，接收 Claude Code 的 `/v1/messages` 请求，转换成 OpenAI Chat Completions 格式发给后端，再把响应转换回 Claude Code 能识别的 Anthropic 格式。

适合场景：本地运行、无需部署服务、用一个小工具把 Claude Code 接到 OpenAI 兼容网关。

## 功能概览

- 支持 Anthropic Messages API：`/v1/messages`
- 支持 OpenAI Chat Completions 后端：`/v1/chat/completions`
- 支持流式输出 SSE
- 支持 Tool Use / 函数调用转换
- 支持模型名映射
- 支持后端 HTTP 代理
- 支持终端日志和文件日志
- 默认只监听 `127.0.0.1`，适合本地使用

## 最快启动

准备一个 OpenAI 兼容后端地址，例如：

```text
https://api.openai.com
```

启动代理：

```bash
export OPENAI_BASE_URL="https://api.openai.com"
cargo run
```

启动后本地地址是：

```text
http://127.0.0.1:8080
```

健康检查：

```bash
curl http://127.0.0.1:8080/health
```

返回 `OK` 表示代理已启动。

## Claude Code 使用方式

让 Claude Code 访问本地代理，并把你的后端 API Key 填给 Claude Code。

```bash
export ANTHROPIC_BASE_URL="http://127.0.0.1:8080"
export ANTHROPIC_API_KEY="你的后端 API Key"
claude
```

代理会把 Claude Code 发来的 `x-api-key` 转成后端需要的：

```text
Authorization: Bearer <你的后端 API Key>
```

注意：Base URL 通常填写 `http://127.0.0.1:8080`，不要带 `/v1/messages`。除非你的 Claude Code 配置项明确要求填写完整接口地址。

如果 `ANTHROPIC_BASE_URL` 没有生效，请使用你当前 Claude Code 版本支持的 API Base URL 配置方式，目标地址仍然填：

```text
http://127.0.0.1:8080
```

## 推荐配置文件方式

复制示例配置：

```bash
cp config.example.toml config.toml
```

编辑 `config.toml`：

```toml
[server]
host = "127.0.0.1"
port = 8080

[backend]
url = "https://api.openai.com"

[logging]
log_file = "logs/proxy.log"

[proxy]
# 如果访问后端需要本地代理，取消下一行注释
# url = "http://127.0.0.1:7897"

[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
"claude-opus-4-7" = "gpt-4o"
```

启动：

```bash
cargo run
```

如果配置文件不叫 `config.toml`，可以显式指定：

```bash
cargo run -- --config config.toml
```

## 配置说明

### server

```toml
[server]
host = "127.0.0.1"
port = 8080
```

`host` 是监听地址。默认建议保持 `127.0.0.1`，只允许本机访问。

`port` 是本地端口。默认是 `8080`。

### backend

```toml
[backend]
url = "https://api.openai.com"
```

`url` 是 OpenAI 兼容后端的基础地址。代理会把 Claude Code 的 `/v1/messages` 转发到：

```text
<backend.url>/v1/chat/completions
```

### model_mapping

```toml
[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
```

Claude Code 发送的是 Anthropic 模型名。如果你的后端只支持 OpenAI 模型名，可以在这里映射。

没有配置映射的模型会原样转发。

### proxy

```toml
[proxy]
url = "http://127.0.0.1:7897"
```

如果你的网络访问后端需要代理，在这里配置 HTTP 代理。

也可以用环境变量：

```bash
export PROXY_URL="http://127.0.0.1:7897"
```

### logging

```toml
[logging]
log_file = "logs/proxy.log"
```

配置后日志会同时输出到终端和文件。

## 环境变量

没有 `config.toml` 时，至少需要设置一个后端地址：

```bash
export OPENAI_BASE_URL="https://api.openai.com"
```

完整环境变量：

```bash
PROXY_BACKEND_URL=https://api.openai.com
OPENAI_BASE_URL=https://api.openai.com
PROXY_HOST=127.0.0.1
PROXY_PORT=8080
PROXY_LOG_FILE=logs/proxy.log
PROXY_URL=http://127.0.0.1:7897
```

优先级说明：

- `PROXY_BACKEND_URL` 优先于 `OPENAI_BASE_URL`
- 环境变量会覆盖 `config.toml` 中的同名配置
- `PROXY_URL` 优先于配置文件里的 `[proxy].url`

如果没有设置 `PROXY_URL`，程序还会尝试读取这些通用代理变量：

```bash
HTTPS_PROXY=http://127.0.0.1:7897
ALL_PROXY=http://127.0.0.1:7897
HTTP_PROXY=http://127.0.0.1:7897
```

## 手动测试

### 检查服务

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
    "messages": [
      {"role": "user", "content": "用一句话打个招呼。"}
    ]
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
    "messages": [
      {"role": "user", "content": "从 1 数到 5。"}
    ]
  }'
```

## 构建和安装

开发运行：

```bash
cargo run
```

构建 release：

```bash
cargo build --release
```

运行 release 二进制：

```bash
./target/release/anthropic-proxy --config config.toml
```

安装到本机：

```bash
cargo install --path .
```

安装后运行：

```bash
anthropic-proxy --config config.toml
```

## 日志和排错

### 开启详细日志

```bash
RUST_LOG=debug cargo run
```

### 后端连接超时

典型日志：

```text
tcp connect error: Operation timed out
```

含义：本地代理连不上后端。

处理方式：

- 检查 `backend.url` 是否正确
- 检查网络和 DNS
- 检查后端服务是否可用
- 如果需要代理，配置 `PROXY_URL`

### 后端返回 200 OK 但解析失败

典型日志：

```text
Failed to parse OpenAI response: expected value at line 1 column 1
```

含义：后端 HTTP 状态码是 `200 OK`，但响应体不是 OpenAI Chat Completions JSON。

常见原因：

- `backend.url` 配成了网页地址，不是 API 地址
- 后端返回 HTML、纯文本或空响应
- 非流式请求收到了 SSE 响应
- API Key 无效，但网关用 HTTP 200 包装了错误
- 映射后的模型名后端不支持

代理会把解析失败的响应保存到：

```text
/tmp/gsd-resp-<request-id>-parse-error.bin
```

也会在日志中打印响应 `content-type`、字节数和前 500 个字符 preview。

### 请求体 dump

后端发送失败时，代理会把转换后的 OpenAI 请求体保存到：

```text
/tmp/gsd-req-<request-id>-send-error.json
/tmp/gsd-req-<request-id>-stream-send-error.json
```

这些文件可用于手动复现后端请求。

## 开发命令

格式化：

```bash
cargo fmt
```

检查格式：

```bash
cargo fmt --check
```

运行离线单元测试：

```bash
cargo test --bin anthropic-proxy
```

运行全部测试：

```bash
cargo test
```

注意：集成测试可能需要设置 `TEST_API_KEY`，否则会失败。

## 安全说明

- 默认监听 `127.0.0.1`，只允许本机访问。
- 不建议把 `host` 改成 `0.0.0.0`，除非明确需要局域网访问。
- 代理不会持久化保存 API Key，但运行时会透传请求 Header。
- `/tmp` 下的调试 dump 文件可能包含请求内容和上下文，排查完成后建议删除。
