# R0 findings (experiments)

All experiments ran on the lab host (x86_64 Linux) inside the `atermon-lab:r0` container (Ubuntu 24.04), as a non-root uid, with disposable working directories.

**Reproduction:**
- commands: `benchmarks/methodology.md`;
- code: `research/experiments/`;
- raw outputs: `research/results/`.

Failures and my own mistakes are listed with each result.

## E1: real apps through a PTY (26 apps, query census)

**What:** a Python PTY recorder (`e1-traces/record.py`) ran scripted scenarios. It answered DA1, DA2, DSR/CPR, XTVERSION and OSC 10/11, counted every other query, and recorded output with timestamps.

**Results:**
- 26 of 26 scenarios recorded.
- 10 of 26 apps sent at least one query; yazi sent 9 kinds.
- 12 of 26 enabled mouse reporting.
- 15 of 26 enabled bracketed paste.
- btop and yazi used synchronized output (2026).
- Per-app details: `results/e1-traces/*.census.json` and `research/notes/application-taxonomy.md`.

**Failures and caveats:**
- pyte, the recorder's own live screen, crashed on vim's `CSI > 4;2 m`. The crash is caught and logged.
- The bash scenario's `\033` was sent as a real ESC, so readline mangled one printf. It is a minor scenario bug.
- `app-versions.txt` reports nvim for `vim` (alternatives); the scenario runs `vim.basic`.
- nethack had to run as root (setgid score file).

## E2 / E2b: engine comparison

See `research/notes/backend-evaluation.md`.

**Headline:** libghostty-vt matched the majority on 75/75 real-app checkpoints and passed 18/18 spec fixtures. Its VT round-trip was 75/75, and it was the fastest (178 MB/s).

**Real divergences found in other engines:**
- alacritty and libvterm ignore `?47`;
- wezterm and vt100 don't preserve the cursor on 1049;
- wezterm doesn't wrap a wide character in the last column;
- vt100 and pyte lack DEC special graphics;
- xterm.js serialize misplaces the cursor on alt-screen round-trips (63/75).

Unicode clusters (flags, keycaps, VS16, ZWJ) have **no consensus** width.

**My errors, corrected:** three fixture expectations were wrong: 1049 saves the cursor rather than homing it, DECSC/DECRC, and NFC vs NFD. Engines that agreed with each other against me exposed them.

xterm.js headless with flow-controlled writes ran at 28.4 MB/s. Its first run produced no data because writes were not awaited.

## E3: is the app waiting for input?

21 scenarios with ground truth.

| heuristic | correct |
|---|---|
| H1 output quiet ≥ 500 ms | 13 |
| H2 foreground process is the shell | 10 |
| H3 every thread idle and at least one blocked in read/poll | 19 |
| H4 H3, restricted to the tty fd | 18 |

Per-scenario table: `results/e3-input-wait/run2.json`.

**Failures:**
- htop (periodic redraw) fails every heuristic.
- A nested tmux fails H3 and H4.
- fzf fails H4: it reads `/dev/tty` through a separate fd. That is fixable by comparing the device, not the fd number.

**My error:** the first run sampled only the main thread and missed fzf's reader thread. Fixed by sampling every thread.

## E4: observation cost

See `research/notes/protocol-research.md` §1.

**Agents:** rendered text costs 12,082 tokens over 75 checkpoints; raw bytes cost 93,993 (7.8×). Diffs (14,808) don't beat the full screen at 80×24.

**Live viewers:** with per-connection deflate, raw, full-text and row-diff are within 1.6× of each other (22.6 KB, 14.1 KB and 16.8 KB over the 26 traces).

**Caveats:**
- The text encodings drop colour and attributes; raw keeps them.
- A cell-diff encoding with attributes was not measured.
- 80×24 and 120×40 screens only.

## E5: revision-aware input and delivery states

**Part B** (`TIOCINQ` on a held slave fd):

| app state | bytes visible | consumed |
|---|---|---|
| raw-mode reader | yes | after 1 ms |
| busy (`sleep 2`) | yes (2 bytes) | not consumed during the 2.5 s window |
| canonical `cat`, complete line | consumed before the first sample (< 0.5 ms) | — |
| canonical `cat`, partial line | **never visible**: canonical `TIOCINQ` counts only completed lines | — |

**My error:** the first sampler treated the initial 0 as "consumed". PTY writes reach the line discipline asynchronously. The sampler now waits for the bytes to become visible.

