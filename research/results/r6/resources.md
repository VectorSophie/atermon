# R6 resource and spending log

Budget given: up to USD 50 of metered external API, up to 48 GPU-hours. Used: **USD 0** and **0.8 GPU-hours**.

## Money

| item | cost |
|---|---|
| hosted model APIs | none called (local models only, by the user's standing preference) |
| subscriptions, rented GPUs, paid services | none |
| **total** | **USD 0.00** |

No hosted model received any prompt, repository content or terminal transcript. Claude Code itself ran against
the lab's own vLLM on an internal Docker network with no route to the internet (checked before the first run).

## GPU (lab host, Docker only)

| container | GPU | from (UTC) | to (UTC) | GPU-hours | what |
|---|---|---|---|---|---|
| `atermon-vllm-r6` (ours) | 0 | 2026-12-06 15:58:18 | 2026-12-06 16:46:08 | 0.80 | Qwen3-Coder-30B-A3B FP8: Claude Code's backend, and Agent B in E10 E |
| shared Qwen4 server (the lab's, use-only) | (theirs) | shared | shared | not ours | Qwen4-35B-A3B: Agent A (teaching) |

GPU 1 was in use by other work throughout and was never touched. GPU 0 was free before `atermon-vllm-r6` started
(the stopped `atermon-vllm` from R4 was kept, not removed) and is free again (`gpu-log.txt` on the lab).

## Model tokens (local, so no cost; for the break-even analysis)

| model | runs | prompt tokens | completion tokens |
|---|---|---|---|
| Qwen4-35B-A3B (teaching runs 2 and 3; run 1 hung and has no total) | 2 | 1,982,055 | 25,391 |
| Qwen3-Coder-30B-A3B (Agent B: 6 runs, 3 addendum runs) | 9 | 93,523 | 3,270 |

Claude Code's own requests to its backend are not counted (they are the application's work, not ours).

## Containers created (all `atermon-*`, stopped at the end, kept for reproduction)

`atermon-vllm-r6` (research/experiments/e10-operations/vllm-internal.sh), `atermon-r6-claude`
(claude-box.sh), network `atermon-r6-net` (internal). Not touched: `atermon-demo`, the shared Qwen4 server, `atermon-vllm`,
the host's other workloads and their configuration.
