# CLAUDE.md

## Project: Anthropic-to-OpenAI Protocol Proxy

Rust protocol proxy that makes Claude Code believe it's talking to an Anthropic API server while transparently converting requests to OpenAI format.

## Workflow

This project uses GSD (Get Shit Done) workflow. Planning docs are in `.planning/`.

### Before starting work:
- Read `.planning/STATE.md` for current status
- Read `.planning/PROJECT.md` for project context

### Key commands:
- `/gsd-discuss-phase N` — Gather context for a phase
- `/gsd-plan-phase N` — Create detailed execution plan
- `/gsd-execute-phase N` — Execute a phase
- `/gsd-progress` — Check overall progress
- `/gsd-settings` — Update workflow preferences

## Tech Stack

- **Language:** Rust
- **Runtime:** Tokio (async)
- **HTTP Server:** Axum
- **HTTP Client:** reqwest
- **Serialization:** serde + serde_json
- **Logging:** tracing
- **Config:** TOML/YAML + serde
