# Changelog

## 0.1.0-rc.1 (unreleased)

First public release candidate. Protocol `atermon/0` (draft: may still change).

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

**Evaluation:** [docs/research/agent-evaluation.md](docs/research/agent-evaluation.md).
- With the full toolset, two local models needed about 0.6× the turns of plain text and keys on successful runs of the same task.
- Higher success rates and lower token or time costs were not established.

**Security:** [docs/security.md](docs/security.md). Since R4:
- MCP transcripts are created owner-only.
- Share links can be passed to the MCP server in `$ATERMON_URL`, so they stay off command lines.
- Session sizes are bounded at creation, as they already were on resize.

**Packages:** static Linux binaries (x86_64, aarch64), macOS (Apple silicon, Intel), Windows x86_64 (zip), a Python
wheel, and `install.sh` / `install.ps1` with SHA-256 verification.

**Known limits**
- Windows uses the fallback engine, and mouse and kitty-keyboard behaviour through ConPTY is not yet characterised.
- macOS has been tested in CI only.
- A session is not a sandbox.
