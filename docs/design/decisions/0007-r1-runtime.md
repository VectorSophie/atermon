# ADR 0007: R1 runtime: what was built and where it departs from R0

**Status:** accepted for R1 (implementation decisions; revisit at R2).

## Context

The owner approved R0 and asked for a minimal, usable runtime. The pieces:
- a host;
- a transport-independent protocol;
- a CLI, a browser client and a programmatic interface;
- persistent sessions, multiple clients and transferable control.

It must be local-first and secure by default, with no LLM or cloud dependency. The guidance was
"Build something usable before attempting to standardize everything."

## Decisions

1. **Engine binding.** Use the community crate `libghostty-vt` (uzaaft/libghostty-rs, MIT OR
   Apache-2.0) pinned to git rev `36a4ddd`, instead of hand-written FFI (a departure from ADR 0002).
   - At this rev it builds the vt-1.0.2 source with Zig 0.17 (the 0.15.2 pin was crates.io 0.2.1).
   - It already wraps what the host needs: effects (PTY write-back, title, DA, XTVERSION, size reports),
     the VT formatter, render-state iteration, and the key and mouse encoders.
   - Pinned by rev, with `GHOSTTY_SOURCE_DIR` for offline builds.
   - In dev builds its Zig code would be compiled in Debug mode, about 3000x slower. A cargo profile
     override builds it optimized.
2. **Fallback engine.** `alacritty_terminal` 0.26 sits behind the `alacritty` cargo feature, selected
   with `ATERMON_ENGINE=alacritty`. Both engines run the same unit tests.
   - It has legacy key encoding only, X10/SGR mouse encoding, and a minimal VT serializer (no scrollback
     or charsets).
   - It exists so a platform where Zig fails still gets a working host.
3. **Process model.** One per-user daemon, auto-started by the CLI (`setsid`, log next to the socket).
   Each session has one actor thread that owns the PTY master, the engine, the revision and the control
   state. Every read or change goes through the actor, so:
   - snapshot plus subscribe is atomic (gap-free attach);
   - `expect_revision` checks cannot race output.
   Fan-out uses a tokio broadcast channel; a lagging subscriber gets `resync` with a snapshot, and never
   applies backpressure to the app.
4. **One protocol, two transports.** `server::serve` takes line-in and line-out channels, and both
   transports feed it:
   - Unix socket: JSON lines;
   - WebSocket: JSON per text frame.
   There is no binary framing in v0. R0 E4 showed agents want rendered text, and renderers get base64
   output. Revisit if browser throughput matters.
5. **Control is an optional lease.**
   - While nobody holds control, anyone may type. This keeps scripting trivial.
   - Holding control restricts input and resize to the holder. `force` takes it; a refused acquire
     notifies the holder (`control_requested`).
   - Disconnecting releases it.
   - `atermon attach` takes control by default, and `--read-only` observes.
6. **Query ownership.**
   - The host's engine answers terminal queries.
   - Renderer clients attach with `strip_queries`, so their terminals (xterm.js, the user's terminal)
     don't answer a second time.
   - The raw stream stays available for recorders.
   - Limit: a query split across two PTY reads is not stripped.
7. **Browser client: vendored xterm.js 6 instead of ghostty-web.**
   - The host is authoritative, so the browser only renders: the snapshot VT, then the stream.
   - xterm.js is MIT, one file, and needs no WASM build.
   - Width disagreements (E2b) affect only display, not the state agents read.
   - Revisit if users hit rendering mismatches.
8. **Network security defaults.**
   - Loopback only. The daemon refuses non-loopback listeners unless started with `--allow-remote`.
     There is no TLS yet; use an SSH tunnel or a proxy.
   - A random 192-bit token is delivered in the URL fragment and checked in `hello`.
   - `Host` and `Origin` are checked; a CSP is set.
   - Admin methods (`web.start`, `daemon.shutdown`) are local-socket only.
9. **Licensing split.**
   - `crates/atermon-protocol` (types and Rust client), `spec/` and `sdk/python` are Apache-2.0.
   - `crates/atermon` (host and CLI) is AGPL-3.0-only.
   - The browser client is part of the host (AGPL). Vendored xterm.js stays MIT.
10. **Readiness stays experimental.** `inspect` (foreground process, termios echo/canonical, quiet
    time) is behind the `experimental.inspect` capability. `wait` offers only observable conditions:
    text, regex, gone, revision, quiet and exit.

## Consequences

- Building needs Zig 0.17 and a Rust toolchain ≥ 1.96. The `alacritty` feature needs neither Zig nor
  C.
- Linux is the tested platform. macOS should work (Unix PTY, `SO_PEERCRED`-equivalent peer checks are
  provided by tokio). Windows (ConPTY, named pipes) is not supported yet.

## Revisit when

- Two clients need different sizes.
- A client needs a binary or compressed stream.
- A remote deployment without a proxy is needed (TLS).
- WebRTC is needed.
