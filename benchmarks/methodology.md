# Atermon Compatibility Suite: methodology

**Goal:** measurable, reproducible claims about how well a terminal runtime (Atermon or a competitor) lets humans, agents and programs drive real terminal apps. Each claim must be compared against a fair baseline.

R0 built the first version of each layer as an experiment. R1 turns them into a suite.

## Layers

| layer | question | R0 prototype | metric |
|---|---|---|---|
| L0 engine fidelity | Is the screen state right? | E2 (real traces, majority vote) and E2b (spec fixtures) | rows, cursor, alt-screen and modes agreement; round-trip equality |
| L1 query and mode handling | Do apps start and behave as they would in a real terminal? | E1 census | every query in the census is answered; no app-visible timeouts |
| L2 input correctness | Does `key X` / `click (r,c)` / `paste` reach the app as intended? | not built | per-app scripted action, then expected screen region (corpus `ready` + expected text) |
| L3 readiness and waits | Does `wait` return when, and only when, the app is ready? | E3 | confusion matrix over the scenario set; latency to the correct verdict |
| L4 concurrency | Do stale actions get stopped? Is control transferable? | E5 | wrong-target rate, accepted-but-wrong rate, retries, latency |
| L5 observation cost | How much does it cost to observe? | E4 | bytes and tokens per checkpoint; bytes per frame, compressed and uncompressed |
| L6 resync and multi-observer | Is a reconnecting or late client correct? Does a slow client hurt others? | E6 (tail replay) | correctness after reconnect; other clients' latency with one stalled client |
| L7 performance | Throughput and latency | E2 bench, terminal-control's `perf/agent-rendering.md` approach | MB/s, send→observed p50/p99, RSS |

### Additional areas (not prototyped in R0)

| area | test | pass criterion (v1 target) |
|---|---|---|
| process lifecycle | spawn, exit codes, signals to the foreground pgrp, orphaned grandchildren holding the slave, `EIO` vs exit, kill on session close | the exit status always equals `waitpid`; no zombie processes; no leaked fds (checked via `/proc/self/fd`) |
| network interruption | drop, delay or reorder the transport (tc netem in the container); kill and restart the client mid-stream | after reconnect, the client screen equals the host screen at the reported revision (byte-exact cells); no input applied twice (op_id idempotency) |
| multi-client sync | N observers (1, 10, 100) and 1 controller; one observer deliberately stalled | every non-stalled observer converges to the latest revision within the coalescing interval + 50 ms; the stalled one is coalesced or resynced, never blocks the others |
| control transfer | lease grant, expire, revoke, steal attempts | input without a valid lease is rejected 100% of the time; transfers are visible to all clients |
| security and authorisation | remote bind without auth; wrong Origin; expired token; observer attempting input; OSC 52 / title injection from app output; oversized messages | every case refused and logged; no client-visible clipboard write without opt-in |
| endurance | 24 h session with periodic output and attach/detach churn; `yes` flood | RSS bounded (scrollback cap); no fd or thread growth; throughput not degraded |

### Pass criteria for the prototyped layers

| layer | pass |
|---|---|
| L0 | 100% of spec fixtures with a cited expectation; real-app agreement ≥ the best competitor engine on the same traces; serialize round-trip 100% |
| L1 | zero unanswered queries from the corpus census; no app startup slower than in a real terminal (+100 ms) |
| L2 | ≥ 99% scripted-action success on the 15-app set, with each failure triaged |
| L3 | `wait ready` never returns *ready* while ground truth is *busy* (no false positives); false negatives are allowed but reported with evidence |
| L4 | zero accepted-but-wrong actions when the guard is on and the change is visible before the send; starvation is surfaced as an explicit `stale` error, never a silent drop |
| L5 | the agent default (text at a revision) is ≤ the competitors' default observation in tokens on the same checkpoints |
| L6 | a reconnecting client's screen is correct 100% of the time (snapshot-based); one stalled client causes no extra latency for the others |
| L7 | send→observed p50 ≤ 10 ms locally (terminal-control measures about 6 ms); engine throughput ≥ 100 MB/s |

## Fair baselines

Every Atermon number is reported next to:

1. **The simplest thing that works:** pexpect plus pyte (L0–L3), raw `tmux send-keys`/`capture-pane` (L2–L6), or ttyd (L6 browser).
2. **The strongest competitor for that layer** at a pinned version:
   - terminal-control (L2, L3, L7);
   - agent-tty (L3, L5);
   - tui-test (L0, L2);
   - zmx or vibetunnel (L6).
3. **The same engine without Atermon's feature**, where possible. For example, L4 naive vs guarded uses the same host and only the guard toggled. That isolates the effect of the feature from engine quality.

**Rules:**
- **Same bytes, same size, same seed.** Traces are replayed from recordings (`research/results/e1-traces`); live tests pin app versions (`research/experiments/lab/Dockerfile`).
- **Show your own failures.** Report the expected-vs-actual for every failure, and fix expectations only with a cited spec reason. E2b did this three times (1049 cursor save, DECSC/DECRC, NFC/NFD).
- **No single correct answer means no grade.** Unicode cluster widths are recorded as a divergence table, not pass/fail.
- **Majority vote only between independent implementations.** xterm and xterm11 count as one vote family, and the voter set is listed in every result.
- **Kernel or timing dependent results:** at least 20 trials per cell, with medians and p90 reported, plus the host spec. E3 and E5 ran in Docker on the lab host (Ubuntu 24.04 container, x86_64). Note CPU contention: do not run benchmarks concurrently.
- **Token counts** use a named tokenizer (o200k_base via tiktoken 0.8.0), labelled as an approximation for other models.

## Scenario format

Scenarios are JSON (see `research/experiments/e1-traces/scenarios.json`):

```json
{"name": "lazygit", "cmd": ["lazygit"], "cwd": "/tmp/w/repo",
 "setup": "rm -rf /tmp/w/repo && mkdir -p /tmp/w/repo && cd /tmp/w/repo && git init -q && ...",
 "startup": 3,
 "steps": [{"mark": "opened"}, {"send": "2"}, {"mark": "files-panel"}, {"send": "q"}]}
```

- `send` takes raw bytes. The R1 suite adds `key`, `click`, `paste` and `signal` so L2 tests the encoder rather than the scenario author.
- `wait` is a regex on the screen; R1 adds the composable waits.
- `mark` creates a checkpoint that all layers grade.

## Running R0 experiments

Run everything in the lab container as a non-root uid, with a disposable working directory:

```sh
docker build -t atermon-lab:r0 research/experiments/lab
docker run --rm --user $(id -u):$(id -g) -e HOME=/tmp/h -v $PWD/research:/work/research \
  -w /work/research/experiments atermon-lab:r0 bash e1-traces/run.sh
```

Then, in order:
1. `e2-engines/to_bin.py`, then `run.sh` and `compare.py`; then `fixtures.py` and `fixtures_check.py`; then `bench.sh`.
2. `e3-input-wait/probe.py`.
3. `e4-observation/observe.py`.
4. `e5-revision-input/race.py`.

Outputs go to `research/results/`. The 65 MB binary traces (`e2-bin/*.bin`) are regenerated, not committed.

## Corpus

`benchmarks/corpus/apps.json` lists 77 apps with category, screen and input mode, toolkit, licence, install method and readiness signal. Apps marked `r0: "set"` (15) form the default suite. Apps that need accounts, paid APIs, a database or a cluster are catalogued but excluded until disposable fixtures exist.
