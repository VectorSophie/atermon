# Development

## Build

```sh
cargo build --release                                   # libghostty-vt engine: needs Zig 0.17
cargo build --release --no-default-features --features alacritty   # no Zig; the Windows build
cargo build --release --features web                    # with the optional browser client and shares
```

Rust 1.96+. The root `Cargo.toml` builds libghostty-vt-sys optimised even in debug builds (a debug build of it
is about 3000× slower): keep that override.

## Test

| what | command |
|---|---|
| unit | `cargo test --workspace` |
| protocol | `ATERMON_BIN=target/debug/atermon python3 tests/integration.py` |
| agent interface | `ATERMON_BIN=... python3 tests/agent.py` |
| operations, profiles, learning, verification | `ATERMON_BIN=... python3 tests/apps.py [name-filter]` |
| real apps, reconnect fidelity | `ATERMON_BIN=target/release/atermon python3 tests/compat.py out.json` |
| browsers (web build) | `node tests/browser.mjs OUTDIR` (Playwright) |
| Windows host | `ATERMON_BIN=target\release\atermon.exe python tests\windows.py` |
| tasks in apps outside the corpus (debuggers, wizards, Git, Windows tools, multilingual text), each completed, refused or a defect; skips apps not installed | `ATERMON_BIN=... python3 tests/app_tasks.py [name-filter] [--json OUT]` |
| everything, both engines | `sh dev/full-suite.sh OUT` (ends with `ALL PASSED` or `SOME FAILED`, and a matching exit status) |
| markdown links | `python3 dev/check-links.py` |

`cargo test --features X` does not rebuild `target/debug/atermon` with X: build first, then run the Python
tests. Run clippy on Linux and Windows before pushing: `#[cfg(unix)]` code is not checked on Windows.

The full suite needs real applications (vim, htop, mc, lazygit, fzf, dialog, …): `dev/Dockerfile` builds an
image with all of them, and `dev/b.sh CMD` runs a command in it as your user.

## CI

`ci.yml`: Linux, both engines, every push and PR. `platforms.yml`: macOS and Windows, on `main` and on PRs
labelled `platforms`. `release.yml`: on a `v*` tag, builds draft releases (never published automatically).

## Rules

- The protocol changes in `spec/protocol.md`, `crates/atermon-protocol` and the Python SDK together. Within
  `atermon/0`, only add; never change meaning.
- No LLM dependency in the runtime. No custom terminal emulator.
- Report evidence at its real level; fix a test's expectation only with a cited reason.
- Bind to loopback; never expose an unauthenticated terminal, even in a test.
- Do not copy code from repositories without a licence; see `research/notes/licensing.md`.

## Research

Experiments are reproducible from `research/experiments/` (each has its script and a README or docstring);
their raw results are in `research/results/`; external revisions examined are in `research/revisions.md`.
