<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="300">
</picture>

# Atermon

*ἀτέρμων · Without boundaries.*

Any terminal. Any client. Anywhere.

Atermon keeps your terminal applications running in persistent sessions and lets terminals, browsers, phones,
scripts and AI agents use them at the same time. The applications are not modified: htop, vim, mc, lazygit and
your own tools keep working as they are.

<p>
<img alt="Midnight Commander in a desktop browser" src="docs/img/desktop-mc.png" width="66%">
<img alt="The same session on a phone, through a view-only share link" src="docs/img/phone-mc.png" width="24%">
</p>

*The same Midnight Commander session in a desktop browser and, through a view-only share link, on a phone.*

**Status: alpha (0.1.0-rc.1).** The protocol (`atermon/0`) may still change.

| platform | host (daemon) | tested |
|---|---|---|
| Linux x86_64 / aarch64 | yes, static binary | CI on every PR; full suite (real apps, browsers, flood) on both engines before each release |
| macOS (Apple silicon, Intel) | yes | CI job (`platforms` workflow); not yet run on a real Mac by us |
| Windows 10/11 x86_64 | yes, native (ConPTY) | `tests/windows.py` on Windows 11; fallback engine (alacritty) |

## Install

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh     # Linux, macOS
```

```powershell
irm https://github.com/VectorSophie/atermon/releases/latest/download/install.ps1 | iex            # Windows
```

Both verify the release's SHA-256 sums. To install the release candidate, set `ATERMON_VERSION=v0.1.0-rc.1` first
(`$env:ATERMON_VERSION = 'v0.1.0-rc.1'` in PowerShell). Python SDK and MCP server (standard library only):
`pipx install atermon-*.whl` from the release page, or `pipx install ./sdk/python` from a checkout.
Building from source: [docs/guide.md](docs/guide.md#install).

## Use it

```sh
atermon run -- htop             # launch; Ctrl-] detaches, htop keeps running
atermon attach htop             # come back from any terminal
atermon share htop              # view-only browser link to htop only (--write to let them type)
atermon web                     # full-access browser client on 127.0.0.1 (treat the link like an SSH key)
atermon --remote ssh://me@server attach htop   # a session on another machine, over SSH
```

From code:

```python
import atermon
c = atermon.connect()                 # or connect(ssh="me@server"), or connect(url=<share link>)
s = c.create(["python3", "-q"])
c.wait(s, text=">>>")
c.input(s, text="6*7\r")
c.wait(s, regex=r"(?m)^42$")
```

## For agents

```sh
claude mcp add atermon -- atermon-mcp           # or any MCP client: the command is `atermon-mcp`
```

The agent sees a compact rendering of the screen with numbered rows and elements it can refer to. Each element
says how it was found. An excerpt of a real `observe` of `dialog --checklist`:

```
session s1 rev 11 56x12 mouse cursor r8 c18 on "OK"
 3|       │ │        [*] ham     Ham           │ │
 4|       │ │        [ ] cheese  Cheese        │ │
 8|       │       <  OK  >    <Cancel>           │
-- elements --
@6 checkbox r3 c18-24 [x] "ham" (heuristic)
@8 checkbox r4 c18-27 [ ] "cheese" (heuristic)
@10 highlight r8 c15-22 "<  OK  >" bg=4
```

- **Act in one call.** `terminal_act` runs several steps (keys, text, clicks, waits) and returns only what changed on screen.
- **Guarded input.** A step can require that some text is still on screen, or that the screen hasn't changed. If not, it is refused and nothing is sent.
- **Honest delivery reports.** Results say what was delivered and what was not, and never claim the app did what was meant.
- **Untrusted output.** Screen content is labelled as untrusted application output.
- **People stay in charge.** Anyone watching can take control (in the browser: **Take control**). The agent is then refused, and by default its tools offer no way to take control back.

What this does for agents, measured with two local models (Qwen4-35B-A3B and DeepSeek V4.1 Flash) on 13 real TUI
tasks, 5 of them held out ([report](docs/research/agent-evaluation.md)):
- **Fewer interactions:** on successful runs of the same task, the full toolset needed **0.59× and 0.63× the turns** of plain screen text and keys. The same held on the held-out tasks (0.52×, 0.58×).
- **Success rates:** higher in most comparisons, but **not established** at this sample size.
- **Tokens and time:** not consistently reduced. Each turn carries a larger observation.
- **Where plain text fails:** most of its failures came from focus shown only by colour, which plain text cannot show.

## See it

[`examples/demo.py`](examples/README.md) runs four reproducible demonstrations on an unmodified vim, on Linux, macOS
and Windows:
1. **devices:** one session reachable from a terminal, a browser and a phone at once.
2. **together:** a person and an agent in the same app.
3. **agent:** compact observations, locating visible text, and a guarded edit that is refused once the text is gone.
4. **takeover:** a person takes over from an agent mid-task, without restarting or modifying the application.

## Security model

- **Local access is your user only.** On Linux and macOS: a Unix socket in a 0700 directory, with the peer's uid checked. On Windows: a loopback port that requires a token kept in your profile.
- **Share links** are limited to one session. They are view-only by default, can expire, and can be revoked; a share can never take control from you.
- **The web server** binds to loopback unless told otherwise, needs a token, and checks Host and Origin. For other devices, use SSH, `tailscale serve`, or an explicit `--allow-remote`.
- **The MCP adapter** can do only what its credential allows. Starting programs and forcing control are off by default. Transcripts are opt-in and owner-only.
- **No sandbox.** A session runs with your privileges, and a PTY is not a sandbox.

Details: [docs/security.md](docs/security.md).

## Learn more

- [User guide](docs/guide.md): scripting, sharing, remote access, limits.
- [Protocol](spec/protocol.md); [Python SDK](sdk/python/README.md); [MCP adapter](integrations/mcp/README.md).
- [Agent evaluation](docs/research/agent-evaluation.md); [platforms](docs/research/platforms.md); [research and decisions](docs/R0_REPORT.md).

## License

- Runtime (`crates/atermon`, including the browser client): `AGPL-3.0-only`, see `LICENSE`.
- Protocol specification (`spec/`), protocol crate (`crates/atermon-protocol`), SDK and MCP adapter (`sdk/`): `Apache-2.0`, see `LICENSE-APACHE`.
- Vendored xterm.js: MIT, see `crates/atermon/web/vendor/LICENSE`.
- Release binaries also contain libghostty-vt (MIT) or alacritty_terminal (Apache-2.0), and the components listed in their `THIRD_PARTY_LICENSES.txt`.

Branding: `assets/brand/README.md`.
