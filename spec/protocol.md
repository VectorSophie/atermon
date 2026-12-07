<!-- SPDX-License-Identifier: Apache-2.0 -->
# Atermon protocol `atermon/0`

Status: **draft, unstable**. Implemented by the runtime in `crates/atermon`.

Licensing:
- This specification is Apache-2.0.
- So are the SDKs: the Rust crate `crates/atermon-protocol` (types plus `client.rs`) and the Python
  module `sdk/python/atermon.py`.
- The runtime, including its bundled browser client `crates/atermon/web/app.js`, is AGPL-3.0-only.

## 1. Model

- A **host** runs **sessions**. A session is one application on one pseudo-terminal, plus an
  authoritative terminal **engine** that consumes all of the application's output.
- The host, not any client, answers terminal queries (DA, CPR, XTVERSION, colour queries...). Clients
  therefore never write query replies back.
- **Revision**: a per-session counter. It increases when visible state (cells, cursor, modes, title,
  size) changes. Bursts are coalesced, so a client must not assume consecutive values.
- **Offset**: the number of PTY output bytes the engine has consumed.
- **Controller**: at most one client per session holds input control. While nobody does, any client
  may send input. While someone does, only that client may send input or resize.
- Sessions persist independently of clients. A session ends when its application exits and is
  removed (`session.remove`). Exited sessions stay readable until they are removed.

## 2. Transports and framing

| Transport | Framing | Authentication |
|---|---|---|
| Local socket (Unix domain stream) | one JSON object per `\n`-terminated line | peer uid must equal the host's uid (`SO_PEERCRED`); socket 0600 in a 0700 directory |
| WebSocket (`/ws`) | one JSON object per text frame | `token` in `hello`; `Host` loopback or allow-listed; `Origin` same as `Host` |
| stdio (`atermon bridge`) | as the local socket | relays to the local socket: whoever can run it (e.g. over SSH) is the user |

`atermon bridge` makes any byte pipe a transport. `atermon --remote ssh://host …` and the SDKs run
`ssh -T host atermon bridge`, so remote access reuses SSH authentication and encryption.

The default local socket path is `$ATERMON_SOCKET`, else `$XDG_RUNTIME_DIR/atermon/atermon.sock`,
else `/tmp/atermon-$UID/atermon.sock`.

Network tokens are created over the local socket (`web.start`, `share.create`) and given to browsers in
the URL **fragment**, which browsers do not send to servers or put in `Referer`.

Lines (local socket, bridge) are limited to `ATERMON_MAX_MESSAGE` bytes (4 MiB), WebSocket messages to
1 MiB; a longer message closes the connection.

## 3. Messages

```
request   {"id": 1, "method": "session.list", "params": {...}}
response  {"id": 1, "result": {...}}  |  {"id": 1, "error": {"code": "...", "message": "...", "data": ...}}
event     {"event": "output", "session": "s1", ...}
```

- `id` is a client-chosen unsigned integer echoed in the response.
- Responses to one connection arrive in request order, except `wait`, which completes asynchronously.
- Requests on one connection are executed in order. Two `input` requests sent in sequence reach the
  application in that order.
- The first request must be `hello`. Anything else gets `unauthorized`.

### Error codes

| code | meaning |
|---|---|
| `bad_request` | malformed message or invalid parameters |
| `unauthorized` | no `hello`, wrong token, or method not allowed on this transport |
| `not_found` | unknown session |
| `not_controller` | another client holds input control (`data.controller`) |
| `controlled` | `control.acquire` without `force` while another client holds control (`data.controller`) |
| `stale` | `expect_revision` did not match (`data.revision` is the current one); nothing was written |
| `exited` | the application has exited |
| `timeout` | a `wait` expired (`data`: `revision`, `quiet_ms`, `exited`) |
| `limit` | a resource limit was reached (sessions, network clients, pending waits); see section 6 |
| `unsupported` | not possible in the current state (e.g. mouse while the app has not enabled mouse reporting) |
| `internal` | host failure |

## 4. Methods

`session` parameters accept a session id (`s1`) or its unique name.

