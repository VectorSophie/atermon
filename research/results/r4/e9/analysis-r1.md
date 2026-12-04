## Qwen3-Coder-30B-A3B

### Success (95% Wilson interval)

| tasks | text | rich | full |
|---|---|---|---|
| **development** (8 tasks) | 1/24 (1%–20%) | 4/24 (7%–36%) | 11/24 (28%–65%) |
| **held-out** (5 tasks) | 0/0 (0%–0%) | 0/0 (0%–0%) | 0/0 (0%–0%) |
| all | 1/24 (1%–20%) | 4/24 (7%–36%) | 11/24 (28%–65%) |

### Paired by task, development (8 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 2 / 0 / 6 | 0.50 | +12% (+0% to +29%) |
| full vs text | 5 / 0 / 3 | 0.06 | +42% (+17% to +71%) |
| full vs rich | 4 / 0 / 4 | 0.12 | +29% (+8% to +54%) |

### Effort per run: median [IQR] (p90)

| tasks | condition | runs | turns | tool calls | prompt tokens | completion tokens | wall s |
|---|---|---|---|---|---|---|---|
| development | text | 24 | 16 [10–27] (30) | 16 [10–27] (30) | 30782 [20514–43806] (84570) | 1598 [1046–1832] (2999) | 14 [10–17] (26) |
| development | rich | 24 | 15 [9–28] (30) | 15 [9–28] (30) | 48048 [23367–73996] (145290) | 1538 [882–2089] (2724) | 14 [10–19] (25) |
| development | full | 24 | 6 [5–15] (22) | 6 [5–15] (22) | 20617 [10877–72116] (88015) | 592 [452–1893] (3227) | 6 [5–16] (31) |

### Effort on successful runs of the same task

Per task: median over its successful runs in each condition; then the geometric mean of the per-task ratios (x / y). Below 1: x needed less. Only tasks with successes in both conditions.

| tasks | comparison | tasks | turns ratio (95% CI) | prompt-token ratio (95% CI) | wall-time ratio (95% CI) |
|---|---|---|---|---|---|
| development | rich vs text | 1 | 1.58 (1.58–1.58) | 2.57 (2.57–2.57) | 1.53 (1.53–1.53) |
| development | full vs text | 1 | 2.08 (2.08–2.08) | 6.41 (6.41–6.41) | 2.25 (2.25–2.25) |
| development | full vs rich | 2 | 1.06 (0.86–1.32) | 1.74 (1.21–2.49) | 1.11 (0.83–1.47) |
| all | rich vs text | 1 | 1.58 (1.58–1.58) | 2.57 (2.57–2.57) | 1.53 (1.53–1.53) |
| all | full vs text | 1 | 2.08 (2.08–2.08) | 6.41 (6.41–6.41) | 2.25 (2.25–2.25) |
| all | full vs rich | 2 | 1.06 (0.86–1.32) | 1.74 (1.21–2.49) | 1.11 (0.83–1.47) |

### Where the calls go (median per run; successful runs)

| condition | observation calls | action calls | keys or steps per action call |
|---|---|---|---|
| text | 3 | 2 | 3.0 |
| rich | 3.0 | 3.5 | 1.8 |
| full | 2 | 3 | 1.0 |

Utilities in the full condition: share of runs that used each, and median turns of successful runs with and without it (observational: tasks differ, so this is not a causal estimate).

| utility | runs using it | median turns, successful runs using it | not using it |
|---|---|---|---|
| multi-step acts | 10/24 | 8.5 | 6 |
| targets | 0/24 | - | 6 |
| refs | 7/24 | 8.5 | 6 |
| clicks | 11/24 | 6 | 6.0 |
| waits | 1/24 | - | 6 |
| find | 5/24 | 8.5 | 6 |
| detail=full | 5/24 | 12.5 | 6 |
| rows region | 6/24 | - | 6 |

### Failures by root cause

| root cause | text dev | rich dev | full dev | text held-out | rich held-out | full held-out | total |
|---|---|---|---|---|---|---|---|
| model reasoning | 12 | 20 | 12 | 0 | 0 | 0 | 44 |
| observation limitation (text: focus not visible) | 11 | 0 | 0 | 0 | 0 | 0 | 11 |
| runtime bug | 0 | 0 | 1 | 0 | 0 | 0 | 1 |

Model-reasoning failures by kind: claimed done, wrong: text 9, rich 15, full 10; out of turns: text 3, rich 5, full 2

Each failed run:

