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
| Local loopback (Windows) | as the local socket, over TCP to `127.0.0.1` | `token` in `hello` must be the host's local token, read from the endpoint file |
| stdio (`atermon bridge`) | as the local socket | relays to the local socket: whoever can run it (e.g. over SSH) is the user |

`atermon bridge` makes any byte pipe a transport. `atermon --remote ssh://host …` and the SDKs run
`ssh -T host atermon bridge`, so remote access reuses SSH authentication and encryption.

The default local socket path is `$ATERMON_SOCKET`, else `$XDG_RUNTIME_DIR/atermon/atermon.sock`,
else `/tmp/atermon-$UID/atermon.sock`.

Windows has no Unix socket with peer credentials. There the same path setting names an **endpoint file**
(default `%LOCALAPPDATA%\atermon\endpoint`): the first line is `127.0.0.1:PORT`, the second the local token.
The file is readable only by the user, through the profile directory's ACL. The local token is separate from the
web token: it is accepted only on the loopback listener, and the web token is not accepted there.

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
| `not_found` | unknown session, unknown ref, or a `{find}` target that is not on the screen |
| `not_controller` | another client holds input control (`data.controller`) |
| `controlled` | `control.acquire` without `force` while another client holds control (`data.controller`) |
| `stale` | `expect_revision` did not match (`data.revision` is the current one), or a `target` no longer holds (`data`: `revision`, `found`, `text_now_at[]`); nothing was written |
| `ambiguous` | a `{find}` target matched more than once (`data.matches[]`); nothing was written |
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
| `input` | `session`, exactly one of `text`, `keys[]`, `paste`, `bytes` (base64); `expect_revision?`, `target?` | `revision`, `written` |
| `mouse` | `session`, `action` (`press`, `release`, `move`, `click`), `button`, `row` and `col` or `target`, `mods[]`, `expect_revision?` | `revision`, `written` |
| `observe` | `session`, `since_last` (false), `spans` (false), `history?`, `render` (false), `detail?`, `rows?` | Observation (section 4a) |
| `find` | `session`, exactly one of `text`, `regex`, `highlighted: true` | `revision`, `matches[]` (Elements with refs), `ambiguous` |
| `control.acquire` | `session`, `force` | `controller` |
| `control.release` | `session`, `force` | `controller` |
| `wait` | `session`, `any[]` (conditions), `timeout_ms` (10000) | `matched` (index), `revision`, `elapsed_ms` |
| `inspect` | `session` | experimental, see section 7 |
| `select` | `session`, `target`, `nth?`, `within?`, `next?`, `prev?`, `max_keys` (40, at most 200) | SelectResult (section 4b) |
| `app.list` | `session?` | `apps[]`: `name`, `description`, `trusted`, `ops[]`, `matches_session` |
| `app.describe` | `app`, `session?`, `candidate` (false) | Profile description with JSON Schemas and availability (section 4b) |
| `app.run` | `session`, `app`, `op`, `args{}`, `confirm` (false), `candidate` (false), `require?`, `assume_compatible` (false) | OpResult (section 4b) |
| `app.save` | `app`, `toml`, `merge` (false) | `saved`, `trusted` (false), `ops[]`, `changed[]`, `note` (owner only) |
| `record.start` | `session` | `recording`, `volatile_rows[]` (owner only) |
| `record.stop` | `session`, `app?`, `op?`, `params{}`, `description?`, `effect?` | `steps[]`, `inputs[]`; with `app` and `op`: `op_toml`, `demonstrations`, `notes[]`, `inputs[]`, `saved` (owner only) |
| `share.create` | `session`, `write` (false), `ttl_s?` | Share (owner only: `scope.admin`). `share.*` and `web.start` exist only in builds with the `web` feature (capability `share`) |
| `share.list` | none | `shares[]` (owner only) |
| `share.revoke` | `id?` or `session?` | `revoked` (count) (owner only) |
| `web.start` | `addr?` (127.0.0.1:7681), `allow_remote`, `allow_hosts[]`, `public_url?` | `url` (with the full-access token), `base` (owner only) |
| `daemon.shutdown` | none | `{}` (owner only) |

**Scope** (in `hello`): `session` (null = all sessions), `write`, `admin`.
- local socket, Windows loopback with the local token, and bridge: `{session: null, write: true, admin: true}` (the owner);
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

