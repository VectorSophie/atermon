# Terminal fundamentals (what the runtime must get right)

This document covers only the points that constrain Atermon's design. Experiment references point to `research/results/`.

## 1. PTY and termios (POSIX)

- `openpty`/`posix_openpt` gives a master/slave pair. The child calls `setsid()` and then `TIOCSCTTY` on the slave, so the slave becomes its controlling terminal and Ctrl-C reaches the **foreground process group**.
- **Window size:** `TIOCSWINSZ` on the master makes the kernel send `SIGWINCH` to the foreground pgrp. A resize is a state change that apps answer asynchronously by redrawing. Clients must treat any screen observed after a resize as provisional until the app redraws.
- **Line discipline (termios):**
  - In canonical mode (`ICANON`), the kernel buffers input until a newline, and editing keys (ERASE, KILL) are handled in-kernel. Bytes written without a newline are not readable by the app (E5 part B).
  - `ECHO` off with `ICANON` on is the classic secret-prompt signature. The runtime should flag this so clients can redact input.
  - `ISIG` turns `^C`/`^Z`/`^\` into signals.
  - Writing `0x03` to the master is therefore **not** the same as `kill(SIGINT)` when the app is in raw mode. Atermon must offer both: `keys("ctrl-c")` and `signal(INT)`.
- **Readiness signals the kernel exposes** (E3):
  - `tcgetpgrp(master)` gives the foreground pgrp;
  - `/proc/<pid>/task/<tid>/{stat,syscall,wchan}` give the blocking syscall and its fds;
  - `/proc/<pid>/fdinfo` gives epoll interest lists (`tfd:`);
  - `TIOCINQ`/`FIONREAD` on the **slave** gives bytes written but not yet read by the app (E5);
  - `tcgetattr` on the slave gives ICANON/ECHO.

  These are hints, not truth: see §7.
- **EOF and exit:** master reads return `EIO` once every slave fd is closed. That is not the same as the child exiting (daemonised grandchildren can keep the slave open). Exit status comes only from `waitpid`. compoundingtech/pty's close-path contract encodes exactly this.
- **Flow control:** if the host stops reading the master, the kernel buffer fills (about 4 KiB to 64 KiB) and the app blocks in `write`. Backpressure therefore reaches the app naturally. The host must never block the PTY reader on a slow client: give each client a bounded queue and coalesce, or drop to "send a snapshot".

## 2. Windows ConPTY

- `CreatePseudoConsole(size, hInput, hOutput)`, attached via `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`. **conhost renders the console buffer and re-emits VT.** Output is a re-rendering, not the app's original bytes, so byte-exact recording is impossible.
- Known behaviours:
  - initial clear and redraw;
  - DSR/CPR is answered by conhost itself;
  - `ResizePseudoConsole` reflows;
  - no foreground-pgrp or `/proc` equivalent;
  - input arrives as VT and is translated to `INPUT_RECORD`s (win32-input-mode).
- portable-pty and tui-test bundle ConPTY handling. Readiness heuristics H3/H4 have no Windows analogue, so the Windows tier must rely on output quiet and cooperative signals.
- **R0 scope:** documented only. The Windows lab machine was not used for ConPTY experiments, so this is an open question for R1.

## 3. ECMA-48 and xterm control sequences

- ECMA-48 defines the C0/C1 controls and the CSI/OSC/DCS/APC/SOS/PM string syntax. The parser is the Paul Williams DEC-compatible state machine, which all modern engines use.
- xterm's `ctlseqs` is the de facto spec for everything after the VT220. The sequences E1 found in use are:

| need | sequences | E1 apps |
|---|---|---|
| screen modes | DECSET 1049/1047/47 (alt screen), 25 (cursor), 7 (wrap), 2004 (bracketed paste), 1004 (focus), 2026 (synchronized output) | all full-screen apps; btop and yazi use 2026 |
| mouse | 1000/1002/1003 tracking, 1006 SGR, 1015 urxvt, 1016 SGR-pixel | textual, htop, mc, lazygit |
| queries the host **must answer** | DA1 `CSI c`, DA2 `CSI > c`, DSR/CPR `CSI 6n`, XTVERSION `CSI > q`, OSC 10/11 `?`, DECRQM `CSI ? Ps $ p`, kitty keyboard `CSI ? u`, XTGETTCAP, DECRQSS, XTWINOPS | vim, nvim, helix, yazi, gum, tmux, textual |
| semantic marks | OSC 133 A/B/C/D, OSC 7, OSC 8, OSC 52 | shells with integration |

- **Answering queries is mandatory.** gum and reline block on CPR, and neovim 0.12 errors without OSC 10/11 (agent-tty `terminalQueryResponder.ts`). The emulator (libghostty `device`/`size_report`) produces most answers. The host must route them to the PTY and must not forward a **client's** answers, because several clients would answer twice.
- **Spec gaps** that E2b found across engines:
  - legacy `?47`, ignored by alacritty and vterm;
  - 1049 cursor save, missed by wezterm and vt100;
  - a wide character at the last column, which does not wrap in wezterm;
  - DEC special graphics, not translated by vt100.

## 4. terminfo

- `TERM` selects a terminfo entry. Apps use it for capabilities; newer toolkits (crossterm, bubbletea, textual) probe at runtime instead.
- Choice: run apps with `TERM=xterm-256color` plus `COLORTERM=truecolor` by default. That is the most widely supported pair, and the E1 lab ran on it. Optionally ship `xterm-ghostty` once the engine choice is final. **Never** advertise a capability the engine can't render. DA1/XTVERSION answers must be consistent with `TERM`.

## 5. Unicode width

- `wcwidth` tables differ by Unicode version: xterm.js defaults to Unicode 6 and needs the unicode11 addon. Grapheme clustering (ZWJ sequences, skin tones, flags, keycaps, VS16) is **not standardised for terminals**.
- E2b cluster fixtures: engines disagree on the width of flags, keycaps and VS16 emoji. For example, ghostty treats a flag as width 4, and avt's cursor drifts after combining marks. There is no single correct answer.
- **Consequence:** the server-side engine is the source of truth for cell positions. Clients that render must either use the same engine (ghostty-web/WASM), or render from cell data rather than re-parsing bytes. Mode 2027 (grapheme clustering) can be negotiated where both sides support it.

## 6. Kitty protocols

- **Keyboard:** progressive enhancement flags (`CSI > flags u`), queried with `CSI ? u`. Used by nvim, helix, yazi and fish 4. They disambiguate Esc and modifier keys. The input encoder must produce the encoding **the app negotiated**: libghostty's key encoder reads that from terminal state.
- **Graphics:** APC `_G` sequences. yazi probes for them. R0 records the probe answers; rendering images is out of R0 scope, and textual snapshots will show placeholders.

## 7. Why "is it waiting for input?" has no general answer (E3)

| heuristic | correct / 21 | fails on |
|---|---|---|
| H1 output quiet ≥ 500 ms | 13 | anything busy and silent (sleep, CPU, network) |
| H2 foreground is the shell (npcterm, terminal-use) | 10 | every REPL, editor, pager and prompt |
| H3 all threads idle and some thread blocked in read/poll | **19** | htop (periodic redraw), nested tmux (outer client always waits) |
| H4 H3 plus the blocking fd is the tty | 18 | fzf (reads a separately opened `/dev/tty`; fixable by resolving the fd's device), plus H3's failures |

**Fundamental limits:**
- multiplexers and ssh hide the real app;
- an app can be blocked on the tty while a worker thread computes;
- animations never go quiet.

**Design rule:** report evidence (`fg_pgrp`, `blocked_on_tty`, `quiet_ms`, `canonical`, `echo`, `prompt_mark`) and let waits compose it. Return a definite "ready" only from cooperative signals: an OSC 133 prompt mark, or an app's semantic channel.

## 8. Input delivery states (E5 part B)

The runtime can observe four distinct moments:

1. **accepted**: the host took the request (revision check passed);
2. **written**: the bytes are in the master;
3. **consumed**: `TIOCINQ` on the slave returns to 0, so the app has `read()` the bytes;
4. **reflected**: the screen revision moves after consumption.

"Consumed" is observable on Linux and macOS only if the host keeps a slave fd open. In canonical mode, bytes without a newline stay queued, and that is correct, not a hang.

"Application-confirmed" needs cooperation: OSC 133 C/D, or a semantic channel acknowledgement.
