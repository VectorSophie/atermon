# ADR 0001: Standalone PTY runtime with an embedded emulator, protocol first

**Status:** accepted (R0 approved by the owner; R1 deviations in ADR 0007).

## Context

The brief asks for a comparison of four architectures. The evidence comes from competitor source (`research/notes/competitor-analysis.md`), prior art, and experiments E2–E6.

| | A. Standalone runtime + embedded emulator | B. Built on a multiplexer (tmux) | C. Extend an existing automation tool | D. Protocol layer over multiple backends |
|---|---|---|---|---|
| state fidelity | best engine available (ghostty 75/75 on real apps, 18/18 on spec fixtures) | tmux's emulator; it re-encodes output, so the app's own bytes are lost | inherits the tool's engine (pyte, xterm-headless, alacritty) | lowest common denominator across backends |
| input correctness | mode-aware encoders from the same state (ghostty) | `send-keys` uses tmux's key tables; good, but tmux-specific | varies | varies |
| readiness evidence | full: PTY master, slave fd (TIOCINQ), /proc, OSC 133 | **opaque**: the kernel sees the tmux client (E3: tmux-nested is wrong for H3 and H4) | varies | varies |
| delivery states | yes: the host owns the PTY | no: tmux owns the PTY | only if the tool owns the PTY | only on backends that own the PTY |
| multi-client, control | must be built | tmux has multi-client, but every client is equal, with no leases | none of the competitors has it | must be built per backend |
| dependency risk | engine library (Zig toolchain) | tmux version drift; control-mode parsing | a fork of someone else's product; terminal-control is MIT, agent-tty Apache-2.0 | N× backend maintenance |
| Windows path | ConPTY via portable-pty (R1) | no tmux on native Windows | tui-test has ConPTY | per backend |
| novelty / defensibility | protocol + semantics are the product | thin wrapper | a fork competes with its upstream | — |

## Decision

**A, designed so that D is possible later.** Atermon is a standalone runtime that:
- owns the PTY;
- embeds one emulator (ADR 0002) on a single actor thread;
- exposes a **versioned protocol** (ADR 0004/0006).

Backends beyond "local PTY" are adapters behind the same protocol. Examples: an existing tmux session through control mode, or a remote Atermon over SSH. They are not alternatives to the core. Atermon *can attach to* tmux; it does not *build on* tmux.

**Rejected:**
- **B:** it loses readiness and delivery evidence, the two properties competitors don't have. tmux becomes an optional backend for existing sessions (R2+).
- **C:** forking terminal-control (the closest fit, MIT) would save weeks on the PTY and engine plumbing. But its process and daemon model is single-controller, its sessions are Unix-only, and the protocol would be theirs. We reuse its *ideas* (capability negotiation, mouse encoder, semantic socket) and licence-compatible snippets with attribution.
- **D as the starting point:** it would generalise before one backend works well.

## Consequences

- We own the hard parts (PTY lifecycle, query answering, backpressure). compoundingtech/pty's design (actor thread, per-client caps, close-path contract) is the reference. Its code has no licence and must not be copied.
- An `Engine` boundary is needed for the alacritty fallback; an `Backend` boundary is needed later for tmux and remote.