| method | params | result |
|---|---|---|
| `hello` | `client?`, `token?` | `protocol`, `server`, `client_id`, `capabilities[]`, `scope` |
| `session.create` | `argv[]`, `name?`, `cwd?`, `env{}`, `cols?`, `rows?` | SessionInfo |
| `session.list` | none | `sessions[]` (SessionInfo) |
| `session.get` | `session` | SessionInfo |
| `session.kill` | `session`, `signal?` (TERM, KILL, HUP, INT, QUIT, TSTP, CONT, USR1, USR2, WINCH) | `{}` |
| `session.remove` | `session` | `{}`. Hangs up a running app (SIGHUP, then SIGKILL after 2 s) |
| `session.resize` | `session`, `cols`, `rows` | `{}` (controller-only when control is held) |
| `screen.get` | `session`, `format` = `text`, `vt` or `both` | Snapshot |
| `session.attach` | `session`, `output` (true), `changes` (false), `strip_queries` (false) | Snapshot (format `both`), then events |
| `session.detach` | `session` | `{}` |
| `input` | `session`, exactly one of `text`, `keys[]`, `paste`, `bytes` (base64); `expect_revision?` | `revision`, `written` |
| `mouse` | `session`, `action` (`press`, `release`, `move`), `button`, `row`, `col`, `mods[]`, `expect_revision?` | `revision`, `written` |
| `control.acquire` | `session`, `force` | `controller` |
| `control.release` | `session`, `force` | `controller` |
| `wait` | `session`, `any[]` (conditions), `timeout_ms` (10000) | `matched` (index), `revision`, `elapsed_ms` |
| `inspect` | `session` | experimental, see section 7 |
| `share.create` | `session`, `write` (false), `ttl_s?` | Share (owner only: `scope.admin`) |
| `share.list` | none | `shares[]` (owner only) |
| `share.revoke` | `id?` or `session?` | `revoked` (count) (owner only) |
| `web.start` | `addr?` (127.0.0.1:7681), `allow_remote`, `allow_hosts[]`, `public_url?` | `url` (with the full-access token), `base` (owner only) |
| `daemon.shutdown` | none | `{}` (owner only) |

**Scope** (in `hello`): `session` (null = all sessions), `write`, `admin`.
- local socket and bridge: `{session: null, write: true, admin: true}` (the owner);
- the full-access web token: `{session: null, write: true, admin: false}`;
- a share token: `{session: "s1", write: <as shared>, admin: false}`.

Sessions outside the scope do not exist for the connection (`not_found`, absent from `session.list`).
Without `write`: no `input`, `mouse`, `control.*` or `session.resize`. A session-scoped (share)
credential also cannot `session.create`, `session.kill` or `session.remove`, and its `force` is ignored:
it can take control only when nobody holds it. Without `admin`: no `share.*`, `web.start`,
`daemon.shutdown`.

**Share**: `id`, `session`, `write`, `expires_unix_ms`, `token`, `url` (null until `web.start` ran).
Revoking a share, its expiry, or removing its session closes the connections that used it.

**SessionInfo**: `id`, `name`, `argv`, `pid`, `cols`, `rows`, `revision`, `controller`, `clients`,
`exited`, `exit_code`, `created_unix_ms`.

**Snapshot**:
- `revision`, `offset`, `cols`, `rows`;
- `cursor{row, col, visible}`, zero-based;
- `modes{alt_screen, bracketed_paste, mouse_tracking, app_cursor}`;
- `title`, `exited`;
- `text[]`: one string per visible row, trailing blanks trimmed, wide-char spacers removed;
- `vt`: a byte sequence that recreates the visible screen, cursor and modes on a blank terminal of the
  same size.

### Input encoding

- `text`: UTF-8, written as-is. No newline is added; use `\r` for Enter.
- `keys`: names encoded by the host for the application's *current* keyboard state, e.g. cursor-key
  application mode, or the kitty keyboard protocol where the engine supports it.
  - Names: `enter`, `tab`, `esc`, `backspace`, `space`, `up`, `down`, `left`, `right`, `home`, `end`,
    `pageup`, `pagedown`, `insert`, `delete`, `f1`–`f12`, or a single character.
  - Modifiers prefix the name: `ctrl+`, `alt+`, `shift+`, for example `ctrl+c`, `alt+x`, `shift+tab`,
    `ctrl+right`, `ctrl++`.
- `paste`: wrapped in bracketed-paste markers when the application enabled them. Embedded end markers
  are removed. Without bracketed paste, `\n` is sent as `\r`.
- `bytes`: raw, base64. This is what renderers (a local terminal, xterm.js) forward.

**Guarded input.** With `expect_revision`, the host checks the revision and writes the input atomically
with respect to output processing. If the screen changed, nothing is written and the result is
`stale`. Use it to avoid acting on a screen that changed after you read it.

