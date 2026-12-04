## Qwen4-35B-A3B

### Success (95% Wilson interval)

| tasks | text | rich | full |
|---|---|---|---|
| **development** (8 tasks) | 15/24 (43%–79%) | 17/24 (51%–85%) | 22/24 (74%–98%) |
| **held-out** (5 tasks) | 10/15 (42%–85%) | 11/15 (48%–89%) | 11/15 (48%–89%) |
| all | 25/39 (48%–77%) | 28/39 (56%–83%) | 33/39 (70%–93%) |

### Paired by task, development (8 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 3 / 1 / 4 | 0.62 | +8% (-17% to +33%) |
| full vs text | 4 / 1 / 3 | 0.38 | +29% (+0% to +58%) |
| full vs rich | 3 / 0 / 5 | 0.25 | +21% (+4% to +46%) |

### Paired by task, held-out (5 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 2 / 1 / 2 | 1.00 | +7% (-13% to +27%) |
| full vs text | 2 / 1 / 2 | 1.00 | +7% (-13% to +27%) |
| full vs rich | 1 / 1 / 3 | 1.00 | +0% (-40% to +40%) |

### Effort per run: median [IQR] (p90)

| tasks | condition | runs | turns | tool calls | prompt tokens | completion tokens | wall s |
|---|---|---|---|---|---|---|---|
| development | text | 24 | 10 [6–18] (30) | 10 [6–18] (30) | 21432 [8269–46703] (52645) | 748 [376–1152] (2038) | 7 [4–10] (22) |
| development | rich | 24 | 8 [6–20] (30) | 8 [6–20] (30) | 22084 [9463–49392] (71300) | 592 [445–1384] (2437) | 5 [5–13] (20) |
| development | full | 24 | 5 [4–9] (12) | 5 [4–9] (12) | 11876 [9608–19809] (31655) | 478 [372–759] (1184) | 5 [4–7] (10) |
| held-out | text | 15 | 17 [9–27] (30) | 18 [9–27] (30) | 23135 [10555–54464] (65534) | 1466 [504–1950] (2511) | 12 [5–14] (19) |
| held-out | rich | 15 | 9 [8–12] (15) | 9 [8–12] (15) | 13445 [11259–16055] (34843) | 669 [463–850] (1589) | 5 [5–7] (11) |
| held-out | full | 15 | 6 [5–8] (30) | 6 [5–8] (30) | 13612 [10286–22739] (141884) | 633 [450–1080] (2822) | 6 [4–9] (16) |

### Effort on successful runs of the same task

Per task: median over its successful runs in each condition; then the geometric mean of the per-task ratios (x / y). Below 1: x needed less. Only tasks with successes in both conditions.

| tasks | comparison | tasks | turns ratio (95% CI) | prompt-token ratio (95% CI) | wall-time ratio (95% CI) |
|---|---|---|---|---|---|
| development | rich vs text | 6 | 1.00 (0.73–1.39) | 1.16 (0.68–2.03) | 1.03 (0.85–1.25) |
| development | full vs text | 6 | 0.66 (0.42–1.03) | 1.02 (0.48–2.09) | 0.88 (0.64–1.19) |
| development | full vs rich | 7 | 0.65 (0.48–0.85) | 0.85 (0.58–1.21) | 0.85 (0.67–1.02) |
| held-out | rich vs text | 5 | 0.80 (0.53–1.21) | 0.99 (0.52–2.14) | 0.89 (0.65–1.24) |
| held-out | full vs text | 5 | 0.52 (0.43–0.63) | 0.92 (0.62–1.26) | 0.84 (0.65–1.13) |
| held-out | full vs rich | 5 | 0.65 (0.46–0.81) | 0.93 (0.54–1.36) | 0.95 (0.84–1.12) |
| all | rich vs text | 11 | 0.90 (0.69–1.17) | 1.08 (0.70–1.72) | 0.96 (0.79–1.17) |
| all | full vs text | 11 | 0.59 (0.45–0.78) | 0.97 (0.63–1.50) | 0.87 (0.70–1.07) |
| all | full vs rich | 12 | 0.65 (0.52–0.79) | 0.88 (0.65–1.18) | 0.89 (0.76–1.01) |