- dev dialog-checklist full rep0: model reasoning (claimed done, wrong)
- dev dialog-checklist full rep1: model reasoning (claimed done, wrong)
- dev dialog-checklist full rep2: model reasoning (claimed done, wrong)
- dev dialog-checklist rich rep0: model reasoning (out of turns)
- dev dialog-checklist rich rep1: model reasoning (claimed done, wrong)
- dev dialog-checklist rich rep2: model reasoning (claimed done, wrong)
- dev dialog-checklist text rep0: observation limitation (text: focus not visible)
- dev dialog-checklist text rep1: observation limitation (text: focus not visible)
- dev dialog-checklist text rep2: observation limitation (text: focus not visible)
- dev fzf-pick rich rep1: model reasoning (claimed done, wrong)
- dev fzf-pick text rep0: model reasoning (claimed done, wrong)
- dev fzf-pick text rep1: model reasoning (claimed done, wrong)
- dev fzf-pick text rep2: model reasoning (claimed done, wrong)
- dev htop-sort full rep1: model reasoning (claimed done, wrong)
- dev htop-sort full rep2: model reasoning (claimed done, wrong)
- dev htop-sort rich rep0: model reasoning (claimed done, wrong)
- dev htop-sort rich rep1: model reasoning (claimed done, wrong)
- dev htop-sort rich rep2: model reasoning (claimed done, wrong)
- dev htop-sort text rep0: observation limitation (text: focus not visible)
- dev htop-sort text rep1: observation limitation (text: focus not visible)
- dev htop-sort text rep2: observation limitation (text: focus not visible)
- dev lazygit-stage full rep2: model reasoning (claimed done, wrong)
- dev lazygit-stage rich rep0: model reasoning (claimed done, wrong)
- dev lazygit-stage rich rep1: model reasoning (out of turns)
- dev lazygit-stage rich rep2: model reasoning (claimed done, wrong)
- dev lazygit-stage text rep0: model reasoning (claimed done, wrong)
- dev lazygit-stage text rep1: model reasoning (claimed done, wrong)
- dev lazygit-stage text rep2: observation limitation (text: focus not visible)
- dev mc-copy full rep0: model reasoning (out of turns)
- dev mc-copy full rep1: model reasoning (out of turns)
- dev mc-copy full rep2: model reasoning (claimed done, wrong)
- dev mc-copy rich rep0: model reasoning (out of turns)
- dev mc-copy rich rep1: model reasoning (claimed done, wrong)
- dev mc-copy rich rep2: model reasoning (claimed done, wrong)
- dev mc-copy text rep0: observation limitation (text: focus not visible)
- dev mc-copy text rep1: observation limitation (text: focus not visible)
- dev mc-copy text rep2: observation limitation (text: focus not visible)
- dev shell-count rich rep0: model reasoning (claimed done, wrong)
- dev shell-count rich rep1: model reasoning (claimed done, wrong)
- dev shell-count rich rep2: model reasoning (claimed done, wrong)
- dev shell-count text rep0: model reasoning (claimed done, wrong)
- dev shell-count text rep1: model reasoning (claimed done, wrong)
- dev shell-count text rep2: model reasoning (claimed done, wrong)
- dev vim-edit full rep0: model reasoning (claimed done, wrong)
- dev vim-edit full rep1: model reasoning (claimed done, wrong)
- dev vim-edit full rep2: runtime bug; flags adapter_crash
- dev vim-edit rich rep0: model reasoning (out of turns)
- dev vim-edit rich rep1: model reasoning (out of turns)
- dev vim-edit rich rep2: model reasoning (claimed done, wrong)
- dev vim-edit text rep0: model reasoning (out of turns)
- dev vim-edit text rep1: model reasoning (out of turns)
- dev vim-edit text rep2: model reasoning (out of turns)
- dev w3m-link full rep1: model reasoning (claimed done, wrong)
- dev w3m-link rich rep1: model reasoning (claimed done, wrong)
- dev w3m-link text rep0: observation limitation (text: focus not visible)
- dev w3m-link text rep2: model reasoning (claimed done, wrong)

## Qwen4-35B-A3B

### Success (95% Wilson interval)

| tasks | text | rich | full |
|---|---|---|---|
| **development** (8 tasks) | 15/24 (43%–79%) | 18/24 (55%–88%) | 21/24 (69%–96%) |
| **held-out** (5 tasks) | 0/0 (0%–0%) | 0/0 (0%–0%) | 0/0 (0%–0%) |
| all | 15/24 (43%–79%) | 18/24 (55%–88%) | 21/24 (69%–96%) |

### Paired by task, development (8 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 3 / 1 / 4 | 0.62 | +12% (-4% to +33%) |
| full vs text | 4 / 0 / 4 | 0.12 | +25% (+4% to +50%) |
| full vs rich | 3 / 0 / 5 | 0.25 | +12% (+4% to +25%) |

### Effort per run: median [IQR] (p90)

