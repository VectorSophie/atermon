# Architecture

![Clients speak atermon/0 to a local daemon that owns sessions, observation and operations](architecture.svg)

## Pieces

| path | licence | what |
|---|---|---|
| `crates/atermon-protocol` | Apache-2.0 | wire types for `atermon/0`, and a blocking client |
| `crates/atermon/src/server.rs` | AGPL-3.0 | daemon: registry, authorization (`Conn::session`, `Conn::admin` are the only checks), the transport-independent `serve()` |
| `crates/atermon/src/session.rs` | | one actor thread per session: PTY, engine, revision, input lease, waits |
| `crates/atermon/src/engine/` | | the `Engine` trait; libghostty-vt (default) and alacritty_terminal |
| `crates/atermon/src/view.rs` | | the observation model: elements, evidence, rendered views, the outline |
| `crates/atermon/src/apps.rs` | | profile format, validation, the demonstration compiler |
| `crates/atermon/src/ops.rs` | | running operations, `select`, recording, compatibility, checks |
| `crates/atermon/src/cli_apps.rs`, `main.rs` | | the CLI |
| `crates/atermon/src/web.rs` | | optional `web` feature: WebSocket and browser client |
| `sdk/python` | Apache-2.0 | stdlib-only SDK and the MCP adapter (`atermon-mcp`) |
| `spec/protocol.md` | Apache-2.0 | the protocol |

## Principles

- **One protocol for everyone.** The CLI, SDK, MCP adapter, SSH bridge and operations all go through the same
  calls, with the same scope and input lease. Operations get no back door.
- **Evidence over heuristics.** Observations and results carry how they are known. An inference is never
  reported at a higher level than its evidence.
- **Reuse proven engines.** The terminal emulator is libghostty-vt, not our own.
- **Local first.** No network service in the default build, no cloud service, no model in the runtime.
- **A PTY is not a sandbox.** Sessions run with your privileges.

## Why

The decisions, with what was measured before each was made: [design](design/README.md).