### Where the calls go (median per run; successful runs)

| condition | observation calls | action calls | keys or steps per action call |
|---|---|---|---|
| text | 4 | 4 | 1.0 |
| rich | 3.0 | 3.5 | 1.3 |
| full | 2 | 3 | 1.8 |

Utilities in the full condition: share of runs that used each, and median turns of successful runs with and without it (observational: tasks differ, so this is not a causal estimate).

| utility | runs using it | median turns, successful runs using it | not using it |
|---|---|---|---|
| multi-step acts | 32/39 | 6.5 | 5 |
| targets | 8/39 | 7 | 5.0 |
| refs | 12/39 | 7 | 5.0 |
| clicks | 10/39 | 4.0 | 6 |
| waits | 13/39 | 7 | 5.0 |
| find | 0/39 | - | 5 |
| detail=full | 7/39 | 10.5 | 5 |
| rows region | 2/39 | 9.5 | 5 |

### Failures by root cause

| root cause | text dev | rich dev | full dev | text held-out | rich held-out | full held-out | total |
|---|---|---|---|---|---|---|---|
| model reasoning | 0 | 7 | 1 | 2 | 4 | 2 | 16 |
| observation limitation (text: focus not visible) | 9 | 0 | 0 | 3 | 0 | 0 | 12 |
| runtime bug | 0 | 0 | 0 | 0 | 0 | 2 | 2 |
| runtime bug (possible) | 0 | 0 | 1 | 0 | 0 | 0 | 1 |

Model-reasoning failures by kind: claimed done, wrong: text 0, rich 6, full 3; left the app, then stuck: text 1, rich 0, full 0; out of turns: text 1, rich 5, full 0

Each failed run:

- dev dialog-checklist rich rep0: model reasoning (out of turns)
- dev dialog-checklist rich rep1: model reasoning (claimed done, wrong)
- dev dialog-checklist rich rep2: model reasoning (claimed done, wrong)
- dev dialog-checklist text rep0: observation limitation (text: focus not visible)
- dev dialog-checklist text rep1: observation limitation (text: focus not visible)
- dev dialog-checklist text rep2: observation limitation (text: focus not visible)
- dev htop-sort text rep1: observation limitation (text: focus not visible)
- dev htop-sort text rep2: observation limitation (text: focus not visible)
- dev mc-copy text rep0: observation limitation (text: focus not visible)
- dev vim-edit full rep1: model reasoning (claimed done, wrong)
- dev vim-edit rich rep0: model reasoning (out of turns)
- dev vim-edit rich rep1: model reasoning (out of turns)
- dev w3m-link full rep1: runtime bug (possible); flags quiet_race_possible
- dev w3m-link rich rep1: model reasoning (out of turns)
- dev w3m-link rich rep2: model reasoning (out of turns)
- dev w3m-link text rep0: observation limitation (text: focus not visible)
- dev w3m-link text rep1: observation limitation (text: focus not visible)
- dev w3m-link text rep2: observation limitation (text: focus not visible)
- held-out nano-append rich rep0: model reasoning (claimed done, wrong)
- held-out nano-append rich rep2: model reasoning (claimed done, wrong)
- held-out nano-append text rep2: model reasoning (out of turns)
- held-out ncdu-largest full rep0: runtime bug; flags dropped_input
- held-out ncdu-largest full rep1: runtime bug; flags dropped_input
- held-out ncdu-largest text rep2: observation limitation (text: focus not visible)
- held-out tig-history text rep2: model reasoning (left the app, then stuck)
- held-out whiptail-radio full rep0: model reasoning (claimed done, wrong)
- held-out whiptail-radio full rep2: model reasoning (claimed done, wrong)
- held-out whiptail-radio rich rep0: model reasoning (claimed done, wrong)
- held-out whiptail-radio rich rep1: model reasoning (claimed done, wrong)
- held-out whiptail-radio text rep1: observation limitation (text: focus not visible)
- held-out whiptail-radio text rep2: observation limitation (text: focus not visible)

## deepseek-v4.1-flash-coder-iq2xxs

### Success (95% Wilson interval)

