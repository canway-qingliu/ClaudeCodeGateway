# anthropic-proxy

`claude-proxy` 是一个给 Claude Code 本地使用的 Anthropic 到 OpenAI 协议代理。它在本机伪装成 Anthropic API 服务，接收 Claude Code 发来的 Anthropic Messages API 请求，再转换成 OpenAI Chat Completions 格式转发到 OpenAI 兼容后端。

这个项目的目标是做成一个本地运行的小工具。

## 功能

- 在 `/v1/messages` 接收 Anthropic Messages API 请求。
- 将 Anthropic 请求转换为 OpenAI Chat Completions 请求。
- 将 OpenAI 响应转换回 Anthropic Messages 响应。
- 支持流式响应。
- 支持 Claude Code 的 Tool Use / 函数调用协议转换。
- 将 Claude 请求里的 `x-api-key` 转成后端使用的 `Authorization: Bearer ...`。
- 支持模型名称映射，例如把 `claude-sonnet-4-6` 映射为 `gpt-4o`。

## 环境要求

- 已安装 Rust 工具链。
- 一个 OpenAI 兼容后端地址。
- 一个后端 API Key。

OpenAI 兼容后端可以是 OpenAI API、one-api、new-api 或类似网关。

## 快速开始

只使用环境变量启动：

```bash
export OPENAI_BASE_URL="https://api.openai.com"
cargo run
```

代理默认启动在：

```text
http://127.0.0.1:8080
```

Anthropic 兼容接口地址是：

```text
http://127.0.0.1:8080/v1/messages
```

## 使用配置文件启动

创建本地配置文件：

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
# url = "http://127.0.0.1:7897"

[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
"claude-opus-4-7" = "gpt-4o"
```

指定配置文件启动：

```bash
cargo run -- --config config.toml
```

如果当前目录存在 `config.toml`，也可以直接启动，程序会自动读取：

```bash
cargo run
```

## Claude Code 配置

把 Claude Code 的 Anthropic API 地址指向本地代理，并把后端 API Key 当作 Anthropic API Key 使用。

示例：

```bash
export ANTHROPIC_BASE_URL="http://127.0.0.1:8080"
export ANTHROPIC_API_KEY="your-backend-api-key"
claude
```

不同版本的 Claude Code 对 Base URL 环境变量的支持可能不同。如果 `ANTHROPIC_BASE_URL` 没有生效，请使用你当前 Claude Code 版本支持的 API Base URL 配置方式，并设置为：

```text
http://127.0.0.1:8080
```

除非客户端明确要求填写完整接口地址，否则 Base URL 不要带 `/v1/messages`。代理内部已经暴露了 `/v1/messages`。

## 环境变量

`config.toml` 不是必须的。如果没有配置文件，程序会读取 `PROXY_BACKEND_URL` 或 `OPENAI_BASE_URL`。

支持这些环境变量覆盖配置：

```bash
PROXY_BACKEND_URL=https://api.openai.com
OPENAI_BASE_URL=https://api.openai.com
PROXY_HOST=127.0.0.1
PROXY_PORT=8080
PROXY_LOG_FILE=logs/proxy.log
PROXY_URL=http://127.0.0.1:7897
```

`PROXY_BACKEND_URL` 优先级高于 `OPENAI_BASE_URL`。

## 模型映射

Claude Code 会发送 Anthropic 模型名，而你的后端可能只支持 OpenAI 风格的模型名。可以在 `config.toml` 中配置映射：

```toml
[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
"claude-opus-4-7" = "gpt-4o"
```

如果某个模型没有配置映射，代理会原样转发模型名。

## HTTP 代理

如果本机访问后端需要走 HTTP 代理，可以设置 `PROXY_URL`：

```bash
export PROXY_URL="http://127.0.0.1:7897"
cargo run
```

也可以写入 `config.toml`：

```toml
[proxy]
url = "http://127.0.0.1:7897"
```

如果没有设置 `PROXY_URL`，程序还会读取常见代理环境变量：

```bash
HTTPS_PROXY=http://127.0.0.1:7897
ALL_PROXY=http://127.0.0.1:7897
HTTP_PROXY=http://127.0.0.1:7897
```

## 健康检查

检查本地服务是否运行：

```bash
curl http://127.0.0.1:8080/health
```

预期响应：

```text
OK
```

访问根路径可以看到简单状态提示：

```bash
curl http://127.0.0.1:8080/
```

## 手动 API 测试

发送一个最小的 Anthropic Messages 请求：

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

流式请求测试：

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

## 日志

默认日志输出到终端。

如果需要同时写入文件：

```bash
export PROXY_LOG_FILE="logs/proxy.log"
cargo run
```

也可以写入 `config.toml`：

```toml
[logging]
log_file = "logs/proxy.log"
```

用 `RUST_LOG` 控制日志级别：

```bash
RUST_LOG=debug cargo run
```

## 故障排查

### 后端连接超时

示例日志：

```text
tcp connect error: Operation timed out
```

这表示本地代理无法连接到后端地址。请检查网络、DNS、后端服务状态，或者配置 `PROXY_URL` 走代理。

### 后端返回 200 OK 但解析失败

示例日志：

```text
Failed to parse OpenAI response: expected value at line 1 column 1
```

这表示后端返回了 `200 OK`，但响应体不是 OpenAI Chat Completions JSON。常见原因：

- 后端地址配置到了网页地址，而不是 API 地址。
- 后端返回了 HTML、纯文本或空响应。
- 非流式请求却收到了 SSE 响应。
- API Key 无效，但网关用 HTTP 200 包了一层错误信息。
- 映射后的模型名后端不支持。

代理会把解析失败的响应 dump 到 `/tmp`：

```text
/tmp/gsd-resp-<request-id>-parse-error.bin
```

可以查看日志中的 preview，或者打开 dump 文件确认后端实际返回了什么。

### 请求体 dump

当后端发送失败时，转换后的 OpenAI 请求体会 dump 到 `/tmp`：

```text
/tmp/gsd-req-<request-id>-send-error.json
/tmp/gsd-req-<request-id>-stream-send-error.json
```

这些文件可以用来手动复现后端请求。

## 常用命令

格式化代码：

```bash
cargo fmt
```

运行离线单元测试：

```bash
cargo test --bin anthropic-proxy
```

构建 release 二进制：

```bash
cargo build --release
```

运行 release 二进制：

```bash
./target/release/anthropic-proxy --config config.toml
```

从当前仓库安装到本机：

```bash
cargo install --path .
```

安装后运行：

```bash
anthropic-proxy --config config.toml
```

## 安全说明

- 默认监听地址是 `127.0.0.1`，只有本机可以访问。
- 不建议把 `host` 改成 `0.0.0.0`，除非你明确知道会暴露到哪些网络。
- 代理不会持久化保存 API Key，但请求运行时会透传 Header。
- `/tmp` 下的调试 dump 文件可能包含请求内容，如有敏感信息请及时删除。