Measured (research/experiments/e5-revision-input):
- naive input was right in 5 of 20 trials and guarded input in 20 of 20, with 0 accepted-but-wrong;
- under continuous redraw, guarded input can starve.

A successful `input` means the bytes were written to the PTY. It does **not** mean the application
read or acted on them; see `inspect` and section 7.

### Wait conditions

Each condition in `any` sets exactly one of these fields (`logical` only modifies `regex`):
- `text`: the visible screen contains this, within a row or across rows the terminal soft-wrapped
  (one logical line);
- `regex`: the visible rows, joined by `\n`, match this (trailing empty rows included). Use `(?m)` for line
  anchors and `\z` for the end of the text. With `logical: true` (allowed only with `regex`; since 0.1.1) it
  matches logical lines instead: rows the terminal soft-wrapped are joined without `\n`, as for `text`;
- `gone`: the text is absent (in rows and in soft-wrapped lines);
- `revision_gt`;
- `quiet_ms`: no output for this long;
- `exit: true`.

The wait completes with the index of the first condition that holds. It fails with `exited` if the app
exits and no `exit` condition was given, and with `timeout` when `timeout_ms` expires.

Screen conditions observe rendered state, which includes echoed input. Prefer markers that cannot
appear in the echoed command line (research/experiments/e7-competitors).

## 4a. Observation, refs and targets

Capabilities: `observe`, `find`, `input.target`, `mouse.click`.

`observe` returns another representation of the same state as `screen.get`, computed by the host so
every client gets the same answer. **Observation**:
- `session`, `revision`, `cols`, `rows`, `cursor`, `cursor_style?` (block, bar, underline,
  block_hollow), `modes`, `title`, `exited`, `engine`;
- `cursor_word?`: the run of non-blank cells under a visible cursor (`physical`: cell contents only,
  no claim that the app treats it as a word or a selection);
- `hidden_input?`: the PTY has echo off in canonical mode, which is typical of a password prompt
  (kernel termios; absent when unknown);
- `text[]`: every row, as in a Snapshot;
- `elements[]`: see below;
- `spans?` (`spans: true`): `styles[]` (index 0 is the default style) and `rows[][]` of
  `[col, style index, text]` runs, up to each row's last non-blank cell. Style fields: `fg`, `bg`,
  `underline_color` (palette index as a decimal string, or `#rrggbb`; absent is the terminal default),
  `bold`, `dim`, `italic`, `underline` (single, double, curly, dotted, dashed), `strike`, `overline`,
  `inverse`, `invisible`, `blink`, `link` (OSC 8 URI). Fields an engine cannot report are absent;