| tasks | text | rich | full |
|---|---|---|---|
| **development** (8 tasks) | 15/24 (43%–79%) | 23/24 (80%–99%) | 20/24 (64%–93%) |
| **held-out** (5 tasks) | 7/15 (25%–70%) | 9/15 (36%–80%) | 12/15 (55%–93%) |
| all | 22/39 (41%–71%) | 32/39 (67%–91%) | 32/39 (67%–91%) |

### Paired by task, development (8 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 4 / 1 / 3 | 0.38 | +33% (+4% to +67%) |
| full vs text | 3 / 1 / 4 | 0.62 | +21% (-4% to +50%) |
| full vs rich | 0 / 1 / 7 | 1.00 | -12% (-38% to +0%) |

### Paired by task, held-out (5 tasks)

| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |
|---|---|---|---|
| rich vs text | 3 / 2 / 0 | 1.00 | +13% (-33% to +60%) |
| full vs text | 2 / 0 / 3 | 0.50 | +33% (+0% to +73%) |
| full vs rich | 4 / 1 / 0 | 0.38 | +20% (-27% to +53%) |

### Effort per run: median [IQR] (p90)

| tasks | condition | runs | turns | tool calls | prompt tokens | completion tokens | wall s |
|---|---|---|---|---|---|---|---|
| development | text | 24 | 26 [13–30] (30) | 26 [12–30] (30) | 56398 [32255–86120] (101203) | 2471 [1411–3184] (4038) | 43 [28–56] (70) |
| development | rich | 24 | 13 [9–24] (30) | 12 [8–23] (30) | 33731 [19900–68729] (94917) | 1406 [643–2582] (3571) | 29 [18–46] (62) |
| development | full | 24 | 12 [7–16] (25) | 10 [6–16] (26) | 34625 [20303–56162] (151065) | 1621 [1048–3090] (23746) | 30 [22–54] (323) |
| held-out | text | 15 | 23 [12–30] (30) | 22 [12–30] (30) | 39332 [15810–68497] (78874) | 2286 [1173–3399] (4721) | 41 [21–56] (71) |
| held-out | rich | 15 | 13 [10–23] (30) | 12 [10–22] (30) | 23996 [18510–67076] (122659) | 1706 [1072–2329] (4136) | 33 [20–49] (60) |
| held-out | full | 15 | 9 [7–12] (19) | 9 [7–11] (19) | 20068 [14827–36203] (65699) | 1054 [856–2610] (4955) | 21 [16–43] (72) |

### Effort on successful runs of the same task

Per task: median over its successful runs in each condition; then the geometric mean of the per-task ratios (x / y). Below 1: x needed less. Only tasks with successes in both conditions.

| tasks | comparison | tasks | turns ratio (95% CI) | prompt-token ratio (95% CI) | wall-time ratio (95% CI) |
|---|---|---|---|---|---|
| development | rich vs text | 6 | 0.87 (0.62–1.18) | 0.92 (0.60–1.38) | 1.00 (0.66–1.47) |
| development | full vs text | 6 | 0.66 (0.48–0.95) | 0.82 (0.50–1.44) | 1.09 (0.79–1.60) |
| development | full vs rich | 7 | 0.76 (0.59–0.99) | 0.92 (0.61–1.35) | 1.05 (0.81–1.32) |
| held-out | rich vs text | 3 | 0.69 (0.40–1.29) | 0.84 (0.34–1.85) | 0.67 (0.39–1.18) |
| held-out | full vs text | 3 | 0.58 (0.40–0.71) | 0.86 (0.45–1.26) | 1.20 (0.75–1.58) |
| held-out | full vs rich | 5 | 0.77 (0.46–1.22) | 0.91 (0.45–1.76) | 1.50 (0.76–2.89) |
| all | rich vs text | 9 | 0.81 (0.60–1.07) | 0.90 (0.59–1.31) | 0.88 (0.62–1.23) |
| all | full vs text | 9 | 0.63 (0.50–0.82) | 0.83 (0.57–1.28) | 1.13 (0.87–1.48) |
| all | full vs rich | 12 | 0.77 (0.58–0.99) | 0.92 (0.62–1.34) | 1.22 (0.88–1.72) |

