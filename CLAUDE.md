# Atermon: notes for agents working in this repo

Atermon is an open runtime and protocol that makes existing CLI/TUI apps accessible to humans, agents and software (`atermon expose -- nvim`). Licences: runtime **AGPL-3.0-only**; protocol spec, `atermon-protocol` crate and SDKs **Apache-2.0**.

**Status:** R0 (research) and R1 (minimal runtime, PR #1) approved. R2 (installable, shareable, tested in real browsers) is on `r2/product`; R3 (agent interface) on `r3/agent`; R4 (agent evaluation, approved) on `r4/eval`; R5 (public alpha, release candidate `0.1.0-rc.1`) on `r5/alpha`; R6 (operations and profiles) on `r6/interfaces`. Decisions: ADR 0007 (R1), 0008 (R2), 0009 (R3), 0010 (R4), 0011 (R5), 0012 (R6). R6 report: `research/reports/R6_REPORT.md`.

## Story and principles

- **Origin:** agents and programs struggle with interactive terminal apps, even though mature emulation, remote-access and real-time technology exists. The aim is for apps to become persistent, addressable, observable, interactable resources without the apps being rewritten. AI agents are one client type among humans, browsers and programs.
- **Goal:** infrastructure others build on (a protocol plus a runtime), not another isolated terminal utility.
- **Principles:**
  - local-first; no mandatory cloud service;
  - protocol-first;
  - evidence over heuristics: report what is known and from which source;
  - reuse proven engines;
  - don't inflate novelty, and don't dismiss useful ideas because prior art exists.

## Current findings (R0, details in research/notes/findings.md)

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
- Docs for users: `docs/README.md` (index; task-oriented pages). Platform status: `docs/platforms.md`. Links: `python3 dev/check-links.py`.
- `dev/Dockerfile.r2` → image `atermon-dev:r2` (Playwright 1.57.0 Chromium, musl targets, screen/w3m/ncdu). `dev/b.sh` is the lab wrapper (copy it to `~/atermon-lab/r1/b.sh`).
- Actions minutes come from the owner's quota (repo is private; macOS = 10x). CI is Linux-only; only a `v*` tag runs macOS. Don't push tags without asking.

## R3 additions (agent interface; ADR 0009)

- `crates/atermon/src/view.rs`: the observation model (grid → elements, refs' cell checks, rendered view). The only place screen structure is computed; adapters stay thin.
- Protocol: `observe`, `find`, `input`/`mouse` `target` (ref, span, `{find, nth}`), `mouse` `click`, error `ambiguous`. Refs live in `Conn.refs` (per connection and session).
- `Engine::grid()/history()/wrapped()` on both engines; differences are absent fields, not equalised (`research/notes/terminal-semantics.md`).
- Evidence levels on every element: `physical`, `derived`, `heuristic`, `app`. Never report an inference at a higher level.
- SDK `act()` and MCP `terminal_act`: steps, stop at first failure, not atomic. `sdk/python/atermon_mcp.py`: stdio, stdlib, Apache-2.0.
- `tests/agent.py` (with `tests/menu_app.py`, a deterministic TUI): observe, refs, targets, redraw guard, act, MCP. In CI and full-suite.
- E8 (`research/experiments/e8-agent-observation`): representation sizes with tiktoken (installed at `~/atermon-lab/r1/.pylib`; `PYTHONPATH=/work/r1/.pylib TIKTOKEN_CACHE_DIR=/work/r1/.tiktoken`). Measures data, not agents: don't claim agent success from it.

## R4 additions (agent evaluation; ADR 0010, research/notes/agent-evaluation.md)

- E9 (`research/experiments/e9-agent-eval/`): `harness.py` runs tasks × conditions (text, rich, full) × reps against an OpenAI-compatible **local** endpoint (it refuses others). `lab.sh NAME args` runs it on the host network. `summarize.py`, `analyze.py` (dev vs held-out, paired, bootstrap, failure causes) and `affected.py` (runs hit by frozen-code defects) process the results.
- Local models only, by decision. Models on the lab: our `atermon-vllm` (Qwen3-Coder, GPU 0, port 8015), the lab's shared Qwen4 server (port 8014, use only), and DeepSeek V4.1 Flash on GPU 0 via `research/experiments/e9-agent-eval/ds-server.sh` (a separately installed llama-server, port 8042; its config untouched). GPU 0 fits one of vLLM or DeepSeek at a time.
- Held-out tasks (`heldout=True`) are evaluation evidence: never change the adapter, prompts or hints because of them. Bugs they reveal get fixed, then measured in a labelled addendum.
- Round 2 ran on a frozen copy (`e9-frozen/`, run with `E9_ROOT`/`E9_BIN`); the fixed copy is `e9-fixed/`. Results are in `research/results/r4/`.
- `observe` `detail` (brief, normal, full) and `rows` (region), and `cursor_word`. The MCP adapter's `--allow-force` (off: an agent cannot take control from a human) and `--transcript FILE`.
- `act()`: one step may combine click, input and wait (in that order); unknown fields are refused; errors carry `sent` when part of the step went out. Clicks are spaced 200 ms apart.

## R5 additions (public alpha; ADR 0011)

- Windows host: loopback TCP plus a local token in `%LOCALAPPDATA%\atermon\endpoint` (`Trust::LocalToken`, `server::listen_local`); `kill_pid` and `signal_number` in `session.rs`; console raw mode in `attach.rs`. Windows builds use `--no-default-features --features alacritty`.
- `tests/windows.py`: run on Windows (`ATERMON_BIN=target\release\atermon.exe python tests\windows.py`). The local toolchain here is Rust 1.99 (`cargo +1.99`).
- CI: `.github/workflows/platforms.yml` (macOS and Windows) runs on `main` and on PRs labelled `platforms`. Adding the label costs Actions minutes: ask first.
- The MCP adapter lives in `sdk/python/atermon_mcp.py` (console script `atermon-mcp`); the old `integrations/mcp` shim is gone.
- Release: Windows zip, Python wheel and `install.ps1`; `-rc` tags become pre-release drafts. `examples/demo.py` holds the four demonstrations; `dev/screenshots.mjs` produces the README images (lab, Playwright).
- User-facing security model: `docs/security.md`. Changelog: `CHANGELOG.md`.

## R6 additions (operations and profiles; ADR 0012, docs/profiles.md)

- Product focus: make terminal apps programmable and keep reusable operations per app. Interface priority: CLI > SDKs > MCP > profiles > remote. The browser client, web server and shares are the optional `web` feature (off by default; release binaries have none).
- `crates/atermon/src/apps.rs`: profile format, validation, templates, the demonstration compiler. `ops.rs` (a child module of `server.rs`, so it reaches `Conn`): `app.run`, `select`, `record.*`. `cli_apps.rs`: `atermon profile ...`, `atermon learn`, `atermon APP OP ...`.
- Profiles: `$ATERMON_APPS` or `~/.config/atermon/apps`; `candidates/` (agent-taught, compiled, installed files) run only with `--candidate` until `atermon profile trust`. Terminal output never becomes a profile.
- Steps run through `Conn::handle` (same scope and lease). Effects ordered read < ... < authorize; destructive/authorize need `confirm` every call. Nothing is retried; failures report `delivered`. Only `check` polls.
- `select`: feedback-driven navigation (learned focus style in `Session.focus_bg`, marker rows, `within` = box title). Never presses Enter.
- Example profiles in `profiles/` (claude, lazygit, vim; Apache-2.0); fixture `tests/profiles/menu.toml`; `tests/apps.py` (in CI and full-suite).
- E10 (`research/experiments/e10-operations/`): `agent.py` (local models; teach/reuse/lowlevel), `select_bench.py` (C), `demo_bench.py` (D), `reuse.sh` (E), `dev/footprint.sh` (F), `unseen.py` (G, frozen before running), `profiles_check.py`. Results in `research/results/r6/`; spend in `research/results/r6/resources.md`.
- Claude Code lab setup: `vllm-internal.sh` (Qwen3-Coder on internal network `atermon-r6-net`, API key file 0600) and `claude-box.sh` (`atermon-r6-claude`, no internet route; binary installed with `docker cp`). Reach it with `docker exec -i atermon-r6-claude atermon bridge` (MCP `--command`).

Build and test on the lab host (LAB: its name is in the maintainer's local notes, not in the repo), from `~/atermon-lab/r1` (sync with `tar cf - Cargo.toml crates sdk tests | ssh LAB 'tar xf - -C ~/atermon-lab/r1'`):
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

- `research/reports/R0_REPORT.md`: answers, roadmap, GO/NO-GO decisions. Start here.
- `research/notes/*.md`: evidence (competitors, fundamentals, engines, taxonomy, protocol, security, licensing, findings).
- `docs/design/decisions/NNNN-*.md`: ADRs. 0001–0006 are accepted from R0; 0007 records the R1 implementation decisions.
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
- Do not copy code from repos without a licence (compoundingtech/pty, hty) or with an unclear licence (provide-uterm, agent-tui). Read them only. See `research/notes/licensing.md`.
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

## Gotchas learned in R5

- Windows children inherit every inheritable handle. An autostarted daemon held the caller's stdout pipe open, so `capture_output=True` hung. Clear `HANDLE_FLAG_INHERIT` on the standard handles before spawning.
- Synchronous Windows named-pipe handles serialise reads and writes: a client reading on one thread blocks its writer. That is why the Windows host uses loopback TCP.
- `const term` in a classic browser script is not `window.term`, but page code can still reach it by its bare name.
- Code under `#[cfg(unix)]` can't be checked on Windows, and the reverse: run clippy on both (lab, plus `cargo +1.99 clippy` here) before pushing.
- GitHub's `releases/latest` skips pre-releases: installers need `ATERMON_VERSION` for an RC.
- Git Bash heredocs turned `\\a` into a BEL character in a Rust doc comment. Write edit scripts with the Write tool.

## Gotchas learned in R6

- A static highlight (F-key bar, diff colours) is not the focus: `select` learns the focus style from what moves and probes when unsure. A first-run popup can absorb the keys: `no_progress` is the right answer there.
- Apps repeat the focused item's name elsewhere (lazygit's diff panel, yazi's panes): use `within` (box title) or `nth`; yazi still fails `ambiguous`.
- Pressing a panel's number key in lazygit when it already has focus switches its tab. Don't send it blindly.
- After input, `select` and recording must wait for a new revision before reading the screen (R4's quiet lesson again). Recording missed this at first: with back-to-back input the focus was read before the app moved, and `learn` compiled no `select`. Each `DemoEvent` now keeps its `rev`; a change is attributed to an input only if a non-volatile row changed (rows that change with no input are learned at `record.start`), comparing whole frames only: apps that clear and redraw, and ConPTY, show every row changed mid-frame.
- `tests/menu_app.py` runs on Windows (console VT input via ctypes). The console input handle is also signalled by focus and key-up records, which `ReadConsoleW` skips while blocking: peek for a key-down first. `--delay MS` simulates a slow app.
- `dev/full-suite.sh` printed failures but exited 0 until R6; it now ends with `ALL PASSED`/`SOME FAILED` and a matching exit status. Read the last line.
- Background work lands later (lazygit runs `git add` asynchronously): external checks poll.
- Claude Code: a burst of text then Enter is not submitted (paste detection): wait for the box to redraw first. `ctrl+u` clears one line of a multi-line input; require an empty box instead. Answers taller than the screen cannot be read (alternate screen, no scrollback): use `claude -p` (`ask`).
- A demonstration in which the item was already selected has no navigation: the compiled op ignored its argument (false successes). Profiles whose ops declare unused parameters are now refused.
- Local models in teaching loops repeat themselves (31 identical saves): tools must say "nothing changed". Agents skip `read` after `prompt` and invent answers: offer ops that return the result.
- Profile `regex` inside TOML single quotes needs no escaping; via a Git Bash heredoc it does (again). Write edit scripts with the Write tool.
- `cargo fmt` reflows code between edits: patch scripts that match exact text fail afterwards. Re-read before patching.
- `atermon` treats unknown subcommands as app names (`atermon text claude` looks for an app called `text`).

## Gotchas learned in R4

- ncurses fuses clicks less than 166 ms apart into a double click: three checkbox clicks in one write toggled one. `act` spaces clicks by 200 ms.
- A `quiet_ms` wait right after input can pass before the app reacts, because the screen was already quiet. Wait for `revision_gt` first.
- `act` once took `{"keys": [...], "wait": ...}` as a wait only: keys dropped, step "delivered". Every step shape now has a test. Never let a branch silently ignore part of a request.
- Models invent step fields (`count`, `observe`), put `timeout` inside `wait`, and call tools without required arguments. Refuse with a tool error the model can read; a JSON-RPC internal error ends the run.
- Models read row numbers as file line numbers (vim `:3s`). Say "screen rows, not the app's line numbers" in the tool description.
- Models claim success the screen contradicts, especially once a dialog has exited and its result is invisible. Checks must read real state.
- When a tool offers `force`, agents use it against a human. Don't offer it by default.
- A text condition hides focus shown only by colour. Most text-condition failures are this, not reasoning.
- SSH sessions to the lab drop (exit 255) on long runs; `docker run` containers keep going. Check `docker ps` before re-running anything.
- `integration.py` puts the repo's `sdk/python` first on `sys.path`; to test another SDK copy, run from a copied tree.

## Layout since the restructure (product/restructure)

- User docs in `docs/` by task (index `docs/README.md`); decisions in `docs/design/` (`README.md` table + `decisions/`); results by question in `docs/evaluation/README.md`.
- Research archive: `research/reports/` (R0, R6 reports), `research/notes/` (former `docs/research/`), `research/experiments/`, `research/results/`.
- Public surfaces (code comments, SDK, profiles, spec, user docs) carry no phase or experiment codes; cite the experiment directory or the evaluation instead.
- `atermon profile check FILE`; `atermon actions APP`; `observe --detail outline`.
- The browser screenshots moved to `research/reports/img/`; `dev/screenshots.mjs` still produces them.
