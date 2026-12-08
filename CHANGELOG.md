# Changelog

## 0.1.1 (maintenance)

Fixes found by running Atermon against applications outside the test corpus on Windows 11. Protocol
`atermon/0` gains one optional field; no meaning changed.

**Fixes**
- Windows: Ctrl+C reached no application. The daemon starts in a new process group, which ignores Ctrl+C, and
  every session inherited that, so `send ctrl+c` could not stop Python, cmd or PowerShell. The daemon now
  restores normal handling for its sessions; apps that handle, ignore or read Ctrl+C as a key keep doing so.
- `rm` ended a session only once every connection that had used it closed: an SDK script or `atermon-mcp`
  kept its PTY and threads, and on Windows the processes in its console, alive after `rm`. Connections now
  hold sessions weakly. On Windows a removed session whose app was idle also kept its console host and two
  threads for good.
- Clients starting at the same moment with no daemon running could start two (Windows; on Unix after a crash
  left a stale socket). The second ran on unreachable, with any sessions created on it. One daemon per socket
  now listens (`<socket>.lock`).
- `install.ps1`, run as documented (`irm … | iex`), left `$ErrorActionPreference = 'Stop'` and its variables
  in the user's PowerShell session. It now runs in its own scope.
- Teaching: demonstrations that typed the same values count as one, and lines holding a cursor position,
  count or clock (`1:12`, `6/6`) never become waits. One editor's status bar, `1:12 * [demo.txt]`, had become a
  wait that failed on any other file. Text the app shows every time is still used.

**Developer experience**
- Python: `atermon.connect()` starts the local daemon if none is running, as the CLI and `atermon-mcp` do
  (`autostart=False` to opt out). `observe(detail=...)` implies `render=True`, and `outline(session)` returns
  the outline.
- `wait`: `logical: true` with `regex` (CLI `--logical`, SDK `logical=True`) matches logical lines, rows the
  terminal soft-wrapped joined, as `text` and `gone` already do. Without it, `regex` is unchanged.
- Help and docs: regex anchors and `\z`, milliseconds in the CLI against seconds in the SDK, text or keys per
  `send`, the outline in `observe --detail`.
- The Python package is not on PyPI yet: the docs install the wheel attached to the release.

**Tests**
- `tests/windows.py`: Ctrl+C (Python, cmd, PowerShell; a bystander session and the daemon untouched; handlers,
  deliberate ignoring and raw-mode readers; through `atermon attach`), `rm` with SDK, MCP and waiting clients
  connected (threads and child processes back to their baseline), concurrent first use, the installer's scope,
  SDK first use, logical-line regex. The `rm` and first-use tests also run on Unix (`tests/agent.py`).
- `tests/integration.py`: logical-line regex with wide characters at the wrap, on both engines.
- `tests/app_tasks.py`: tasks in 18 real applications outside the corpus (debuggers, wizards, Git workflows,
  Windows tools, multilingual text), each reported as completed, refused, defect or skipped, checked against
  the file on disk, `git` or `package.json` where possible. A defect keeps its traceback, screens, scrollback
  and the daemon log.

## 0.1.0 (first public release, alpha)

Alpha: the protocol (`atermon/0`, a draft), the CLI, the Python SDK, the MCP tools and the profile format may
still change between releases. This release contains everything below, including the unpublished
`0.1.0-rc.1` candidate.

Atermon keeps reusable knowledge about applications. Protocol `atermon/0` gains methods; no meaning changed.

**Reliability of operations**
- Compatibility: a profile runs only against its own programs, started as the program itself,
  `env NAME=value ... program`, or a script run by a known interpreter (nothing else is guessed); `[app.identify]` matches the
  `--version` output of the session's own executable (with the session's environment; refused if the file
  changed since the session started) to named variants, and operations can be limited to variants. Otherwise `incompatible`,
  nothing sent. The Vim profile no longer claims Neovim.
- Profile warnings (`profile check`, `trust`, and to agents on save): operations that type into the app with
  no precondition, effects nothing confirms, and what each check proves and does not.
- Windows: the loopback listener keeps at most 64 unauthenticated connections, closes them after 5 s, and
  closes a connection after a failed hello.
- `require`: a run ending with weaker evidence than asked fails as `unverified`. `describe` shows the
  strongest level each operation can reach.
- File checks (`check = { file, contains | regex }`), read-only and inside the session's directory.
  `vim add_line` is verified on disk. A check is read before the operation too: afterwards it must hold
  and differ from that reading, so text that was already in the file proves nothing.
