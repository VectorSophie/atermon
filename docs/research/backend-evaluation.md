# Backend (emulator engine) evaluation

**Question:** which engine should hold the authoritative terminal state inside the Atermon runtime?

**Candidates required by the brief:** libghostty-vt, alacritty_terminal, wezterm-term and xterm.js (headless).

**Controls:** libvterm, avt, vt100 and pyte. They were added because competitors use them (ht uses avt, shpool uses vt100, uterm uses pyte, Neovim uses libvterm).

Harnesses: `research/experiments/e2-engines/` (one adapter per engine, same trace format, same JSON output).

## Method

| test | what | data |
|---|---|---|
| E2 real apps | 26 traces of real apps recorded through a PTY (E1), 75 checkpoints. Each engine's visible rows and cursor are compared with the **majority of 7 voters**. | `results/e2-summary.md`, `results/e2-engines/*.json` |
| E2 round-trip | serialize each engine's state, feed it into a fresh instance, compare rows and cursor | same |
| E2b spec fixtures | 18 hand-checked VT fixtures at 10×4 with expectations from xterm ctlseqs, plus 5 Unicode-cluster probes with no single right answer | `results/e2-fixtures.md` |
| E2 throughput | 64 MiB of concatenated real-app output, 3 runs, median | `results/e2-bench/summary.txt` |

**Fairness:**
- Every engine is fed identical bytes with no query answers.
- Wide-character spacer cells are skipped uniformly, and zero-width characters are appended.
- xterm.js is tested twice: with its default Unicode 6 widths (`xterm`) and with the unicode11 addon (`xterm11`).
- My own expectation errors in E2b (1049 cursor save, DECSC/DECRC, combining NFC/NFD) were found because several engines agreed against me. I fixed the expectations, not the engines.
- alacritty keeps a literal TAB character in a cell for copy/paste. The adapter maps it to a space; this is an extraction artifact, not an emulation bug.

**Limits:**
- 75 checkpoints from 26 apps at one size (mostly 80×24 and 120×40).
- No resize-reflow tests.
- Majority vote can't detect a bug that all engines share.
- RSS is indicative only: the harness buffers the whole stream.

## Results

### Fidelity

