# Atermon: notes for agents working in this repo

Atermon is an open runtime and protocol that makes existing CLI/TUI apps accessible to humans, agents and software (`atermon expose -- nvim`). Licence: **AGPL-3.0-only**.

**Status:** R0 (research) is complete on branch `research/r0`. **No production implementation exists, and none should be started until the owner approves the R0 findings** (`docs/R0_REPORT.md`).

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

## Layout

- `docs/R0_REPORT.md`: answers, roadmap, GO/NO-GO decisions. Start here.
- `docs/research/*.md`: evidence (competitors, fundamentals, engines, taxonomy, protocol, security, licensing, findings).
- `docs/decisions/NNNN-*.md`: ADRs (status *proposed* until approved).
- `benchmarks/corpus/apps.json`: 77-app compatibility corpus. `benchmarks/methodology.md`: how to measure.
- `research/experiments/eN-*`: reproducible experiments. `research/results/`: their outputs. `research/revisions.md`: every external commit examined.
- `assets/brand/`: branding. Do not modify.

## Rules

- Never commit to `main`. Research goes on `research/*` branches; implementation on feature branches after approval.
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
