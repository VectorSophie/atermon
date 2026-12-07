# Atermon: notes for agents working in this repo

Atermon is an open runtime and protocol that makes existing CLI/TUI apps accessible to humans, agents and software (`atermon expose -- nvim`). Licences: runtime **AGPL-3.0-only**; protocol spec, `atermon-protocol` crate and SDKs **Apache-2.0**.

**Status:** R0 (research) approved, on `research/r0`. R1 (minimal working runtime) is on `r1/runtime`. R1 decisions and deviations from R0 are in ADR 0007.

## Story and principles

- **Origin:** agents and programs struggle with interactive terminal apps, even though mature emulation, remote-access and real-time technology exists. The aim is for apps to become persistent, addressable, observable, interactable resources without the apps being rewritten. AI agents are one client type among humans, browsers and programs.
- **Goal:** infrastructure others build on (a protocol plus a runtime), not another isolated terminal utility.
- **Principles:**
  - local-first; no mandatory cloud service;
  - protocol-first;
  - evidence over heuristics: report what is known and from which source;
  - reuse proven engines;
  - don't inflate novelty, and don't dismiss useful ideas because prior art exists.

## Current findings (R0, details in docs/research/findings.md)

- The PTY + headless emulator + MCP/CLI + wait/snapshot pattern is a commodity (15+ tools). What's missing is shared sessions with control leases, revision-guarded input with delivery evidence, and a versioned protocol with a conformance suite.
- Engine: libghostty-vt led on every axis measured (75/75 real-app checkpoints, 18/18 spec fixtures, 75/75 VT round-trip, 178 MB/s, mode-aware encoders).
- Agents should get rendered text at a revision (12k tokens for 75 checkpoints, against 94k for raw bytes). Reconnect needs a state snapshot, because byte tails are wrong (E6).
- Kernel readiness heuristics reach 19/21 at best. Certainty needs OSC 133 or app cooperation. `TIOCINQ` shows whether the app read the input.

## R1 runtime (Rust workspace)

- `crates/atermon-protocol` (Apache-2.0): wire types plus a blocking Unix-socket client.
- `crates/atermon` (AGPL-3.0-only): host plus CLI.
  - `session.rs`: one actor thread per session owns the PTY, engine, revision, control and waits.
  - `server.rs`: daemon, registry, and the transport-independent `serve()`.
  - `web.rs`: WebSocket plus browser page.
  - `attach.rs`: terminal client.
  - `engine/{ghostty,alacritty}.rs`: behind the `Engine` trait.
  - `keys.rs`: named keys and legacy encoding.
  - `queries.rs`: strips terminal queries for renderers.
- `crates/atermon/web/`: browser client (`app.js`) plus vendored xterm.js 6.0.0 (MIT; hash in `vendor/README.txt`).
- `spec/protocol.md`: protocol `atermon/0`. Keep it in sync with `atermon-protocol/src/lib.rs`.
- `sdk/python/atermon.py`: stdlib-only SDK.
- `tests/integration.py`: protocol behaviour (multi-client, control, stale, reconnect, WS auth, slow consumer).
- `tests/compat.py`: real apps plus a reconnect-fidelity replay.
- `tests/flood.py`: throughput.
- `dev/Dockerfile`: image `atermon-dev:r1` (lab plus Rust 1.100.1, coding-agent CLIs, more apps).

Build and test on the lab host, from `~/atermon-lab/r1` (sync with `tar cf - Cargo.toml crates sdk tests | ssh LAB 'tar xf - -C ~/atermon-lab/r1'`):
- `./b.sh cargo test --workspace --features atermon/alacritty`
- `./b.sh sh -c 'ATERMON_BIN=target/debug/atermon python3 tests/integration.py'`
- `./b.sh sh -c 'ATERMON_BIN=target/release/atermon python3 tests/compat.py out.json'`

