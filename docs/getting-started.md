# Getting started

Atermon runs terminal applications in persistent sessions, shows what is on their screens, and runs
reusable operations on them, from the CLI, Python or an MCP client. The applications are not modified.

## Install

Linux (x86_64, aarch64; static binary, no dependencies) and macOS:

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh
```

The script installs `~/.local/bin/atermon` after checking the release's SHA-256 sum. It installs the release it
came from (`ATERMON_VERSION=TAG` picks another, `ATERMON_BIN_DIR` changes the directory). Or download a
tarball from the releases page: it contains the binary, the licences and `THIRD_PARTY_LICENSES.txt`.

Windows 10/11 (x86_64), in PowerShell:

```powershell
irm https://github.com/VectorSophie/atermon/releases/latest/download/install.ps1 | iex
```

This installs `%LOCALAPPDATA%\atermon\bin\atermon.exe` after checking the SHA-256 sum. The Windows build hosts
console applications natively through ConPTY. It uses the fallback engine; see [platforms](platforms.md).
Signals other than TERM/KILL do not exist there.

Python SDK and MCP server (command `atermon-mcp`; module `atermon`): the wheel attached to each release. It is
not on PyPI yet. `pipx install https://github.com/VectorSophie/atermon/releases/download/v0.1.1/atermon-0.1.1-py3-none-any.whl`,
or `pip install` the same URL; `pipx install ./sdk/python` from a checkout. Example profiles are in the archive's `profiles/`:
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