| tasks | condition | runs | turns | tool calls | prompt tokens | completion tokens | wall s |
|---|---|---|---|---|---|---|---|
| development | text | 24 | 8 [8–14] (30) | 8 [8–14] (30) | 15691 [8305–33491] (49830) | 578 [487–1291] (1984) | 6 [5–9] (20) |
| development | rich | 24 | 12 [6–14] (30) | 12 [6–15] (30) | 24516 [11560–49887] (68172) | 850 [473–929] (2014) | 7 [5–9] (21) |
| development | full | 24 | 5 [4–8] (30) | 5 [4–8] (30) | 12554 [9454–21690] (120773) | 470 [352–772] (3059) | 5 [4–7] (24) |

### Effort on successful runs of the same task

Per task: median over its successful runs in each condition; then the geometric mean of the per-task ratios (x / y). Below 1: x needed less. Only tasks with successes in both conditions.

| tasks | comparison | tasks | turns ratio (95% CI) | prompt-token ratio (95% CI) | wall-time ratio (95% CI) |
|---|---|---|---|---|---|
| development | rich vs text | 6 | 0.99 (0.77–1.27) | 1.32 (0.93–1.99) | 1.11 (0.95–1.35) |
| development | full vs text | 6 | 0.64 (0.47–0.89) | 1.04 (0.63–1.85) | 0.93 (0.74–1.27) |
| development | full vs rich | 7 | 0.64 (0.43–1.02) | 0.80 (0.42–1.63) | 0.85 (0.65–1.12) |
| all | rich vs text | 6 | 0.99 (0.77–1.27) | 1.32 (0.93–1.99) | 1.11 (0.95–1.35) |
| all | full vs text | 6 | 0.64 (0.48–0.88) | 1.04 (0.63–1.80) | 0.93 (0.74–1.26) |
| all | full vs rich | 7 | 0.64 (0.43–1.02) | 0.80 (0.41–1.64) | 0.85 (0.66–1.12) |

### Where the calls go (median per run; successful runs)

| condition | observation calls | action calls | keys or steps per action call |
|---|---|---|---|
| text | 3 | 3 | 1.0 |
| rich | 4.0 | 4.0 | 1.0 |
| full | 2 | 2 | 1.5 |

Utilities in the full condition: share of runs that used each, and median turns of successful runs with and without it (observational: tasks differ, so this is not a causal estimate).

| utility | runs using it | median turns, successful runs using it | not using it |
|---|---|---|---|
| multi-step acts | 18/24 | 5 | 5.0 |
| targets | 2/24 | 3.5 | 5 |
| refs | 6/24 | 6.0 | 5 |
| clicks | 10/24 | 5 | 5.0 |
| waits | 5/24 | 5 | 4.5 |
| find | 2/24 | 17.5 | 5 |
| detail=full | 2/24 | - | 5 |
| rows region | 2/24 | 8 | 5.0 |

### Failures by root cause

| root cause | text dev | rich dev | full dev | text held-out | rich held-out | full held-out | total |
|---|---|---|---|---|---|---|---|
| model reasoning | 1 | 6 | 1 | 0 | 0 | 0 | 8 |
| observation limitation (text: focus not visible) | 8 | 0 | 0 | 0 | 0 | 0 | 8 |
| runtime bug (possible) | 0 | 0 | 2 | 0 | 0 | 0 | 2 |

Model-reasoning failures by kind: claimed done, wrong: text 0, rich 2, full 0; out of turns: text 1, rich 4, full 1

Each failed run:

- dev dialog-checklist rich rep2: model reasoning (claimed done, wrong)
- dev dialog-checklist text rep0: observation limitation (text: focus not visible)
- dev dialog-checklist text rep1: observation limitation (text: focus not visible)
- dev dialog-checklist text rep2: observation limitation (text: focus not visible)
- dev htop-sort text rep0: observation limitation (text: focus not visible)
- dev mc-copy text rep0: observation limitation (text: focus not visible)
- dev vim-edit full rep1: model reasoning (out of turns)
- dev vim-edit rich rep0: model reasoning (out of turns)
- dev vim-edit rich rep2: model reasoning (claimed done, wrong)
- dev vim-edit text rep1: model reasoning (out of turns)
- dev w3m-link full rep0: runtime bug (possible); flags quiet_race_possible
- dev w3m-link full rep1: runtime bug (possible); flags quiet_race_possible
- dev w3m-link rich rep0: model reasoning (out of turns)
- dev w3m-link rich rep1: model reasoning (out of turns)
- dev w3m-link rich rep2: model reasoning (out of turns)
- dev w3m-link text rep0: observation limitation (text: focus not visible)
- dev w3m-link text rep1: observation limitation (text: focus not visible)
- dev w3m-link text rep2: observation limitation (text: focus not visible)

