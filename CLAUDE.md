# Atermon: notes for agents working in this repo

Atermon is an open runtime and protocol that makes existing CLI/TUI apps accessible to humans, agents and software (`atermon expose -- nvim`). Licences: runtime **AGPL-3.0-only**; protocol spec, `atermon-protocol` crate and SDKs **Apache-2.0**.

**Status:** R0 (research) and R1 (minimal runtime, PR #1) approved. R2 (installable, shareable, tested in real browsers) is on `r2/product`; R3 (agent interface) on `r3/agent`. Decisions: ADR 0007 (R1), 0008 (R2), 0009 (R3).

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

## R2 additions

- Authorization: `hello` returns `scope {session, write, admin}`; `Conn::session`/`Conn::admin` in `server.rs` are the only checks. Share tokens (`share.*`) are one session, view/write, TTL, revocable. The full web token can still launch commands (by design: the browser's Run box).
- `atermon bridge` (stdio relay) + `--remote ssh://host` / SDK `connect(ssh=)`; limits via `ATERMON_MAX_*`.
- `tests/browser.mjs`: Playwright + Chromium, desktop and iPhone profiles; screenshots with an output dir argument.
- `tests/soak.py`: latency and daemon RSS over time. `dev/full-suite.sh OUT`: fmt, clippy, unit, integration, compat, browser, flood on both engines.
- Packaging: `.github/workflows/{ci,release}.yml` (release = draft, never auto-published), `install.sh` (SHA-256 checked), `about.toml` + `dev/licenses/` (THIRD_PARTY_LICENSES), `sdk/python/pyproject.toml`.
- Docs for users: `docs/guide.md`. Platform status: `docs/research/platforms.md`.
- `dev/Dockerfile.r2` → image `atermon-dev:r2` (Playwright 1.57.0 Chromium, musl targets, screen/w3m/ncdu). `dev/b.sh` is the lab wrapper (copy it to `~/atermon-lab/r1/b.sh`).
- Actions minutes come from the owner's quota (repo is private; macOS = 10x). CI is Linux-only; only a `v*` tag runs macOS. Don't push tags without asking.

## R3 additions (agent interface; ADR 0009)

- `crates/atermon/src/view.rs`: the observation model (grid → elements, refs' cell checks, rendered view). The only place screen structure is computed; adapters stay thin.
- Protocol: `observe`, `find`, `input`/`mouse` `target` (ref, span, `{find, nth}`), `mouse` `click`, error `ambiguous`. Refs live in `Conn.refs` (per connection and session).
- `Engine::grid()/history()/wrapped()` on both engines; differences are absent fields, not equalised (`docs/research/terminal-semantics.md`).
- Evidence levels on every element: `physical`, `derived`, `heuristic`, `app`. Never report an inference at a higher level.
- SDK `act()` and MCP `terminal_act`: steps, stop at first failure, not atomic. `integrations/mcp/atermon_mcp.py`: stdio, stdlib, Apache-2.0.
- `tests/agent.py` (with `tests/menu_app.py`, a deterministic TUI): observe, refs, targets, redraw guard, act, MCP. In CI and full-suite.
- E8 (`research/experiments/e8-agent-observation`): representation sizes with tiktoken (installed at `~/atermon-lab/r1/.pylib`; `PYTHONPATH=/work/r1/.pylib TIKTOKEN_CACHE_DIR=/work/r1/.tiktoken`). Measures data, not agents: don't claim agent success from it.

Build and test on the lab host, from `~/atermon-lab/r1` (sync with `tar cf - Cargo.toml crates sdk tests | ssh LAB 'tar xf - -C ~/atermon-lab/r1'`):
- `./b.sh cargo test --workspace --features atermon/alacritty`
- `./b.sh sh -c 'ATERMON_BIN=target/debug/atermon python3 tests/integration.py'`
- `./b.sh sh -c 'ATERMON_BIN=target/release/atermon python3 tests/compat.py out.json'`
- `./b.sh sh dev/full-suite.sh /work/r1/r2-results` (everything, both engines; about 10 min)

`b.sh` runs the given command in `atermon-dev:r1` with:
- `GHOSTTY_SOURCE_DIR`, the vt-1.0.2 checkout, for offline builds;
- `zig` pointing to 0.17;
- `CARGO_HOME` and the target directory inside `r1/`;
- a passwd entry for the host uid (screen and others call `getpwuid()`).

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

## Gotchas learned in R2

- `atermon bridge` hung with a Python peer when it used `std::io::copy` (which uses splice on Linux). A plain read/write loop with a flush fixed it; keep `pump()`.
- Node ES modules ignore `NODE_PATH`. `tests/browser.mjs` loads Playwright through `createRequire`.
- Playwright: `goto` to the same page with only a new `#fragment` doesn't reload. Open a new page.
- Headless Edge/Chrome `--virtual-time-budget` stalls WebSocket pages. Use `--timeout=5000` for screenshots.
- Snapshot VT must not pad rows with spaces: renderers keep them as real characters. Found only by comparing in a browser; the replay check can't see it.
- `rustup target add` has no `-q`. `cargo check --target` needs the target's std installed.
- Release builds: libghostty-vt-sys clones ghostty at its pinned commit and cross-compiles with `-Dtarget`/`-Dcpu=baseline`. aarch64 musl links with `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld`.

## Gotchas learned in R3

- ghostty stores the colour of erased blank cells (`ESC[44m ESC[K`) as cell *content* (`CellContentTag::BgColorPalette/Rgb`), not style. Read it, or dialog panels look uncoloured.
- A selection move is often style-only: text diffs report "no change". Diffs must include elements.
- No static rule finds "the selection" among several highlights (4/10 in E8); the one that moves after a key does (10/10).
- nvim leaves the cursor cell out of a visual selection; the cell is counted in and the highlight marked heuristic.
- Several ghostty Rust enums are non-exhaustive (`Underline`, `CursorStyle`): keep `_ =>` arms.
- E8 scenarios sharing one container share app state (lazygit's first-run popup): give apps fresh `XDG_*` dirs.
- Waits on `text` must handle soft wraps: rows are joined using `Engine::wrapped()`.
