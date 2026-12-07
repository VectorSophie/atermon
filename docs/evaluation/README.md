# Evaluation

What has been measured, organised by question. Every number links to its raw results and the script that
produced them (under [`research/`](../../research/)). Local models only; no hosted API received any prompt.
Small samples: read the linked report before quoting a number.

## Does the terminal model hold up on real applications?

- Engine choice: libghostty-vt 75/75 real-app checkpoints, 18/18 spec fixtures, 75/75 VT round trips,
  178 MB/s ([engines](../../research/results/e2-summary.md), [experiment](../../research/experiments/e2-engines/)).
- Reconnect: a snapshot at a revision is exact; replaying a byte tail was wrong in 15 of 18 cases at 1 KiB
  ([results](../../research/results/e4-e6/)).
- Compatibility run, every release: 44 real-app interactions, 40/40 exact reconnects and identical VT including
  colours, on both engines (`tests/compat.py`, run by `dev/full-suite.sh`).

## Can a program tell when an app is ready?

Not with certainty from the kernel: the best heuristic was right in 19 of 21 cases; OSC 133 or the app itself
is needed ([experiment](../../research/experiments/e3-input-wait/)). Atermon waits on observable conditions.

## Which screen representation helps a reader find the focus?

After `select`, on 12 real apps: the outline identified the focus in 7 of 10, rows plus elements 4, plain
rows 0. None named a wrong item. Tokens over all 12: outline 2,966, elements 7,590, rows 5,500. Views only,
no agent ([results](../../research/results/outline-representation/README.md),
[script](../../research/experiments/outline-representation/compare.py)). Earlier, representation sizes for
75 checkpoints: 12k tokens as rendered text against 94k as raw bytes
([experiment](../../research/experiments/e8-agent-observation/)).

## Do agents do better with Atermon's tools?

Two local models (Qwen4-35B-A3B, DeepSeek V4.1 Flash), 13 real TUI tasks, 5 held out: on successful runs,
the full toolset needed 0.59× and 0.63× the turns of plain text and keys (held out: 0.52×, 0.58×). Higher
success rates were not established; tokens and time were not consistently lower
([report](../../research/notes/agent-evaluation.md), [results](../../research/results/r4/)).

## Can an operation be learned once and reused?

- One demonstration compiled into an operation: 16/16 correct when the item, order or list length changed;
  the recorded macro 4/16. Re-run after the recording changes: unchanged, no false successes
  ([results](../../research/results/r6/e10d-demonstration-recheck.json),
  [script](../../research/experiments/e10-operations/demo_bench.py)).
- `select` with no app knowledge: 10 of 12 real-app cases; the other 2 stopped instead of guessing
  ([results](../../research/results/r6/e10c-select.json)).
- An agent taught Claude Code 3 states and 5 operations; a different model and a plain program reused them.
  Review found three defects first. Reuse took 2–3 turns and ~4.5–7.5k tokens per task, against 4–9 turns
  and 10–25k with generic tools; success was too small a sample to compare
  ([report](../../research/reports/R6_REPORT.md), [teach](../../research/results/r6/teach/),
  [reuse](../../research/results/r6/reuse/)).
- A second, small cross-agent run (nano; another model pair, other files and values, a changed starting
  screen): a plain program reused the taught operation with `external` verification. From the changed
  screen, the op without states ran and damaged the file; its check reported the failure. With one state
  added in review it refused before sending anything. A check that only looked for the text passed an op that
  wrote to the wrong line ([results](../../research/results/cross-agent/)).
- Unseen apps: tig 3/3; yazi failed safely 3/3; ncdu produced false successes, which led to a fix
  ([results](../../research/results/r6/e10g-unseen.json)).

## Are results honest when the app misleads?

An editor that shows Vim's "written" message without writing: `save` reports `observed`, `add_line` fails its
file check with input delivered, and `require external` fails as `unverified` (`tests/fake_vim.py`, in
`tests/apps.py`). Real Vim 9.1 on Windows: `add_line` verified on disk.

## What does it cost to run?

Daemon footprint and latency over time: `dev/footprint.sh`, `tests/soak.py`
([footprint](../../research/results/r6/footprint.jsonl)). Spending per phase: [resources](../../research/results/r6/resources.md).