R0 E5 measured the effect:
- naive input was right in 5 of 20 trials and guarded input in 20 of 20, with 0 accepted-but-wrong;
- under continuous redraw, guarded input can starve.

A successful `input` means the bytes were written to the PTY. It does **not** mean the application
read or acted on them; see `inspect` and section 7.

### Wait conditions

Each condition in `any` sets exactly one field:
- `text`: the visible screen contains this;
- `regex`: the visible rows, joined by `\n`, match this. Use `(?m)` for line anchors;
- `gone`: the text is absent;
- `revision_gt`;
- `quiet_ms`: no output for this long;
- `exit: true`.

The wait completes with the index of the first condition that holds. It fails with `exited` if the app
exits and no `exit` condition was given, and with `timeout` when `timeout_ms` expires.

Screen conditions observe rendered state, which includes echoed input. Prefer markers that cannot
appear in the echoed command line (R0 E7).

## 5. Events

Events are sent only for sessions the connection is attached to.

| event | fields |
|---|---|
| `output` | `session`, `offset`, `data` (base64 PTY bytes; queries removed if `strip_queries`) |
| `changed` | `session`, `revision` (only with `changes: true`; coalesced) |
| `resync` | `session`, `snapshot` (Snapshot, format `both`) |
| `control` | `session`, `controller` |
| `control_requested` | `session`, `by` |
| `resized` | `session`, `cols`, `rows` |
| `exited` | `session`, `exit_code`, `signal` |

**Attach is gap-free.**
- The attach snapshot and the subscription are taken atomically: the first `output` event has
  `offset == snapshot.offset`.
- No event for the session is sent before the attach response.
- A renderer resets, writes `snapshot.vt`, and then appends each `output`.

**Slow clients.**
- A client that falls behind the host's buffer gets a `resync` with a fresh snapshot instead of a gap,
  and must replace its state with it.
- A slow client never slows the application or other clients.

Reconnecting is a new `session.attach`: state comes from the snapshot, not from replaying a byte tail,
which R0 E6 showed is wrong in 15 of 18 cases at 1 KiB.

## 6. Security properties (v0)

Design rule: sharing one application must not grant the user's shell. Use `share.create`, not the
full-access token, to let someone else in.

- **Local socket:** limited to the same uid. Holding the socket means full control of the user's
  sessions, the same trust as their shell.
- **The full-access web token is equivalent to a shell.** Whoever holds it can launch any command as the
  user (`session.create`) and type into every session. Treat it like an SSH key; to let someone else in,
  share a single session instead.
- **Shares** are limited to one session, view-only by default, optionally time-limited, and revocable;
  revocation disconnects live viewers. A write share into a shell is still a shell.
- **Network:**
  - loopback-only by default, and the host refuses non-loopback listeners unless explicitly allowed;
  - there is no TLS in v0. Expose remotely only through an SSH tunnel or a TLS-terminating proxy;
  - the token is required, and is compared in constant time;
  - `Host` and `Origin` are checked to block cross-site pages and DNS rebinding;
  - `allow_hosts` admits extra `Host` names, e.g. a TLS proxy such as `tailscale serve` (`public_url`);
  - owner-only methods are not available over the network.
- **Limits** (environment of the daemon): `ATERMON_MAX_SESSIONS` (64), `ATERMON_MAX_NETWORK_CLIENTS`
  (64, HTTP 503 beyond), `ATERMON_MAX_WAITS` per connection (64), `ATERMON_MAX_MESSAGE` (4 MiB).
- **No isolation:** a session runs with the user's privileges. A PTY is not a sandbox.

## 7. Experimental: `inspect`

Capability `experimental.inspect`. It returns kernel hints:
- `foreground_pid` and `foreground_command` (`tcgetpgrp`);
- `echo` and `canonical` (termios);
- `quiet_ms`.

They are **hints, not readiness**. R0 E3 found the best kernel heuristic correct in 19 of 21 cases.
Certainty needs application cooperation (OSC 133) and is out of scope for v0.

## 8. Versioning

`hello.result.protocol` names the version. Within `atermon/0`, the host may add methods, fields,
events and capabilities, and clients must ignore what they don't know. Removing or changing the meaning
of something requires a new protocol version.

## 9. Not in v0

These are deliberately left out, to add when needed:
- binary framing and compression;
- multiple screens per client;
- TLS;
- WebRTC (SSH, `tailscale serve` and TLS proxies cover remote access without signalling servers; see ADR 0008);
- OSC 133 prompt marks;
- scrollback reads;
- recording and replay;
- Windows ConPTY.