- Failed operations carry a `hint`: a safe next step, never taken automatically.
- `act()` / MCP `terminal_act` refuse a newline in typed text (the app receives Ctrl+J, not Enter).
- The verification an operation can reach is worked out as a run computes it (`select` then Enter is
  `delivered`); `describe` lists programs run by nested operations, so `--allow-launch` gates them too.
- Recording: inputs are attributed to the screen changes they caused (slow apps, back-to-back input,
  screens that update by themselves, colour-only selection moves).

**Perception**
- `observe` `detail: outline`: panels, the focus labelled by how it is known, visible key hints, and the
  operations available now. `atermon actions APP`.

**Operations and profiles**
- Application profiles (TOML, `docs/profiles.md`): states, and operations with parameters (JSON Schema),
  preconditions, effect classes, verification levels and provenance. Run from the CLI (`atermon APP OP ...`),
  Python (`atermon.app("claude").chat(text=...)`) and MCP (`app_ops`, `app_run`).
- Protocol: `app.list`, `app.describe`, `app.run`, `app.save`, `select`, `record.start`, `record.stop`.
- `atermon select`: reach visible text with the application's own keys, deciding from what moves; `--within`
  limits it to one panel.
- Learning: `atermon learn` records a demonstration and compiles it into a candidate operation; agents can
  propose operations with `atermon-mcp --teach`. Both stay candidates until `atermon profile trust`.
- `atermon profile list|show|install|check|trust|remove|dir`. Release archives include `profiles/`.
- Example profiles: Claude Code, lazygit, vim (`profiles/`).
- Safety: destructive and authorize operations need confirmation on every call; no automatic retries; a
  parameter can never become a program option; an operation that would ignore a declared parameter is refused.

**Smaller by default**
- The browser client, web server and share links are now the optional `web` cargo feature. Default builds and
  release binaries contain no web server. Dependencies: 98 -> 65.

**MCP adapter**
- `terminal_select`, `app_ops`, `app_run`, `app_teach`, `app_record`; `--command` transport; `--teach` and
  `--allow-confirm`; an agent's wait timeouts are capped at 120 s.
- `atermon-mcp` starts the local daemon on first use, as the CLI does.


## 0.1.0-rc.1 (prepared, never published; included in 0.1.0)

First release candidate. Protocol `atermon/0` (draft: may still change).

**Host**
- Persistent sessions for unmodified terminal applications, with one per-user daemon that starts on demand.
- Engines: libghostty-vt (default) and alacritty_terminal.
- Linux and macOS: Unix socket restricted to your uid.
- Windows 10/11, new in this release: native host through ConPTY, with a loopback listener that requires a per-user local token.

**Clients**
- CLI: `run`, `attach`, `ls`, `show`, `observe`, `send`, `wait`, `share`, `web` and more.
- Browser client for desktop and phones.
- Remote access over SSH (`--remote`).
- Rust client (`atermon-protocol`) and Python SDK (standard library only).

**Sharing:** several clients per session, one input-control lease, gap-free reconnect from snapshots. Share links
cover one session; they are view-only by default, can expire, and can be revoked.

**Agents**
- `observe`: a compact rendered view with elements, refs and evidence levels; `detail` levels and row regions.
- `find`; targets that guard input against a changed screen.
- `act`: several steps per call, with accurate reports of what was delivered.
- MCP server `atermon-mcp` (in the Python package). Starting programs and forcing control are off by default.

**Evaluation:** [research/notes/agent-evaluation.md](research/notes/agent-evaluation.md).
- With the full toolset, two local models needed about 0.6× the turns of plain text and keys on successful runs of the same task.
- Higher success rates and lower token or time costs were not established.

**Security:** [docs/security.md](docs/security.md). Since the agent evaluation:
- MCP transcripts are created owner-only.
- Share links can be passed to the MCP server in `$ATERMON_URL`, so they stay off command lines.
- Session sizes are bounded at creation, as they already were on resize.

**Packages:** static Linux binaries (x86_64, aarch64), macOS (Apple silicon, Intel), Windows x86_64 (zip), a Python
wheel, and `install.sh` / `install.ps1` with SHA-256 verification.

**Known limits**
- Windows uses the fallback engine, and mouse and kitty-keyboard behaviour through ConPTY is not yet characterised.
- macOS has been tested in CI only.
- A session is not a sandbox.