- `history?` (`history: N`): up to N scrollback lines above the screen, oldest first;
- `view?` (`render: true`): the observation as compact text for language models. Both
  optional and affecting only `view`:
  - `detail`: `brief` (rows only; a full screen without row numbers; no elements), `normal`
    (rows plus elements), `full` (normal plus each row's styled runs), `outline` (panels nested by
    containment with their lines, cropped to the panel; repeated lines counted; long lists shortened around
    the highlight; the focus labelled `focus (seen moving with navigation keys)` only when its style is the
    one `select` saw move in this session, otherwise `highlighted`; text outside panels; visible key hints,
    marked as not verified; then the matching installed profile's states and available operations).
    Absent: `brief` for a normal-screen session with no elements, otherwise `normal`. Any other value is
    `bad_request`.
  - `rows: [top, bottom]` (inclusive, zero-based): the view shows only those rows and the elements in
    them, and says so. The structured fields are unaffected.
  - With `since_last`, the view's header states that rows it does not list are unchanged;
- `since_last: true`: compared with this connection's previous `observe` of the session, `text` is
  replaced by `base_revision` and `changes[]` (`row`, `text`), and `elements` lists only new ones. If
  the size changed, or there is no previous observation, the reply is complete.
- `removed[]`: refs from the previous observation that no longer match.

**Element**: `ref`, `kind`, `row`, `col`, `width` (cells), `height?`, `text`, `evidence`, and
`bg?`, `key?`, `checked?`, `uri?` where they apply.

| kind | meaning | evidence |
|---|---|---|
| `highlight` | a run whose effective background (inverse resolved) differs from its surroundings: the screen's dominant background, or the region it sits in. Often the selected item; this is not claimed | `derived` (`heuristic` when the cursor cell was counted in, see below) |
| `region` | 3+ rows of one non-dominant background (panel, dialog). Bounds are the column band most rows share | `derived` |
| `bar` | a row with 4+ highlights of one background (function-key bars, tab strips) | `derived` |
| `box` | a rectangle drawn with box glyphs; `text` is the title in its top border | `derived` |
| `key` | a key hint such as `F1Help`, `^X Exit`, `ctrl+p commands`, `<enter> select`; `key` and label `text` | `heuristic` |
| `checkbox`, `radio` | `[x]`, `[ ]`, `(*)`, `( )`, ☐ ☑ ◯ ◉ with a label; `checked` | `heuristic` |
| `prompt` | a row the shell marked as a prompt with OSC 133 (ghostty only) | `app` |
| `link` | cells carrying the same OSC 8 hyperlink; `uri` | `app` |
| `match` | a `find` result | `physical` |

Evidence levels: `physical` (cells as they are), `derived` (deterministic from cells), `heuristic` (a
pattern that usually means this), `app` (the application declared it). Hosts never report an inferred
property as `physical` or `app`. A visible cursor cell next to a highlight, in the screen's dominant
colour, is counted in it (terminals draw the cursor there; nvim leaves it out of a visual selection).

**Refs** (`@N`) are scoped to one connection and one session. An element keeps its ref while its kind,
bounds and text are unchanged; `observe` replaces the ref set except `find` matches, which stay until
used or replaced. Another client, or the same client after reconnecting, observes again.

**Targets.** `input` and `mouse` accept `target`, checked atomically with the write:
- a ref: the cells it covered must read exactly as they did, with the same background for
  highlights;
- `{row, col, text, width?, bg?}`: `text` must start at `row`,`col` (or fill exactly `width` cells),
  with effective background `bg` if given;
- `{find, nth?}`: a live locator, resolved at action time; it must occur exactly once (`ambiguous`
  otherwise) unless `nth` picks one.

A target that no longer holds is `stale` with `data.found` (what is there now) and `data.text_now_at`
(where the expected text is now). The host never retargets on its own. Unlike `expect_revision`, a
target constrains only its own cells, so it works while other parts of the screen keep changing (a
clock, htop's meters). `mouse` without `row`/`col` uses the target's first cell; `action: click`
sends press and release in one write.

## 4b. Application operations

An application **profile** (TOML; format in `docs/profiles.md`) names an app's **states** (text or regex
conditions on the screen) and **operations**: parameterised steps (`keys`, `text`, `paste`, `click`, `select`,
`wait`, `expect`, `read`, `exec`, `check`, `op`). Profiles are read from the user's profile directory only.
Terminal output never becomes a profile: `app.save` and `record.stop` write *candidates*, which `app.run`
uses only with `candidate: true`; a person promotes a candidate (`atermon profile trust`).

`app.describe` result: `app`, `description`, `trusted`, `programs[]`, `provenance[]`, `limitations[]`,
`tools[]`, `tested_with[]`, `identify?`, `states`, `states_now[]` (with `session`), `ops[]` of `name`, `description`,
`effect`, `params` (JSON Schema), `positional[]`, `requires[]`, `forbids[]`, `variants[]`, `verifies`, `confirm` (bool), `commands`
(bool: runs programs), `via`, `status`, `evidence[]`, `available` (null without `session`), `why[]`.

**Compatibility.** `app.run` first checks that the session runs the application the profile describes:
its program (argv[0], or argv[1] after an interpreter) must be one of the profile's `programs`; if the
profile declares `app.identify`, the program is run again with `identify.args` (default `--version`, no
shell, 3 s, owner only, cached per session) and its output must match one of the named variants; an
operation that lists `variants` runs only on those. Otherwise the result is `incompatible` and nothing is
sent. `assume_compatible: true` skips the check, and the result's `compatibility` says so.

`app.run` then checks before sending anything: the operation exists, `args` match the schema (types, enums,
patterns, `max_len`; no control characters unless `multiline`), `requires`/`forbids` states hold. Effects are
ordered `read < navigate < input < change < submit < destructive < authorize`; `destructive` and `authorize`
need `confirm: true` on every call (`unauthorized` otherwise). An `op` step may not call a stronger operation.
`exec` and `check` run a program from `app.tools` (or the app's own command) without a shell, in the session's
working directory, owner only; an argument may not start with `-` unless its template does.
A `check` (a program, or `file` with `contains`/`regex`) is read once before the operation's first step and
must then hold **and differ from that reading**: a file must match more times than before, a program's
output must have changed. A condition that was already true is `check_failed` ("already true before the
operation"), never `external`. A `file` must stay inside the session's directory, symlinks included.

**OpResult**: `app`, `op`, `ok`, `verification`, `compatibility` (how the session was matched), `steps[]` (`step`, `action`, `detail`, `ok`, `skipped`),
`returns{}` (from `read`/`exec` steps), `error?`, `states[]` (after), `revision`. A failed operation is a
result with `ok: false`, not a protocol error. `error`: `step`, `code`, `message`, `delivered` (whether input
had reached the app). **Nothing is retried**: after `delivered: true` the outcome is unknown until observed.

| `verification` | meaning |
|---|---|
| `none` | nothing sent and nothing checked (reads) |
| `delivered` | input was written; no change was checked |
| `observed` | the screen changed as a step expected (`wait`, `select`) |
| `state` | the profile's `verify` condition held afterwards |
| `external` | a `check` program confirmed the effect outside the terminal (a file, `git`) |

`require` (one of the levels above) makes a weaker outcome a failure: `ok: false`, `error.code`
`unverified`, with the level reached. `app.describe` reports per operation the strongest level it can reach
(`verifies`).

| `error.code` | meaning |
|---|---|
| `incompatible` | the session's program is not the profile's, or not an identified variant the operation supports; nothing was sent |
| `precondition` | a required state does not hold, or a forbidden one does; nothing was sent |
| `unverified` | the run ended with weaker evidence than `require` asked for (input may have been delivered) |
| `bad_args` | an argument failed validation (or would become a program option) |
| `timeout` | a `wait` did not hold in time |
| `ambiguous`, `no_progress`, `target_lost` | `select` could not establish the focus (below) |
| `check_failed`, `command_failed` | a `check` program did not confirm, or an `exec` program failed |
| `refused`, `not_found`, `bad_profile` | the profile cannot run this (nesting, missing op, invalid pattern) |

**`select`** moves the application's own focus onto visible text with its navigation keys (default
`down`/`up`) and decides from what moves: after each key it waits for a new revision and a short quiet, and
compares the focus candidates (highlights, rows led by a pointer glyph). The candidate that moves is the
focus; its style is remembered for the session. It reverses on overshoot (at most twice), stops on
`no_progress` (nothing moved), `target_lost`, `ambiguous` (the text is visible several times: use `nth` or
`within`, the title of the box to look in), or after `max_keys`. It never presses Enter. **SelectResult**:
`ok`, `keys_sent`, `focus?` (Element), `evidence` (`observed` when the focus was seen to move onto the
target, `derived` when it was already there), `observed[]` (facts such as `down: focus moves down`),
`error?`, `revision`.

**Recording**: `record.start` first watches the screen for 300 ms with no input; rows that change then
(clocks, counters) are `volatile_rows`. It then records every client's input with the screen it was sent on.
Before keeping the next input, the host waits (at most 500 ms) for a non-volatile row to change, comparing
whole frames only (30 ms quiet), then for 60 ms of quiet. Each entry of `inputs[]` says `changed stable rows
after this input` or `no change in stable rows within 500 ms`: timing evidence, not proof that the input
caused the change. `record.stop` returns the steps and, given `app` and `op`, compiles them (with earlier demonstrations of
the same operation) into a candidate. Text that differs between demonstrations, or that equals a value
named in `params`, becomes a parameter; navigation that ended on a named value becomes `select`. A
parameter no step uses is an error (the operation would ignore it).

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
which the reconnect experiment (research/results/e4-e6) showed is wrong in 15 of 18 cases at 1 KiB.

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

They are **hints, not readiness**. The readiness experiment (research/experiments/e3-input-wait) found the best kernel heuristic correct in 19 of 21 cases.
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
- recording and replay;
- exit status of shell commands (OSC 133 `D`): ghostty parses it but libghostty-vt does not expose it;
- Windows ConPTY.
