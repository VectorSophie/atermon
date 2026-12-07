# ADR 0010: R4: agent evaluation, and the refinements it forced

**Status:** accepted for R4 (evaluation and refinement; no new architecture).

## Context

R3 built the agent interface: observation, refs, targets and `act`, behind a small MCP adapter. Up to R3, success
was argued from representation measurements (E8). R4 asked the next question: what happens when a real agent uses
it?
- How does it fare against plain text and keys?
- Do the utilities help success, effort, or both?
- What breaks?

The evaluation is E9, in `research/notes/agent-evaluation.md`.

## Decisions

1. **Local models only.**
   - E9 ran on models on the lab GPU: Qwen4-35B-A3B, Qwen3-Coder-30B-A3B, and DeepSeek V4.1 Flash through a separately installed llama.cpp build.
   - The harness refuses non-local endpoints, and no hosted model was called.

2. **Three conditions, one harness.**
   - text: plain rows and `send_keys`;
   - rich: the R3 rendered observation and `send_keys`;
   - full: the MCP adapter's tools.
   - Every condition gets the same tasks, prompts, model settings and checks. Checks are made against the application's real state (files, git, the app's output), never against the agent's claim.

3. **Development and held-out tasks.**
   - 8 development tasks shaped the round-1 fixes.
   - 5 held-out tasks were added after round 1, before any of their results existed.
   - Round 2 ran on a frozen snapshot (checksums in `e9-frozen/FROZEN.sha256` on the lab host). Fixes found during round 2 are measured in a separate, labelled addendum on a second snapshot (`e9-fixed`), never mixed into round 2.
   - A guidance change suggested by a held-out failure (an "unsupported: use keys" hint) was withdrawn rather than shipped.

4. **Delivery is reported, success is not claimed.**
   - `terminal_act` says "delivered N/M steps … Whether the app did what you meant is only visible in the screen changes", then shows those changes.
   - A held target proves what the screen showed when the bytes were written, nothing more.
   - When a step's input went out and its wait then failed, the result says so ("WAS sent").

5. **No requested action is silently dropped.**
   - `act` refuses unknown step fields and wait fields.
   - It refuses target/expect_revision without input.
   - It runs click, input and wait in one step in that order.
   - Bad tool arguments come back as tool errors (MCP `isError`), not JSON-RPC internal errors.
   - Each step shape has a regression test (`tests/agent.py`, `t_act_step_combinations`).

6. **Timing belongs to `act`, not the agent.**
   - Clicks in one `act` are at least 200 ms apart: ncurses fuses clicks closer than its 166 ms interval into a double click.
   - A `quiet_ms` wait after input first waits up to 1 s for the app to react.
   - `act` already waited for the redraw before its final observation (R3 fix 1b8025b).

7. **Human control outranks the agent.**
   - The adapter does not offer `force` unless started with `--allow-force`.
   - The R4 demo showed an agent forcing control from a person when it was offered.

8. **Adaptive verbosity, not a new representation.**
   - `observe` gains `detail` (brief, normal, full) and `rows` (a region), affecting only the rendered view.
   - Plain shell sessions default to brief. Full adds styled runs, for inspecting part of a busy screen.
   - `cursor_word` names the word under the cursor (physical: cells only).
   - Element text that repeats row text costs 0–107 tokens per view, so it was kept.

## Consequences

- **Effort, but not tokens or time.** The full utilities cut turns by about 35–45% against plain text, and 25–35% against the rich observation, on successful runs of the same task, held-out tasks included. They do not reliably cut prompt tokens or wall time.
- **Success is not established.** Success gains are plausible but not established with 8 + 5 tasks. Agent results must be quoted per model, with intervals, split into development and held-out.
- **The evaluation found real bugs:**
  - dropped input reported as delivered;
  - fused clicks;
  - a wait that could pass before the app reacted;
  - adapter crashes on bad arguments.

  A runtime is not validated by unit tests and representation metrics alone.
- **Taken further, E9 needs:**
  - more tasks (the intervals are wide);
  - more models;
  - a fresh held-out set for anything tuned on this one.
