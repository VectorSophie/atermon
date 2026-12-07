# Design

The decisions that shape Atermon, each with the evidence it rests on. The full records are in
[`decisions/`](decisions/); the research behind them is archived in [`research/`](../../research/)
(notes, reports, reproducible experiments and their raw results).

| decision | in short | record |
|---|---|---|
| A standalone runtime, protocol first | Apps run in PTYs owned by a daemon; every client (CLI, SDK, MCP, browser) speaks one versioned protocol. Not a plugin of a terminal or multiplexer. | [0001](decisions/0001-architecture.md) |
| libghostty-vt as the engine | It led every measurement: 75/75 real-app checkpoints, 18/18 spec fixtures, exact round trips, 178 MB/s. alacritty_terminal is the fallback (Windows, no Zig). No custom emulator. | [0002](decisions/0002-engine-libghostty-vt.md) |
| State by revision, not byte replay | Reconnect sends a snapshot at a revision, then the stream. Replaying a byte tail was wrong in 15 of 18 cases. | [0003](decisions/0003-state-sync-and-revisions.md) |
| Input leases, revision guards, delivery evidence | One client holds input at a time; input can require the screen it was decided on; results say what was delivered. | [0004](decisions/0004-input-control-and-delivery.md) |
| Readiness is evidence, not a guess | Kernel heuristics are right 19 of 21 times at best; only OSC 133 or the app itself gives certainty. Waits are on observable conditions. | [0005](decisions/0005-readiness-as-evidence.md) |
| Transports and language | JSON lines over a local socket (Unix socket, or loopback plus token on Windows), stdio for SSH; Rust host; stdlib Python SDK. | [0006](decisions/0006-transports-and-language.md) |
| Implementation choices of the first runtime | Actor per session, transport-independent `serve()`, query stripping for renderers. | [0007](decisions/0007-r1-runtime.md) |
| Authorization scopes and installation | `hello` returns a scope (session, write, admin); share tokens are one session, revocable; SSH bridge; checked installers. | [0008](decisions/0008-r2-product.md) |
| An observation model for agents | Elements with evidence levels, refs, targets, multi-step `act`; one place computes screen structure. | [0009](decisions/0009-r3-agent-interface.md) |
| Measure agents, don't assume | Two local models on 13 tasks, 5 held out: about 0.6× the turns with the full toolset; success not established. The refinements it forced (spacing clicks, refusing unknown fields). | [0010](decisions/0010-r4-agent-evaluation.md) |
| Windows host and the release candidate | Native ConPTY host, loopback TCP with a local token, `0.1.0-rc.1`. | [0011](decisions/0011-r5-public-alpha.md) |
| Operations and a local-only default | Reusable operations per app, kept in reviewed profiles; the browser and shares become an optional build. | [0012](decisions/0012-r6-operations.md) |
| Compatibility and verification levels | Operations run only on the programs and versions they were written for; results never claim more than their evidence; a minimum can be required. | this page, below |
| A compact outline beside the raw views | Panels, focus labelled by how it is known, available operations; the rows stay available. | this page, below |

## Compatibility and verification levels

Profiles identify the program by its executable name and, when declared, by its own `--version` output
matched against named variants; operations can be limited to variants. A mismatch refuses before anything is
sent. Levels (`none` < `delivered` < `observed` < `state` < `external`) are computed from what actually ran:
an operation reaches `external` only through a check of a file or a program's output. Why: an editor that
claims to save without saving passes every screen check (`tests/fake_vim.py`), and Vim and Neovim are
indistinguishable on screen. [verification](../verification.md).

## The outline

Agents were given rows, or rows plus elements, and spent most failures on focus shown only by colour. The
outline puts panels, lines and the focus in one compact view, labelled by evidence: on 12 real apps it found
the focus in 7 of 10 cases after navigation, against 4, without naming a wrong item, in 40% of the tokens.
The raw views remain, because the outline drops detail. [observation](../observation.md),
[evaluation](../evaluation/README.md).

## Open questions

Investigated in [research/notes/product-investigations.md](../../research/notes/product-investigations.md).

- A daemon-less path for short-lived scripts (an in-process session through the same `serve()`), without a
  second runtime.
- The browser client as a separate extension rather than a build feature.
- Passive learning of navigation (a state graph from observed transitions) without exploring live sessions.