`b.sh` runs the given command in `atermon-dev:r1` with:
- `GHOSTTY_SOURCE_DIR`, the vt-1.0.2 checkout, for offline builds;
- `zig` pointing to 0.17;
- `CARGO_HOME` and the target directory inside `r1/`.

## Layout

- `docs/R0_REPORT.md`: answers, roadmap, GO/NO-GO decisions. Start here.
- `docs/research/*.md`: evidence (competitors, fundamentals, engines, taxonomy, protocol, security, licensing, findings).
- `docs/decisions/NNNN-*.md`: ADRs. 0001–0006 are accepted from R0; 0007 records the R1 implementation decisions.
- `benchmarks/corpus/apps.json`: 77-app compatibility corpus. `benchmarks/methodology.md`: how to measure.
- `research/experiments/eN-*`: reproducible experiments. `research/results/`: their outputs. `research/revisions.md`: every external commit examined.
- `assets/brand/`: branding. Do not modify.

## Rules

- Never commit to `main`. Research goes on `research/*` branches and implementation on feature branches (`r1/runtime`).
- Protocol changes go in `spec/protocol.md`, `atermon-protocol` and the Python SDK together. Within `atermon/0` only add things; never change meaning.
- Keep cloned external repos and large artifacts **outside** the repo. Record their revisions in `research/revisions.md`. `.gitignore` covers build outputs and the 65 MB `e2-bin` traces.
- Experiments run in Docker (`research/experiments/lab/Dockerfile`, image `atermon-lab:r0`) as the host uid with `HOME=/tmp/h`. Use disposable work dirs only (`/tmp/w`). No sudo, no destructive host changes, no paid APIs.
- Never expose an unauthenticated remote terminal, even for a test. Bind to loopback.
- A PTY is not a sandbox. Do not describe it as one.
- No LLM dependency in the core runtime. No promises of universal semantic understanding.
- Don't write a custom terminal emulator. The engine is libghostty-vt (ADR 0002).
- Do not copy code from repos without a licence (compoundingtech/pty, hty) or with an unclear licence (provide-uterm, agent-tui). Read them only. See `docs/research/licensing.md`.
- When reporting results, separate **advertised / verified in source / tested**. Fix test expectations only with a cited spec reason.

## Gotchas learned in R0

- libghostty-vt `vt-1.0.2` (commit 573c4a2) needs Zig **0.17**. The Rust crate `libghostty-vt` 0.2.1 pins Zig 0.15.2. Link the static lib (`ghostty-vt-static`) and pass `target`/`optimize` to `lazyDependency`, or you get a 35 MB debug build.
- xterm.js headless drops data without flow control: await each `write`.
- `vim` on Ubuntu resolves to nvim; use `vim.basic`. nethack needs root in the container (setgid score file).
- PTY writes reach the line discipline asynchronously, and in canonical mode `TIOCINQ` counts only complete lines.
- Git Bash on Windows mangles backslashes and `$vars` in heredocs passed through ssh. Put scripts in files and `scp` them.

## Gotchas learned in R1

- libghostty-vt-sys builds Zig in **Debug** mode whenever cargo's `DEBUG` is set, which is about 3000x slower (`seq 20000` took 31 s). The root `Cargo.toml` overrides that package's profile; don't remove the override.
- `for x in lock.read().unwrap().clone()` keeps the guard alive for the whole loop. That deadlocked shutdown. Bind the clone to a variable first.
- An async recursion cycle (`web.start` is callable over WebSocket, and the WebSocket handler calls `serve`) needs a boxed future (`web::start`).
- `cargo test --features X` does not rebuild `target/debug/atermon` with X. Run `cargo build --features X` before running the Python tests against the alacritty engine.
- Screen regexes run on rows joined by `\n`, with trailing empty rows, so use `(?m)` for `^`/`$`. The wait reply can overtake `output` events still in flight, so give a renderer a moment before asserting on the stream.
- Python's `socket.makefile` reader is unusable after a timeout, which is why the SDK keeps its own buffer.
