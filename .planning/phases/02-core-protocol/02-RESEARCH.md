# Phase 2: Core Protocol - Research

**Researched:** 2026-04-27
**Phase:** 02-core-protocol
**Requirements:** PROT-01, PROT-02, CONT-01, CONT-02, CONT-03, ERRO-01

## 1. Anthropic Messages API — Request Format

**Endpoint:** `POST /v1/messages`
**Headers:** `x-api-key`, `anthropic-version: 2023-06-01`, `content-type: application/json`

**Minimal request:**
```json
{
  "model": "claude-sonnet-4-20250514",
  "max_tokens": 1024,
  "messages": [
    {"role": "user", "content": "Hello, world"}
  ]
}
```

**Key fields:**

| Field | Type | Required | OpenAI Equivalent |
|-------|------|----------|-------------------|
| `model` | string | required | `model` (after config mapping) |
| `messages` | array | required | `messages` (format conversion needed) |
| `max_tokens` | integer | required | `max_tokens` / `max_completion_tokens` |
| `system` | string or array | optional | system role message in `messages` |
| `temperature` | number | optional | `temperature` (pass through) |
| `top_p` | number | optional | `top_p` (pass through) |
| `top_k` | integer | optional | No equivalent — discard |
| `stop_sequences` | string[] | optional | `stop` |
| `stream` | boolean | optional | Phase 3 |
| `tools` | array | optional | Phase 3 |
| `metadata` | object | optional | No equivalent — discard |

**Content formats — two equivalent forms:**

Shorthand: `{"role": "user", "content": "Hello"}`
Full form: `{"role": "user", "content": [{"type": "text", "text": "Hello"}]}`

**Roles:** Only `user` and `assistant`. System prompts go in top-level `system` field.

**System field — two forms:**

String: `{"system": "You are helpful."}`
Array: `{"system": [{"type": "text", "text": "You are helpful."}]}`

## 2. Anthropic Messages API — Response Format

```json
{
  "id": "msg_013Zva2CMHLNnXjNJJKqJ2EF",
  "type": "message",
  "role": "assistant",
  "content": [
    {"text": "Hi!", "type": "text"}
  ],
  "model": "claude-sonnet-4-20250514",
  "stop_reason": "end_turn",
  "stop_sequence": null,
  "usage": {
    "input_tokens": 2095,
    "output_tokens": 503
  }
}
```

**`stop_reason` values:** `end_turn`, `max_tokens`, `stop_sequence`, `tool_use`, `pause_turn`, `refusal`

**`usage` object:** `input_tokens`, `output_tokens` (plus optional cache fields)

## 3. OpenAI Chat Completions API — Request Format

**Endpoint:** `POST /v1/chat/completions`
**Headers:** `Authorization: Bearer $KEY`, `Content-Type: application/json`

**Minimal request:**
```json
{
  "model": "gpt-4o",
  "messages": [
    {"role": "developer", "content": "You are a helpful assistant."},
    {"role": "user", "content": "Hello!"}
  ]
}
```

**Key fields:**

| Field | Type | Required | Anthropic Equivalent |
|-------|------|----------|---------------------|
| `model` | string | required | `model` |
| `messages` | array | required | `messages` + `system` |
| `max_tokens` | integer | optional (deprecated) | `max_tokens` |
| `max_completion_tokens` | integer | optional | `max_tokens` (preferred) |
| `temperature` | number | optional | `temperature` |
| `top_p` | number | optional | `top_p` |
| `stop` | string or array | optional | `stop_sequences` |

**Message roles:** `system`, `developer`, `user`, `assistant`, `tool`

**Content is plain string** (not content block array like Anthropic).

## 4. OpenAI Chat Completions API — Response Format

```json
{
  "id": "chatcmpl-B9MBs8CjcvOU2jLn4n570S5qMJKcT",
  "object": "chat.completion",
  "created": 1741569952,
  "model": "gpt-4.1-2025-04-14",
  "choices": [
    {
      "index": 0,
      "message": {
        "role": "assistant",
        "content": "Hello! How can I assist you today?",
        "refusal": null
      },
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 19,
    "completion_tokens": 10,
    "total_tokens": 29
  }
}
```

**`finish_reason` values:** `stop`, `length`, `tool_calls`, `content_filter`

## 5. OpenAI Error Format

```json
{
  "error": {
    "message": "Incorrect API key provided.",
    "type": "invalid_request_error",
    "param": null,
    "code": "invalid_api_key"
  }
}
```

| HTTP Status | Error Type |
|-------------|------------|
| 400 | `BadRequestError` |
| 401 | `AuthenticationError` |
| 403 | `PermissionDeniedError` |
| 404 | `NotFoundError` |
| 429 | `RateLimitError` |
| 500 | `InternalServerError` |

## 6. Anthropic Error Format

```json
{
  "type": "error",
  "error": {
    "type": "invalid_request_error",
    "message": "messages: roles must alternate..."
  }
}
```

| HTTP Status | Error Type |
|-------------|------------|
| 400 | `invalid_request_error` |
| 401 | `authentication_error` |
| 403 | `permission_error` |
| 404 | `not_found_error` |
| 429 | `rate_limit_error` |
| 500 | `api_error` |
| 529 | `overloaded_error` |

## 7. Critical Conversion Edge Cases

### 7a. System Prompt
- Anthropic top-level `system` → OpenAI `system`/`developer` role message at start of `messages`
- String or array content blocks → single string for OpenAI

### 7b. Content Format
- Anthropic array of text blocks → concatenate texts → OpenAI string
- OpenAI response string → wrap as `[{"type": "text", "text": "..."}]`
- Anthropic shorthand string → use directly

### 7c. Stop Reason Mapping

| OpenAI | Anthropic |
|--------|-----------|
| `stop` | `end_turn` |
| `length` | `max_tokens` |
| `tool_calls` | `tool_use` (Phase 3) |
| `content_filter` | `end_turn` (log warning) |

### 7d. Usage Mapping
- `prompt_tokens` → `input_tokens`
- `completion_tokens` → `output_tokens`

### 7e. ID Generation
- Must generate `msg_<random>` format IDs for Anthropic response

### 7f. Synthesized Response Fields

| Field | Source |
|-------|--------|
| `id` | Generate `msg_<random>` |
| `type` | Constant `"message"` |
| `role` | Constant `"assistant"` |
| `content` | Convert from OpenAI string |
| `model` | From request or response |
| `stop_reason` | Map from `finish_reason` |
| `stop_sequence` | Always `null` |
| `usage` | Map from OpenAI usage |

### 7g. Null Content
- OpenAI `content: null` → Anthropic empty content array `[]` or empty text block

### 7h. Non-Text Blocks (per D-13)
- `image`, `tool_use`, `tool_result` blocks: log and skip (Phase 3/4)
- Only extract `text` type blocks

### 7i. Error Conversion (per D-14/D-15)
- Map HTTP status → Anthropic error type
- Wrap in `{"type": "error", "error": {"type": "...", "message": "..."}}`
- Backend unreachable → `api_error` with 500

---

*Sources: Anthropic Messages API docs, OpenAI Chat Completions API docs*
