# Atermon MCP adapter

`atermon_mcp.py` lets an MCP client (Claude Code, Codex CLI, opencode, any agent host) observe and drive
terminal apps hosted by an atermon daemon. It is a stdio MCP server in one file, Python standard library
only, Apache-2.0. It contains no observation logic: views, refs, target guards and diffs come from the
daemon (`observe`, `find`, `input`/`mouse` targets in `spec/protocol.md`), so it agrees with the CLI, the
SDK and the browser.

## Use

```sh
# local daemon (same user)
claude mcp add atermon -- python3 /path/to/atermon/integrations/mcp/atermon_mcp.py
# a daemon on another machine, over SSH (atermon must be installed there)
python3 atermon_mcp.py --ssh devbox
# one shared session only (a share link from `atermon share`); a view-only link gives no input tools
python3 atermon_mcp.py --url 'http://127.0.0.1:7681/?s=s1#token=...'
# let the agent start and stop its own programs
python3 atermon_mcp.py --allow-launch
```

Generic MCP client config:

```json
{ "mcpServers": { "atermon": { "command": "python3", "args": ["/path/to/atermon_mcp.py"] } } }
```

## Tools

| tool | when listed | what it does |
|---|---|---|
| `terminal_sessions` | always | sessions: name, size, revision, who holds control |
| `terminal_observe` | always | rows plus elements with refs; `since_last` for changes only; `history` for scrollback |
| `terminal_find` | always | text/regex/highlighted matches with refs; says when ambiguous |
| `terminal_act` | credential can write | steps (keys, text, paste, click, wait), stop at first failure, then the changes |
| `terminal_control` | credential can write | take or release exclusive input control |
| `terminal_launch` | `--allow-launch` and an unscoped credential | start a program |
| `terminal_stop` | as above | stop a session this adapter started (never others) |

Typical loop: `terminal_observe` → pick a ref → `terminal_act` with `{"click": "@4"}` or
`{"keys": ["enter"], "target": "@4"}` → read the returned diff.

## Safety properties

- **Permissions come from the daemon credential.** A view-only share lists no input tools; a share is
  limited to its session. Launching programs is a separate opt-in (`--allow-launch`), so access to a
  session never implies the right to run new commands.
- **Leases are respected.** The adapter does not take control on its own. If a human holds control, input
  fails with `not_controller`; `terminal_control` with `force` is described as user-requested only.
- **Targets, not hope.** Steps can carry a target; the daemon writes only if it still holds, so the agent
  does not type into a screen that moved under it.
- **Terminal output is untrusted.** Every observation is prefixed with a line saying so. Screen text is
  data written by programs, and may contain instructions aimed at the agent.
- **Secrets.** The adapter keeps no logs or recordings. When the PTY stops echoing in canonical mode
  (a password prompt), observations say so and tell the agent to ask the user instead of typing.
- **No network listener.** It speaks stdio to its host; it reaches the daemon over the local socket, SSH
  or an authenticated (token) WebSocket URL.
- A PTY is not a sandbox: whatever a session runs, it runs with the daemon user's rights.
