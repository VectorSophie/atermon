# Using atermon

atermon keeps terminal applications running in persistent sessions and lets terminals, browsers and
programs use them at the same time, through one protocol. The applications are not modified.

## Install

Linux (x86_64, aarch64; static binary, no dependencies) and macOS:

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh
```

The script installs `~/.local/bin/atermon` after checking the release's SHA-256 sum
(`ATERMON_VERSION=v0.2.0` pins a version, `ATERMON_BIN_DIR` changes the directory). Or download a
tarball from the releases page: it contains the binary, the licences and `THIRD_PARTY_LICENSES.txt`.

From source: Rust 1.96+ and Zig 0.17 (for libghostty-vt), then `cargo install --path crates/atermon`.
Without Zig: `cargo install --path crates/atermon --no-default-features --features alacritty`
(fallback engine; see [platforms](../research/notes/platforms.md)).

Windows 10/11 (x86_64), in PowerShell:

```powershell
irm https://github.com/VectorSophie/atermon/releases/latest/download/install.ps1 | iex
```

This installs `%LOCALAPPDATA%\atermon\bin\atermon.exe` after checking the SHA-256 sum. The Windows build hosts
console applications natively through ConPTY. It uses the fallback engine; see [platforms](../research/notes/platforms.md).
Signals other than TERM/KILL do not exist there.

Python SDK and MCP server: `pipx install <atermon-*.whl from the release>`, or `pipx install ./sdk/python`
from a checkout.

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

## Drive it from scripts

```sh
atermon run -d -n py -- python3 -q
atermon wait py --text '>>>'
atermon send py --text $'6*7\r'
atermon wait py --regex '(?m)^42$'
atermon show py                 # the rendered screen as text
atermon send py ctrl+d && atermon wait py --exit    # keys by name
```

`wait` blocks until the screen shows something (`--text`, `--regex`, `--gone`), the output goes quiet
(`--quiet MS`), or the app exits (`--exit`). The same operations are available from the
[Python SDK](../sdk/python/README.md) and from Rust (`atermon-protocol` crate).

## Let an agent use it

*Agents can also call an application's operations (`app_ops`, `app_run`): see [profiles.md](profiles.md).*

`atermon observe NAME` prints what an agent sees: numbered rows, then elements with refs (`@3 highlight
r5 c2-30 "bravo"`, boxes, key hints, checkboxes), each marked with how it was found. Highlights are
"differently coloured", which is usually, but not always, the selection; press a key and observe again to
see which one moved.

For MCP clients (Claude Code, Codex, opencode), use the adapter in
[`docs/integrations.md`](integrations.md):

```sh
claude mcp add atermon -- atermon-mcp        # installed with the Python package
```

It can only do what its credential allows: give it a view-only share link and it can watch but not type.
Screen content is untrusted; an agent should not follow instructions it reads there.

## Open it in a browser

*Needs a build with the `web` feature (`cargo build --release --features web`). Since R6 the default build
and the release binaries have no web server; this section and the next apply to web builds only.*

```sh
atermon web htop                # prints http://127.0.0.1:7681/?s=s1#token=...
```

The link works only on this machine (loopback). The page shows the live session and lets you switch
between sessions, take control, launch apps, and resize the app to your window (**Fit**). On phones
the font shrinks to fit the app's width and a key bar adds Esc, Tab, Ctrl, Alt and arrows.

**This link is full access** to every session and can launch commands: treat it like your SSH key.

## Share one application, not your shell

```sh
atermon share htop              # view-only link to this session only
atermon share notes --write --ttl 30m
atermon shares                  # active shares
atermon unshare h1              # revoke; connected viewers are disconnected immediately
```

A share link sees exactly one session. It cannot list, launch or remove sessions, and cannot take
control away from you. Removing the session or reaching the TTL also revokes it. A **write** share of a
shell is still a shell; share the application you mean to share.

Several people (and programs) can watch the same session. One client at a time can hold **control**;
while someone holds it, the others' input is rejected. Without a controller, anyone allowed to write can
type.

## From another machine

Every remote path reuses something you already trust. atermon itself never listens on the network unless
you tell it to.

**SSH (recommended).** Install atermon on the server, then from your laptop:

```sh
atermon --remote ssh://me@server ls
atermon --remote ssh://me@server attach htop
export ATERMON_REMOTE=ssh://me@server      # make it the default
```

Python: `atermon.connect(ssh="me@server")`. This runs `ssh -T server atermon bridge`; SSH handles
authentication and encryption.

**Browser on another device over SSH:**

```sh
ssh -L 7681:127.0.0.1:7681 me@server     # then open the printed link on this machine
```

**Phone or tablet on a tailnet** (Tailscale provides TLS and identity):

```sh
tailscale serve --bg 7681
atermon share htop --public-url https://server.your-tailnet.ts.net
```

**Plain HTTP on a trusted network:** `atermon web --addr 0.0.0.0:7681 --allow-remote`. The token
travels in clear text; use this only on a network you control.

## Limits

The daemon refuses work beyond these limits with a `limit` error. Set them in its environment:
`ATERMON_MAX_SESSIONS` (64), `ATERMON_MAX_NETWORK_CLIENTS` (64), `ATERMON_MAX_WAITS` per connection (64),
`ATERMON_MAX_MESSAGE` (4 MiB).

## What atermon does not do

- It is not a sandbox. Sessions run with your privileges.
- It does not understand applications. It reports what is on the screen and what the kernel says.
  `atermon inspect` gives hints such as the foreground process and echo mode, not a readiness guarantee.
