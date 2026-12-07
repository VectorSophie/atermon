# Competitor analysis

Evidence levels used throughout R0:

- **A**: advertised (README, docs, website).
- **S**: verified in source at the pinned commit (file named).
- **T**: personally exercised in the lab.

Commits are listed in `research/revisions.md`. Clones are kept outside the repo.

## Summary

The "PTY + headless emulator + CLI/MCP + wait/snapshot" pattern is now a commodity. At least 15 projects implement it, about half on libghostty-vt.

None of them combines the following:

1. a long-lived session that is **shared** by humans, agents and programs at the same time;
2. **explicit control ownership** and revision-aware input;
3. **observable input delivery** states;
4. a **documented, versioned wire protocol** that is independent of the CLI.

`provide-uterm` comes closest in concept, but it isn't a viable foundation. `tui-test` is the best testing product, but it is single-user and test-scoped.

| project | lang / licence | emulator | session model | waits | input | multi-client | remote | protocol |
|---|---|---|---|---|---|---|---|---|
| coder/agent-tty 0.5.0 | TS, Apache-2.0 | libghostty-vt (native, optional) or ghostty-web | detached host per session, Unix socket | text/regex, idle, screen-stable, cursor; `run` sentinel | type, paste, keys, mouse, signal | read-only dashboard | no | NDJSON RPC (internal) |
| anomalyco/terminal-control 1.2.1 | Rust, MIT | libghostty-vt 0.2.1 (Rust) | daemon per session (Unix) + stdio driver | text, idle, exit; capture reason | keys, mouse via ghostty encoder | no | no | JSONL driver v2, capability negotiation; MCP |
| provide-io/provide-uterm | Py/Go/C#/TS, AGPL-3.0-or-later (SPDX headers only) | pyte server, xterm.js browser | hub with roles, leases, resume tokens | n/a | via hub | yes (viewer/operator/admin) | yes (WS, tunnels) | DLE/STX JSON frames inline in the byte stream |
| computer-agent-labs/terminal-use | TS, MIT | @xterm/headless | in-process MCP | foreground pgrp + quiet; regex | type, press, click (refuses without mouse mode) | attach socket, no arbitration | no | MCP only |
| montanaflynn/headless-terminal | Go, MIT | libghostty-vt via cgo | daemon, Unix socket | AND-composed idle/change/text/cursor/exit | vim-notation keys | read-only `watch` | no | internal |
| compoundingtech/pty | Rust, **no licence** | libghostty-vt | daemon per session, actor thread | n/a (library) | budgeted input | yes | via external `fabric dial` | binary per-session protocol + conformance suite |
| microsoft/tui-test 0.1.1 | Rust, MIT | alacritty (default), ghostty, rio, xterm.js-in-QuickJS | test harness + daemon | expect text, locators | keys, mouse, encode_key from backend | no | no | FFI (JS/Py/Go) |
| tsl0922/ttyd | C, MIT | none server-side; xterm.js in browser | **new process per WebSocket** | none | raw | no shared state | yes (WS) | 1-byte command prefix |

## Per project

### coder/agent-tty (681bc58, v0.5.0, Apache-2.0)
- **S** The CLI spawns a detached per-session Node host. The CLI talks to it over NDJSON RPC on a Unix socket in `/tmp/agent-tty-<uid>/` with mode 0600, using node-pty.
- **S** An append-only `events.jsonl` (input, output, resize, marker, signal, exit, contiguous `seq`) is replayed into the renderer for every snapshot and wait. **Limitation:** at the 50 MB cap, recording silently stops except for the exit marker.
- **S** `terminalQueryResponder.ts` answers OSC 10/11, DSR 5n and XTGETTCAP Tc/RGB, and deliberately declines DECRQSS SGR. It was motivated by a neovim 0.12 startup error when queries go unanswered. This confirms E1: real apps block or degrade without query answers.
- **S** `run` injects the command plus an APC sentinel printed by the shell, so completion is cooperative. It does not capture exit status.
- **T** (E7) REPL round-trip correct; about 450–1000 ms per CLI call. `wait --idle-ms 500` returned 957 ms into a silent 3 s command: a false ready.
- **Gaps for Atermon:** no multi-client control and no remote access; the dashboard is read-only; Linux and macOS only.

### anomalyco/terminal-control (6c255aa, v1.2.1, MIT)
- **S** Built on Rust, the `libghostty-vt` 0.2.1 bindings, portable-pty 0.9, rmcp and resvg.
- **S** The driver protocol (`protocolVersion` 2) negotiates capabilities. `capture` returns a frame plus a reason (`idle|deadline|exited|outputclosed`). Frame schemas are published as JSON Schema.
- **S** Mouse input goes through ghostty's `mouse::Encoder` configured from terminal state, so it honours the app's negotiated mode (SGR, pixel, any-event). It fails loudly when the app has not enabled mouse reporting. **Adopt this pattern.**
- **S** An opt-in semantic protocol: a private Unix socket advertised through `TERMCTRL_SEMANTIC_SOCKET`, with NDJSON hello/ready messages and `semantic.snapshot`. It ships an OpenTUI adapter that emits a node tree with roles, labels and focus. It is pull-only, with no events and no actions. This is the only cooperative app-semantics channel found in the wild.
- **S** `perf/agent-rendering.md` measures about 6 ms for a send→wait→show round trip on a persistent driver.
- **T** (E7) Installed with `cargo install terminal-control@1.2.1` (Rust 1.93, Zig 0.15.2). REPL round-trip correct at about 3–25 ms per CLI call. A text wait matched the *echoed command line* 12 ms after send (inherent to plain text waits). The CLI has no idle wait; driver mode has one, which I didn't test.
- **Gaps:** single controller, no remote, no arbitration; sessions are Unix-only.

