# Platforms: what works where (R2)

Labels: **tested** = ran here; **compiles** = `cargo check` for that target, not run;
**expected** = reasoning from source, not checked.

## Summary

| | daemon + CLI | clients (browser, Python SDK, Rust `atermon-protocol`, `--remote`) |
|---|---|---|
| Linux x86_64 | tested (full suites, both engines) | tested |
| Linux aarch64 | static binary builds (cross, `rust-lld`); not run | expected |
| macOS | compiles (aarch64, alacritty engine); ghostty for macOS not built here | expected |
| Windows | does not compile: 39 errors, all in the 5 places below | **tested**: Python SDK over SSH, and Edge, from Windows 11 |
| any static Linux userland | tested: musl binary runs sessions in bare Alpine 3.22 | |

Evidence: `research/results/r2/README.md` (2026-12-04).

## Why macOS is close

Everything the host uses is POSIX:
- PTYs (portable-pty);
- `setsid` for the daemon;
- Unix sockets with peer credentials (tokio `peer_cred` supports macOS via `getpeereid`);
- termios and signals.

The only Linux-specific read is `/proc/<pid>/comm` in `inspect`, which already degrades to `null`.

libghostty-vt builds for macOS upstream, since Ghostty is a macOS app first. The release workflow builds
both macOS targets on a GitHub macOS runner. **Not yet run**: a macOS build has not run, and no app has
been driven on macOS.

## What Windows needs

`cargo check --target x86_64-pc-windows-gnu` fails in exactly these places:

| place | Unix mechanism | Windows equivalent |
|---|---|---|
| `server.rs` listener | Unix socket, 0700 dir, `SO_PEERCRED` uid check | named pipe with an owner-only DACL (tokio `named_pipe`), or AF_UNIX on Windows 10+ plus a per-user directory ACL |
| `main.rs` autostart | `setsid` + `pre_exec` | `CREATE_NEW_PROCESS_GROUP` / `DETACHED_PROCESS` |
| `main.rs` / `session.rs` signals | `kill`, SIGHUP/TERM/…, SIGTERM handler | `TerminateProcess`, console control events; reduce `session.kill` to `TERM`/`KILL` |
| `attach.rs` | termios raw mode, `TIOCGWINSZ` | `SetConsoleMode` with VT input/output, `GetConsoleScreenBufferInfo` |
| `session.rs` `inspect` | `tcgetpgrp`, termios | not available on ConPTY; return nulls |

The PTY itself already works on Windows: portable-pty implements ConPTY. The engines, protocol,
WebSocket server and browser client are platform-neutral.

**Known ConPTY behaviour that affects fidelity.** ConPTY re-renders the console rather than passing the
app's bytes through, so the engine sees ConPTY's output, not the app's. It also answers some queries
itself. Expect differences in mouse modes and in the kitty keyboard protocol. This is untested here.

**Recommendation.** Keep Windows a client platform until someone needs native Windows apps. It already
works there today, through the browser, the SDK over SSH, or WSL. The port is contained: one `cfg`
module per row above, with no protocol change.

## Clients on Windows

- **Python SDK:** works. Its `ssh` and `url` transports are pure stdlib; only `connect(path=…)` needs
  AF_UNIX. Tested: Windows 11 → Tailscale SSH → Linux daemon, input→screen median 31 ms (n=20).
- **Browser:** tested with Edge, rendering a share link through `ssh -L`.
- **Rust:** the `atermon-protocol` crate compiles for Windows. `Client::connect_command` and `over`
  work; `connect(path)` is Unix-only.
- **CLI `--remote`:** needs the `atermon` binary, which doesn't build for Windows yet. Use WSL, or split
  the client commands out if there is demand.