**Part A** (racy menu that reorders every 300 ms; the agent observes, thinks for T ms, then sends keys):

| think time | naive: correct (accepted but wrong) | guarded: correct | guarded rejections (total) | median latency naive / guarded |
|---|---|---|---|---|
| 0 ms | 20/20 (0) | 20/20 | 0 | 0.02 / 0.02 s |
| 20 ms | 19/20 (1) | 20/20 | 0 | 0.04 / 0.04 s |
| 100 ms | 15/20 (5) | 20/20 | 5 | 0.12 / 0.12 s |
| 250 ms | **5/20 (15)** | **20/20** | 47 | 0.27 / 0.77 s |
| 500 ms | 2/20 (18) | **0/20: starved** (10 rejections each, then gave up) | 200 | 0.52 / 7.0 s |

**Reading:**
- Naive sends act on a stale screen in proportion to think time divided by the change interval.
- The guard removed **every** wrong action: 0 accepted-but-wrong across all 100 guarded trials.
- The cost is retries and latency. Once think time exceeds the change interval, a whole-screen guard **can never succeed**.

**Design consequence (ADR 0004):**
- surface `stale` explicitly;
- let clients choose a policy;
- add **region-scoped guards** (reject only if the rows the action depends on changed).

**My error:** the first run observed at a fixed phase right after start, so no reorder could land inside the think window, and the two modes looked identical. I fixed it with a random observation phase.

**Residual risk not measured:** output the app has produced but the host hasn't read yet is invisible to the guard. The window is the PTY read latency, well under 1 ms here.

## E6: resync from a byte tail

Replaying the last K bytes into a fresh engine reproduced the final screen in:
- 3 of 18 traces at 1 KiB;
- 2 of 8 at 4 KiB;
- 2 of 3 at 16 KiB.

The only successes were apps that redraw the whole screen constantly (btop, lazygit, tmux). **Conclusion:** reconnect must use a state snapshot.

**Not done:** a live multi-observer test with real sockets (the slow-client effect). That needs the prototype host and is R1 work.

## E7: competitors on equivalent workflows

Same three workflows through terminal-control 1.2.1 (`termctrl` CLI) and agent-tty 0.5.0 (CLI). Raw log: `results/e7-workflows.txt`.

| workflow | termctrl | agent-tty | truth |
|---|---|---|---|
| W1: python REPL `6*7` round trip | correct; about 3–25 ms per CLI step | correct; about 450–1000 ms per CLI step (each CLI call starts Node; the host's own latency was not isolated) | `42` |
| W2: htop + idle wait (1 s) | CLI has no idle wait | idle wait returned after 1.5 s (htop redraws every 1.5 s, so a 1 s gap appears): the answer depends on the redraw period, not on readiness | htop is waiting for keys |
| W3: `sleep 3; echo …` in bash | a text wait for `done` returned **12 ms** after send, matching the **echoed command line**; a wait for an output-only marker returned correctly | `--idle-ms 500` returned **957 ms** after send, a false "ready" while the command was still running; the marker wait returned at 3,026 ms (correct) | busy for 3 s |

**Takeaways:**
- Both tools get the happy path right.
- Both waits can be fooled in ordinary use: echo matching for text waits, silence for idle waits. Neither reports *why* a wait fired, beyond the condition itself.
- This is the gap that ADR 0005 (evidence-reporting waits) and OSC 133 address.

**My errors on the first attempt:**
- `">>> "` with a trailing space never matches right-trimmed rows;
- agent-tty needs `--` before the command's arguments.

Both are fixed and recorded in the script.

**Not exercised:** tui-test (release binary name mismatch in my install script), headless-terminal (build failed: needs Zig 0.16), and the competitors' driver/MCP modes.

## Overall

1. **The engine question is settled by evidence:** libghostty-vt. alacritty_terminal is the fallback.
2. **The shared-session, control and delivery semantics** are the open space. Every primitive Atermon needs is observable on Linux:
   - revision;
   - lease;
   - written;
   - consumed (`TIOCINQ`);
   - observed.

   Application confirmation requires cooperation.
3. **Readiness can't be solved in general.** Report evidence, and prefer OSC 133 and app channels.
4. **Wire defaults:**
   - agents get text at a revision;
   - renderers get a VT snapshot, then raw output with deflate;
   - reconnects get a snapshot, never a byte tail.
