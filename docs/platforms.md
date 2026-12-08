# Platforms: what works where

Labels: **tested** = ran here; **CI** = a GitHub-hosted runner job exists (`.github/workflows/platforms.yml`), with
its result recorded in the PR; **compiles** = built for that target, not run; **expected** = reasoning from source.

## Summary

| | daemon + CLI | engine | evidence |
|---|---|---|---|
| Linux x86_64 | tested | libghostty-vt (default), alacritty | `dev/full-suite.sh` on both engines: unit, integration, agent, 44 real-app interactions, reconnect fidelity, Chromium desktop and phone, flood |
| Linux aarch64 | static binary builds (cross, `rust-lld`) | libghostty-vt | release workflow; not run |
| any static Linux userland | tested: musl binary runs sessions in bare Alpine 3.22 | libghostty-vt | checked once, by hand |
| macOS (aarch64, x86_64) | CI (`macos-15`): unit, integration on both engines, agent interface, operations | libghostty-vt, alacritty | integration 13/13 on each engine, agent 8/8, operations 11/11 (2026-12-07); not run on a physical Mac |
| Windows 10/11 x86_64 | tested on Windows 11 (debug and release builds); CI | alacritty | `tests/windows.py` 17/17 (including Ctrl+C, session cleanup and concurrent first use) and `tests/apps.py` (operations, learning, verification) natively and in CI; `tests/app_tasks.py` 17 tasks completed and 1 refused as expected in 18 real applications; real Vim 9.1 `add_line` verified on disk; the `examples/demo.py` demos; `install.ps1` against a local mirror |

Clients (browser, Python SDK, Rust `atermon-protocol`, `--remote` over SSH) work on all three.

## Windows host

Only these places differ. The protocol, engines, WebSocket server and browser client are shared.

| place | Unix | Windows |
|---|---|---|
| local transport | Unix socket, 0700 directory, peer uid checked | loopback TCP on a random port. `%LOCALAPPDATA%\atermon\endpoint` holds the address and a local token, which `hello` must present (`Trust::LocalToken`). The file is protected by the profile directory's ACL. |
| autostart | `setsid`. Clients may start several at once; only the one holding `<socket>.lock` listens | Same lock. `DETACHED_PROCESS`, plus the standard handles marked non-inheritable, so the daemon does not hold a caller's pipes open. The new process group ignores Ctrl+C, and children inherit that, so the daemon restores it at startup: `send ctrl+c` interrupts apps (since 0.1.1) |
| signals | `kill(2)` | TERM, KILL and HUP terminate the process (`TerminateProcess`); other signals are refused with `unsupported`. Like `kill PID`, this ends only the session's own process: programs it started keep the console open until `rm`, which closes it and ends them. To interrupt, `send NAME ctrl+c` |
| `attach` | termios raw mode | console modes with VT input and output; size from the console buffer |
| `inspect` | `tcgetpgrp`, termios | null fields (as documented: hints, not guarantees) |

**Why not a named pipe.** A synchronous pipe handle serialises reads and writes. Every client reads on one thread
while writing on another, so that would need overlapped I/O in the stdlib-only Python SDK and the Rust client.
Loopback TCP with a token uses the authentication path that already exists (`hello` with a token), and the SDK
needs no new code beyond reading the endpoint file.

**ConPTY.** portable-pty drives ConPTY. ConPTY re-renders the console instead of passing the application's bytes
through, so the engine sees ConPTY's output. Tested: cmd.exe, vim, typing, waits, observe, find, guarded act,
attach inside a session (a real console), sharing over WebSocket, the MCP adapter, Ctrl+C, and the applications in
`tests/app_tasks.py` (PowerShell 5.1, Microsoft Edit, netsh, Neovim, Git, npm, Node and Python debuggers).
Not yet characterised: mouse modes and the kitty keyboard protocol through ConPTY.

Seen in applications, not caused by Atermon (the same input reaches Python's `input()` and Neovim intact):
Microsoft Edit 1.2.1 drops some typed symbols (`✓`, arrows, emoji) while keeping Hangul, Han and accented
letters; Python 3.13's new REPL keeps a half-typed line after Ctrl+C (the basic REPL clears it). `select` in
PSReadLine's completion grid stops with `ambiguous`, because the item is also on the command line.

**Engine.** libghostty-vt builds with Zig. The Windows CI job tries the libghostty-vt build without blocking on it.
Until it has passed and been checked, Windows releases use alacritty_terminal: it has no mode-aware kitty-keyboard
or mouse encoders, so input relies on legacy encodings.

## macOS

Everything the host uses is POSIX: PTYs, `setsid`, Unix sockets with peer credentials (`getpeereid`), termios.
`inspect` reads `/proc` for the foreground command, so that field is null on macOS. `integration.py` allows
for that and uses `vim` where Debian has `vim.basic`. The `platforms` workflow runs the unit, integration, agent and
operations suites on `macos-15`. macOS bash prints a notice about zsh above the first prompt; the tests set
`BASH_SILENCE_DEPRECATION_WARNING=1`.
