# Getting started

Atermon runs terminal applications in persistent sessions, shows what is on their screens, and runs
reusable operations on them, from the CLI, Python or an MCP client. The applications are not modified.

## Install

Linux (x86_64, aarch64; static binary, no dependencies) and macOS:

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/download/v0.2.0-rc.1/install.sh | sh
```

The script installs `~/.local/bin/atermon` after checking the release's SHA-256 sum. It installs the release it
came from (`ATERMON_VERSION=TAG` picks another, `ATERMON_BIN_DIR` changes the directory). `v0.2.0-rc.1` is a release
candidate and there is no stable release yet, so `releases/latest/...` URLs do not work until there is. Or download a
tarball from the releases page: it contains the binary, the licences and `THIRD_PARTY_LICENSES.txt`.

Windows 10/11 (x86_64), in PowerShell:

```powershell
irm https://github.com/VectorSophie/atermon/releases/download/v0.2.0-rc.1/install.ps1 | iex
```

This installs `%LOCALAPPDATA%\atermon\bin\atermon.exe` after checking the SHA-256 sum. The Windows build hosts
console applications natively through ConPTY. It uses the fallback engine; see [platforms](platforms.md).
Signals other than TERM/KILL do not exist there.

Python SDK and MCP server: download `atermon-0.2.0rc1-py3-none-any.whl` from the release and
`pipx install ./atermon-0.2.0rc1-py3-none-any.whl` (commands `atermon-mcp`; module `atermon`), or
`pipx install ./sdk/python` from a checkout. Example profiles are in the archive's `profiles/`:
`atermon profile install profiles/vim.toml`, then `atermon profile trust vim --yes`.

### From source

Rust 1.96+ and Zig 0.17 (for libghostty-vt), then `cargo install --path crates/atermon`.
Without Zig: `cargo install --path crates/atermon --no-default-features --features alacritty`
(fallback engine; see [platforms](platforms.md)).

## Run something and come back to it

```sh
atermon run -- htop            # launch and attach; Ctrl-] detaches, htop keeps running
atermon run -n notes -- vim todo.txt
atermon ls                     # sessions, size, revision, attached clients
atermon attach htop            # back in, from any terminal
atermon rm htop                # end it
```

There is no setup step: the first command starts a per-user daemon in the background
(`atermon shutdown` stops it and all sessions).

## Next

- Teach an operation by doing it once: [`examples/teach.sh`](../examples/teach.sh) and [teaching](teaching.md).
- Script sessions, use them remotely, let agents in: [usage](usage.md).
- See what Atermon reads from a screen: [observation](observation.md).
