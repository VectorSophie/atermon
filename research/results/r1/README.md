# R1 results (2026-12-04, lab host, `atermon-dev:r1`)

## Labels

| label | meaning |
|---|---|
| **tested** | ran in the lab and the outputs are in this directory |
| **verified in source** | read, not run |
| **not tested** | neither |

## Protocol behaviour: `tests/integration.py` (tested, 10/10 on ghostty; 9/9 on alacritty before the attach test existed)

- The daemon auto-starts. CLI `run`, `send`, `wait`, `show`, `ls` and `rm` work, and a session starts in the caller's directory, with `PWD` set.
- **Multiple clients:**
  - B's input reaches A's output stream;
  - a control lease blocks other writers (`not_controller`);
  - a refused acquire notifies the holder (`control_requested`);
  - `force` takes control;
  - disconnecting releases it.
- **Guarded input:** a stale `expect_revision` is rejected and nothing is written.
- **Reconnect:** a late client gets the alt-screen and text state of a running vim from the snapshot.
- **WebSocket:**
  - methods are refused before `hello`;
  - a wrong token is refused;
  - `web.start` is refused over the network;
  - attach, input, wait and output events all work;
  - a foreign `Origin` or `Host` gets 403;
  - a CSP header is set.
- **`atermon attach`, run inside another session (a real PTY):**
  - it takes control and paints the snapshot;
  - typing reaches the target;
  - Ctrl-] detaches with exit 0 and releases control, and the target keeps running.
- **Slow consumer:** a client that never reads gets `resync`, and the session and other clients carry on (`seq 1 300000`).
- **Shutdown:** stops the daemon and removes the socket.

## Real apps: `tests/compat.py` (tested; `r1-compat-{ghostty,alacritty}.{json,txt}`)

| engine | interaction ok | exact reconnect |
|---|---|---|
| ghostty (libghostty-vt vt-1.0.2) | 31/31 | 31/31 |
| alacritty_terminal 0.26 | 31/31 | 31/31 |

Apps by category:
- **Shells:** bash, zsh, fish, dash.
- **REPLs:** python3, node, sqlite3.
- **Editors:** vim, nvim, nano, helix, emacs. Each saves a file and the file's contents are checked.
- **Monitors:** htop, top, btop, watch.
- **File managers:** mc, ranger, nnn.
- **CLIs:** less, bat, fzf, dialog, whiptail, tig, lazygit.
- **Multiplexer:** tmux.
- **Coding agents (first screen only):** codex, opencode, gemini, claude.

What "exact reconnect" checks:
- The VT from the attach snapshot is replayed into a fresh session of the same size.
- Visible text, cursor position and alt-screen must all equal the original.
- The replay runs in the same engine, so this is round-trip self-consistency. It is not agreement between engines, and colours/attributes are not compared.

Limits of this run:
- One interaction script per app.
- Coding agents were only taken to their first screen (sign-in or welcome): no login, no API calls.
- Mouse input was tested in unit tests (SGR encoding) and htop reported mouse tracking on, but no click was sent to a real app.
- There were no long-running soak tests.

## Throughput (tested, `r1-flood-*.txt`)

`seq 1 300000` (about 2 MB) through bash, with one client attached that never reads:
- about 0.12–0.15 s on both engines (13–16 MB/s);
- bash and the PTY are the bottleneck, not the engine. R0 E2 measured the engines on their own (ghostty 178 MB/s).

Debug builds before the profile override: `seq 20000` took 31 s. libghostty's Zig code had been compiled in Debug mode; see the R1 gotchas in `CLAUDE.md`.

## Browser client (partly tested)

- **Tested through an SSH tunnel to the lab loopback:**
  - the page, `app.js`, `xterm.js` and `xterm.css` are served with CSP, `nosniff` and `no-referrer`;
  - a foreign Origin gets 403;
  - `node --check app.js` passes;
  - the page's protocol calls (hello with token, list, attach with `strip_queries`, input, wait) match the node WebSocket test above.
- **Not tested:** rendering in a real browser. The Chrome extension was not connected during this session.
