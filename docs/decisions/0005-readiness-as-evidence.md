# ADR 0005: Readiness is reported as evidence; certainty only from cooperative signals

**Status:** accepted (R0 approved by the owner; R1 deviations in ADR 0007).

## Context

E3 tested 21 scenarios with ground truth:

| heuristic | correct |
|---|---|
| output quiet | 13 |
| foreground is the shell (npcterm, terminal-use) | 10 |
| all threads idle and blocked in read/poll | 19 |
| H3 restricted to tty fds | 18 |

No kernel heuristic handles periodic redraws (htop), nested multiplexers, or a worker thread computing while the main thread polls the tty.

## Decision

- `inspect` returns an evidence record:
  - `fg_pgrp`
  - `fg_is_session_leader`
  - `threads_blocked_on_tty`
  - `cpu_idle_ms`
  - `quiet_ms`
  - `canonical`
  - `echo`
  - `prompt_mark` (OSC 133 state from the engine)
  - `pending_input_bytes`
- `wait` takes composable conditions (`all`/`any`) over evidence and screen predicates, and returns which condition fired, plus the evidence at that moment.
- A convenience `wait ready` uses this order: prompt mark, then app semantic signal, then H3 (resolving the fd to the session's PTY, which fixes the fzf `/dev/tty` miss), then quiet. It **always reports which source decided**.
- Shell integration scripts (OSC 133 A/B/C/D plus OSC 7) ship for bash, zsh, fish and pwsh. tui-test already has the same scripts for seven shells, under MIT, so they can be adapted with attribution.
- No LLM or screen-understanding model in the runtime.