### Where the calls go (median per run; successful runs)

| condition | observation calls | action calls | keys or steps per action call |
|---|---|---|---|
| text | 8.5 | 7.5 | 1.0 |
| rich | 6.0 | 5.0 | 1.0 |
| full | 3.0 | 4.5 | 1.2 |

Utilities in the full condition: share of runs that used each, and median turns of successful runs with and without it (observational: tasks differ, so this is not a causal estimate).

| utility | runs using it | median turns, successful runs using it | not using it |
|---|---|---|---|
| multi-step acts | 25/39 | 12 | 7 |
| targets | 0/39 | - | 9.0 |
| refs | 14/39 | 7.0 | 10.5 |
| clicks | 16/39 | 7.0 | 10.5 |
| waits | 15/39 | 12.5 | 7.0 |
| find | 9/39 | 8.5 | 9.5 |
| detail=full | 11/39 | 15.5 | 7.5 |
| rows region | 12/39 | 11 | 8 |

### Failures by root cause

| root cause | text dev | rich dev | full dev | text held-out | rich held-out | full held-out | total |
|---|---|---|---|---|---|---|---|
| model output malformed (server 500) | 0 | 0 | 0 | 0 | 1 | 0 | 1 |
| model reasoning | 1 | 1 | 1 | 4 | 5 | 2 | 14 |
| observation limitation (text: focus not visible) | 8 | 0 | 0 | 4 | 0 | 0 | 12 |
| runtime bug | 0 | 0 | 1 | 0 | 0 | 1 | 2 |
| runtime bug (possible) | 0 | 0 | 2 | 0 | 0 | 0 | 2 |

Model-reasoning failures by kind: claimed done, wrong: text 2, rich 2, full 3; left the app, then stuck: text 1, rich 0, full 0; out of turns: text 2, rich 4, full 0

Each failed run:

- dev dialog-checklist full rep0: runtime bug; flags fused_clicks
- dev dialog-checklist full rep1: model reasoning (claimed done, wrong)
- dev dialog-checklist full rep2: runtime bug (possible); flags quiet_race_possible
- dev dialog-checklist text rep0: observation limitation (text: focus not visible)
- dev dialog-checklist text rep1: observation limitation (text: focus not visible)
- dev dialog-checklist text rep2: observation limitation (text: focus not visible)
- dev fzf-pick text rep0: model reasoning (out of turns)
- dev htop-sort text rep1: observation limitation (text: focus not visible)
- dev htop-sort text rep2: observation limitation (text: focus not visible)
- dev mc-copy full rep2: runtime bug (possible); flags quiet_race_possible
- dev mc-copy rich rep2: model reasoning (out of turns)
- dev w3m-link text rep0: observation limitation (text: focus not visible)
- dev w3m-link text rep1: observation limitation (text: focus not visible)
- dev w3m-link text rep2: observation limitation (text: focus not visible)
- held-out less-search rich rep1: model reasoning (out of turns)
- held-out less-search rich rep2: model reasoning (out of turns)
- held-out nano-append full rep0: model reasoning (claimed done, wrong)
- held-out nano-append full rep1: runtime bug; flags adapter_crash
- held-out nano-append text rep0: model reasoning (claimed done, wrong)
- held-out nano-append text rep1: model reasoning (out of turns)
- held-out ncdu-largest rich rep0: model reasoning (out of turns)
- held-out ncdu-largest text rep0: model reasoning (left the app, then stuck)
- held-out ncdu-largest text rep1: observation limitation (text: focus not visible)
- held-out ncdu-largest text rep2: model reasoning (claimed done, wrong)
- held-out tig-history rich rep2: model output malformed (server 500)
- held-out whiptail-radio full rep1: model reasoning (claimed done, wrong)
- held-out whiptail-radio rich rep1: model reasoning (claimed done, wrong)
- held-out whiptail-radio rich rep2: model reasoning (claimed done, wrong)
- held-out whiptail-radio text rep0: observation limitation (text: focus not visible)
- held-out whiptail-radio text rep1: observation limitation (text: focus not visible)
- held-out whiptail-radio text rep2: observation limitation (text: focus not visible)

