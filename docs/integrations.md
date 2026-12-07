# Atermon MCP adapter

`atermon-mcp` lets an MCP client (Claude Code, Codex CLI, opencode, any agent host) observe and drive
terminal apps hosted by an atermon daemon. It is a stdio MCP server in one file, Python standard library
only, Apache-2.0. It contains no observation logic: views, refs, target guards and diffs come from the
daemon (`observe`, `find`, `input`/`mouse` targets in `spec/protocol.md`), so it agrees with the CLI, the
SDK and the browser.

## Use

```sh
# local daemon (same user)
pipx install ./sdk/python            # from a checkout, or the .whl from a release
claude mcp add atermon -- atermon-mcp
# without installing: python3 /path/to/atermon/sdk/python/atermon_mcp.py (the old integrations/mcp path still works)
# a daemon on another machine, over SSH (atermon must be installed there)
atermon-mcp --ssh devbox
# one shared session only (a share link from `atermon share`); a view-only link gives no input tools.
# Pass it in the environment: command lines are visible to other local users.
ATERMON_URL='http://127.0.0.1:7681/?s=s1#token=...' atermon-mcp
# let the agent start and stop its own programs
atermon-mcp --allow-launch
# offer `force` on terminal_control (off by default: it takes control from whoever holds it, often a human)
atermon-mcp --allow-force
# record every tool call and result as JSONL, for review (opt-in, created owner-only; holds screen content
# and anything the agent typed)
atermon-mcp --transcript calls.jsonl
```

Generic MCP client config:

```json
{ "mcpServers": { "atermon": { "command": "atermon-mcp", "args": [] } } }
```

## Tools

| tool | when listed | what it does |
|---|---|---|
| `terminal_sessions` | always | sessions: name, size, revision, who holds control |
| `terminal_observe` | always | rows plus elements with refs; `since_last` for changes only; `history` for scrollback; `detail` (brief, normal, full) and `rows` to inspect a region |
| `terminal_find` | always | text/regex/highlighted matches with refs; says when ambiguous |
| `terminal_act` | credential can write | steps (keys, text, paste, click, wait), stop at first failure, then the changes |
| `terminal_control` | credential can write | take or release exclusive input control |
| `terminal_launch` | `--allow-launch` and an unscoped credential | start a program |
| `terminal_stop` | as above | stop a session this adapter started (never others) |

Typical loop: `terminal_observe` → pick a ref → `terminal_act` with `{"click": "@4"}` or
`{"keys": ["enter"], "target": "@4"}` → read the returned diff.

`terminal_act` reports *delivery*, not success: "delivered 2/2 steps to the terminal (targets matched
when sent)". A target guard proves only that the cells still read as expected when the bytes were
written. Whether the application did what the agent meant is visible only in the screen changes that
follow, which the result includes ("no visible change on screen" when there are none). A failed step
says which step was not sent, sets `isError`, and adds a `next:` hint (stale, ambiguous, not_found,
not_controller, controlled, exited, unknown key). Unknown step fields are refused, not ignored.

A step may combine a click, input (keys, text or paste) and a wait; they run in that order, and none is dropped.
If a step's input went out and its wait then failed, the result says "step k's keys WAS sent, then the step
failed", so the agent does not resend. Clicks in one call are at least 200 ms apart, because ncurses apps read
faster clicks as a double click. Arguments that don't fit the schema come back as a tool error (`bad_arguments`)
that the model can correct, not as a protocol error.

## Safety properties

- **Permissions come from the daemon credential.** A view-only share lists no input tools; a share is
  limited to its session. Launching programs is a separate opt-in (`--allow-launch`), so access to a
  session never implies the right to run new commands.
- **Leases are respected.** The adapter does not take control on its own. If a human holds control, input
  fails with `not_controller`, and the hint says to wait or ask the user. `force` is not offered unless the
  adapter runs with `--allow-force`: in the R4 demo an agent forced control away from a human when it was.
- **Targets, not hope.** Steps can carry a target; the daemon writes only if it still holds, so the agent
  does not type into a screen that moved under it.
- **Terminal output is untrusted.** Every observation is prefixed with a line saying so. Screen text is
  data written by programs, and may contain instructions aimed at the agent.
- **Secrets.** The adapter keeps no logs or recordings unless `--transcript` is given. When the PTY stops echoing in canonical mode
  (a password prompt), observations say so and tell the agent to ask the user instead of typing.
- **No network listener.** It speaks stdio to its host; it reaches the daemon over the local socket, SSH
  or an authenticated (token) WebSocket URL.
- A PTY is not a sandbox: whatever a session runs, it runs with the daemon user's rights.