### provide-io/provide-uterm (8979129)
- **S** About 4.8k files and roughly 865k lines across Python, Go, C# and TypeScript, plus Cloudflare Workers ports.
- **S** The hub has viewer, operator and admin roles, hijack **leases** (expire, extend, force-release), resume tokens, presence, JSONL recording, 28 MCP tools, and telnet/ssh/pty connectors.
- **S** The server-side emulator is pyte, which scored 57/75 on real-app screens in E2 with no alternate screen. The browser uses xterm.js.
- **Licence:** SPDX headers say AGPL-3.0-or-later, but there is no LICENSE file. It is AGPL-compatible in spirit, but I wouldn't depend on it without clarification.
- **Takeaway:** prior art for leases, roles and resume, which helps defend against "novelty" claims. The scale, near-zero adoption and pyte backend make it unsuitable as a base.

### computer-agent-labs/terminal-use (6ba70d3, MIT)
- **S** The `wait` default asks the kernel for the foreground process group (via node-pty `.process`) and adds a quiet period, falling back to 2 s quiet. That is heuristic H2+H1 in E3, which scored 10/21 and 13/21.
- **S** `click` refuses when the app has not enabled mouse tracking.
- **S** The attach socket uses `[type u8][len u32 BE][payload]` framing. A human types alongside the agent with no arbitration.

### montanaflynn/headless-terminal (92993b2, MIT)
- **S** Wait conditions are AND-composed (Idle, Change, Text/RE2, Cursor, Exit, Timeout), and the condition that fired is reported. **Adopt:** composable waits that report their trigger.
- **S** Builds ghostty from a pinned SHA via CMake FetchContent and needs Zig 0.16. **T** The lab build did not produce a binary; I didn't pursue it.
- Its binary is named `ht`, which collides with andyk/ht.

### compoundingtech/pty (d0e816a, **no licence**)
- **S** A single actor thread owns the non-`Send` libghostty terminal. A screen snapshot reflects every byte received before it.
- **S** Backpressure: a 1 MiB input budget is shared across clients. When the reader blocks, senders block and nothing is dropped. Each client's output queue is capped at 64 MiB; overflowing it closes **only that client** (`ClientTooSlow`) and the session continues.
- **S** It has an explicit close-path contract: only a received EXIT establishes child status, and EOF means connection loss.
- **S** `pty-conformance` is a black-box protocol suite that runs against either implementation.
- With no licence, nothing can be reused. It is the best design reference for the runtime core.

### microsoft/tui-test (9d65d67, v0.1.1, MIT)
- **S** An `Emulator` trait with four backends: alacritty_terminal 0.26, libghostty-rs, rio-vt, and xterm.js running in embedded QuickJS. A conformance suite of 88 functions requires every backend to produce the same grid.
- **S** Known differences are declared as a `Divergence` enum, for example `NoLegacyAlternateScreen` for alacritty and rio, and `NoKittyKeyboard` for xterm.js. **E2b independently reproduced** the alacritty `?47` gap.
- **S** Windows ConPTY with bundled assets. Shell-integration scripts inject OSC 133 and OSC 7 for seven shells.
- **T** The release asset `tui-test-native-0.1.1-x86_64-unknown-linux-gnu.tar.gz` exists. My install script looked for a binary named `tui-test` and found none, so the CLI is not exercised.
- **Takeaway:** the strongest validation of the "engine behind a trait plus conformance suite" approach. It is a test product, not a runtime.

### tsl0922/ttyd (2922cb8, MIT)
- **S** `protocol.c` spawns a **new process per WebSocket connection**, so a reconnect gets a new process. Sharing requires tmux or screen inside.
- **S** There is no server-side terminal state. Client-driven PAUSE/RESUME stops reading the PTY.
- **S** Read-only by default since 1.7 (`-W` makes it writable). Supports basic auth or an auth-header proxy, origin checks and `max_clients`.
- **Baseline role:** "terminal in a browser" is solved. Atermon's browser story is only interesting with a persistent shared session and structured state.

## Adjacent agent tools (source spot-checks)

- **andyk/ht** (ed569e9, stale since 2025-07): a JSON-lines stdio API. `snapshot.seq` is a VT sequence that recreates the state. ALiS live stream to asciinema-player.
- **npcterm** (e22ac1e): `WaitingForInput` means the foreground process is the shell (`status/query.rs`). E3 shows this is wrong for 10 of the 21 scenarios.
- **agent-tui, hty, terminal-mcp, tui-mcp, termmirror, tmux-mcp**: node-pty or portable-pty, plus xterm-headless or `tmux capture-pane`, plus MCP. A commodity.

## What is actually open

1. **Shared session semantics:** many clients, one authoritative state, explicit control handoff. Only uterm has this, inside a monolith.
2. **Input you can reason about:** revision-guarded sends and delivery states (E5). No project found exposes TIOCINQ-based "delivered and read" state.
3. **A versioned protocol as the product**, with a conformance suite, so clients and backends are interchangeable. terminal-control and pty come closest.
4. **Honest readiness:** kernel hints plus cooperative signals (OSC 133, app semantic socket), reported as evidence rather than a single boolean (E3).