| engine | real-app rows | cursor | spec fixtures /18 | notable divergences (E2/E2b) |
|---|---|---|---|---|
| **libghostty-vt 1.0.2** | **75/75** | **75/75** | **18** | Unicode clusters: flag drawn width 4 |
| alacritty_terminal 0.26 | 75/75 | 74/75 | 17 | ignores legacy `?47` alt screen (matches tui-test's `NoLegacyAlternateScreen`) |
| wezterm-term (aed0492) | 75/75 | 74/75 | 15 | 1049 doesn't preserve the cursor; a wide character in the last column doesn't wrap; CUP clamp reports column 10 |
| xterm.js 6 (Unicode 11) | 75/75 | 73/75 | 18 | none on fixtures; round-trip issue below |
| xterm.js 6 (default Unicode 6) | 73/75 | 73/75 | 18 | width of newer emoji |
| libvterm 0.3.3 | 73/75 | 75/75 | 16 | btop box glyph becomes `U+FFFD`; ignores `?47`; still reports the alt screen after RIS (possibly an adapter artifact) |
| avt 0.21 | 75/75 | 75/75 | 17 | cursor off by one after a combining mark |
| vt100 0.18.1 | 72/75 | 73/75 | 15 | no DEC special graphics (dialog boxes become `lqqk`); 1049 doesn't save the cursor; `?47` homes the cursor |
| pyte 0.8.2 | 57/75 | 60/75 | 11 | no alt screen, no REP, crashes on `CSI > 4;2 m` (vim) |

### Inspection and serialization

| engine | read model | serialize state to VT | native snapshot | VT round-trip (75) |
|---|---|---|---|---|
| libghostty-vt | render-state row/cell iterator: graphemes, style, wide flags, hyperlinks, selection, search, **OSC 133 prompt state** (`CURSOR_AT_PROMPT`), kitty graphics | formatter: PLAIN / VT / **HTML**, with "extras" (modes, palette, cursor) | versioned binary snapshot encode/decode, 1–10 KB, **format not under ABI promise** | **75/75** |
| alacritty_terminal | `Grid<Cell>` with flags | none | none | n/a |
| wezterm-term | lines with cell attributes, semantic zones, hyperlinks | none built in | none | n/a |
| xterm.js | buffer API | addon-serialize (VT, HTML) | none | 63/75: on alternate-screen checkpoints the restored cursor lands one column left |
| avt | lines plus `dump()` | `dump()` VT | none | 75/75 |
| vt100 | `Screen` cells | `state_formatted()` | none | 75/75 |
| libvterm | screen cells via callbacks | none | none | n/a |

ghostty's VT output carries about 5.6 KB of fixed palette and mode overhead (`EXTRAS_ALL`). Use selective extras for the wire, or the native snapshot for same-version peers.

### Input encoding

| engine | keys | mouse | paste / focus |
|---|---|---|---|
| libghostty-vt | **key encoder driven by the terminal's negotiated modes** (legacy, modifyOtherKeys, kitty flags) | encoder honouring 1000–1003/1006/1016 state | bracketed-paste and focus encoders |
| wezterm-term | `key_down` encodes against modes (including kitty) | `mouse_event` | yes |
| alacritty_terminal | none (it lives in the alacritty app) | none | none |
| xterm.js headless | none (`input()` takes raw data; the keyboard lives in the browser core) | none | none |
| others | none | none | none |

Encoding input from the **same** state that parsed the app's mode negotiation is what makes "send key Ctrl-Left / click row 3" correct. terminal-control relies on exactly this. An engine without encoders means re-implementing the xterm, kitty and mouse matrices.

### Throughput (64 MiB of real-app output, median of 3)

| engine | MB/s | max RSS |
|---|---|---|
| libghostty-vt (ReleaseFast, static) | **178** | 69 MiB |
| alacritty_terminal | 133 | 130 MiB* |
| avt | 126 | 130 MiB* |
| vt100 | 96 | 130 MiB* |
| libvterm | 61 | 65 MiB |
| xterm.js headless (Node, flow-controlled writes) | 28 | 177 MiB |
| wezterm-term | 17 | 130 MiB* |
| pyte | 2 | 142 MiB |

\* The Rust harness reads the whole trace into memory. The figures show the harness, not the engine.

Even the slowest viable engine is far faster than an interactive app can produce output (E1's busiest trace, textual, produced 52 KB). Throughput only matters for `cat bigfile` bursts and replay. It is not a deciding factor among the top four.

### Engineering factors

| factor | libghostty-vt | alacritty_terminal | wezterm-term | xterm.js headless |
|---|---|---|---|---|
| build | Zig 0.17 for the C ABI (Rust crate 0.2.1 pins Zig 0.15.2; crate HEAD needs Zig 0.17 + Rust 1.96). Static lib about 2 MB of code; the test binary is 12.9 MB unstripped | `cargo add` | git dependency only; pulls a large part of the wezterm workspace | npm, pure JS |
| API stability | **C ABI 1.0 declared stable** (vt-1.0.0/1.0.2, Nov 2026); snapshot format versioned separately | semver 0.x, used by alacritty, tui-test and Zed | not published; no stability statement; last tagged wezterm release 2024-02 | 6.x semver, VS Code-scale user base |
| threading | **not thread-safe**: one owner thread (actor), as in compoundingtech/pty | `Term` is `Send` | `Send` | single-threaded JS |
| portability | Linux, macOS, Windows, wasm (A: targets in `build.zig`; T: Linux only) | everywhere Rust runs | same | everywhere Node/JS runs, including the browser |
| same engine in the browser | **yes** (ghostty-web: WASM) | no | no | yes (xterm.js) |
| maintenance | very active; used by terminal-control, agent-tty, zmx, vibetunnel, headless-terminal, compoundingtech/pty, tui-test (optional) | active | engine active; packaging stalled | active |
| licence | MIT | Apache-2.0 | MIT | MIT |
| AGPL-3.0-only compatible | yes | yes | yes | yes |

## Recommendation

**Primary: libghostty-vt via its C ABI**, owned by a single actor thread, behind an internal `Engine` boundary. The reasons:

- It is the only candidate that is top-ranked on **every** axis measured: fidelity (75/75 and 18/18), inspection depth (OSC 133 prompt state, hyperlinks, search), serialization (VT and HTML with a verified 75/75 round-trip, plus a native snapshot), **mode-aware input encoders**, and throughput.
- It has a declared-stable ABI, and the same engine is available in the browser.

**Costs:**
- a Zig toolchain in the build, pinned per release;
- no thread safety, so use the actor pattern;
- the snapshot format is outside the ABI promise, so never persist it across versions; persist VT or the raw log instead;
- a young 1.0 ABI. Mitigate by pinning `vt-1.0.x` and keeping the boundary narrow.

**Rust binding vs C ABI:**
- Use the C ABI directly (bindgen, or a small hand-written FFI).
- The community crate is convenient but lags the ABI and has a different Zig pin.
- Revisit if the crate becomes official.

**Fallback: alacritty_terminal.** It is pure Rust and 75/75 on real apps, but it needs its own input encoders and serializer, and it lacks `?47`. Keep the `Engine` boundary small enough that a swap is weeks of work, not months: feed, snapshot, rows/cells, cursor, modes, encode_key, encode_mouse, serialize.

**Rejected as the authoritative engine:**
- **wezterm-term:** not published, and its fidelity bugs were confirmed by fixtures.
- **xterm.js headless:** no encoders, a serialize round-trip bug, and it needs a JS runtime. It remains a fine **client** renderer.
- **pyte, vt100:** fidelity.
- **libvterm:** fidelity, and no serializer.
