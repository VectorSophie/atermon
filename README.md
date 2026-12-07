<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="300">
</picture>

# Atermon

*ἀτέρμων · Without boundaries.*

Terminal applications, programmable.

Atermon makes existing terminal applications usable by programs and AI agents the way the DOM and accessibility
APIs make browsers usable: it runs them in persistent sessions, tells you what is on the screen and how it knows,
and keeps **reusable operations** for each application. An agent works out once how to use an app; after that,
other agents, scripts and people call the operations directly, with no LLM involved. The applications are not
modified.

```sh
atermon run -d -n claude -- claude          # an unmodified Claude Code, in a session
atermon claude                              # what Atermon knows about it, and what is available right now
atermon claude chat "What does app.py do?"  # submit, wait for the answer, return it
atermon lazygit stage README.md             # drive lazygit; checked with git afterwards
```

```python
import atermon
claude = atermon.app("claude")
print(claude.chat(text="Summarise the open TODOs"))
```

**Status: alpha (0.1.0-rc.1).** The protocol (`atermon/0`) may still change. Operations and profiles (R6)
are on the `r6/interfaces` branch and not in a release yet: build from source.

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
atermon attach htop             # come back from any terminal (or take over from an agent)
atermon select mc notes.txt --nth 0   # move mc's own highlight onto visible text, with its keys
atermon --remote ssh://me@server attach htop   # a session on another machine, over SSH
```

From code:

```python
import atermon
c = atermon.connect()                 # or connect(ssh="me@server")
s = c.create(["python3", "-q"])
c.wait(s, text=">>>")
c.input(s, text="6*7\r")
c.wait(s, regex=r"(?m)^42$")
```

## Operations and profiles

What Atermon knows about an application is a **profile**: a TOML file listing its screens (states) and its
operations, each with parameters (a JSON Schema), preconditions, an effect class (read ... submit, destructive),
how its result is verified, and where it came from. Examples ship in [`profiles/`](profiles):
[Claude Code](profiles/claude.toml) (taught by an agent, then reviewed), [lazygit](profiles/lazygit.toml),
[vim](profiles/vim.toml). Format: [docs/profiles.md](docs/profiles.md).

- **Three ways to add knowledge:** write it; demonstrate the task once (`atermon learn`), and the compiler turns
  the values you used into parameters; or let an agent teach it through MCP (`app_teach`).
- **Nothing learned runs unreviewed.** Taught and demonstrated operations are candidates until you
  `atermon profile trust` them. Terminal output never becomes configuration.
- **Honest results.** Every run reports `verification` (`delivered`, `observed`, `state`, or `external`, when a
  program such as `git` confirmed it) and, on failure, whether input had already reached the app. Nothing is
  retried.
- **Explicit mechanisms.** An operation that uses the program itself instead of its interface says so
  (`via = "command"`, e.g. lazygit `stage_cli`, Claude Code `ask` = `claude -p`).
- **`select`** reaches an item in any list or menu with the app's own keys, deciding from what moves, with no
  app knowledge: 10 of 12 real-app cases in our tests, and the other 2 stopped instead of guessing.

## For agents

```sh
claude mcp add atermon -- atermon-mcp           # or any MCP client: the command is `atermon-mcp`
```

Agents get the application's operations (`app_ops`, `app_run`) next to generic terminal tools (`terminal_observe`,
`terminal_act`, `terminal_select`). With `--teach` they can also propose operations for review. Destructive
operations and programs need `--allow-confirm` and `--allow-launch`.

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
tasks, 5 of them held out ([report](research/notes/agent-evaluation.md)):
- **Fewer interactions:** on successful runs of the same task, the full toolset needed **0.59× and 0.63× the turns** of plain screen text and keys. The same held on the held-out tasks (0.52×, 0.58×).
- **Success rates:** higher in most comparisons, but **not established** at this sample size.
- **Tokens and time:** not consistently reduced. Each turn carries a larger observation.
- **Where plain text fails:** most of its failures came from focus shown only by colour, which plain text cannot show.

## What we measured (R6, local models, no hosted APIs)

From [docs/R6_REPORT.md](research/reports/R6_REPORT.md). Small samples; read the report before quoting a number.
- **An agent taught Claude Code** (Qwen4-35B-A3B, 40 turns): 3 states and 5 operations, then a different model
  (Qwen3-Coder) and a plain Python program reused them in fresh sessions. Review found three defects first.
- **Reuse is cheaper:** with operations, 2–3 turns and ~4.5–7.5k tokens per task; with generic terminal tools,
  4–9 turns and 10–25k. Success was 1/3 in both conditions (failed runs invented an answer instead of reading
  it); a later run of 3 with operations got 3/3, a difference too small to attribute.
- **One demonstration beats a recorded macro:** 16/16 vs 4/16 when the item, order or list length changed.
- **Unseen apps:** tig 3/3; yazi failed safely 3/3; ncdu produced false successes, which led to a fix.

## See it

[`examples/claude_ops.py`](examples/claude_ops.py) uses Claude Code through its operations from a plain program.
[`examples/demo.py`](examples/README.md) runs four demonstrations on an unmodified vim (devices, together, agent,
takeover).

## Security model

- **Local access is your user only.** On Linux and macOS: a Unix socket in a 0700 directory, with the peer's uid checked. On Windows: a loopback port that requires a token kept in your profile.
- **Learned knowledge is reviewed.** Operations taught by agents or compiled from demonstrations stay candidates until you trust them; profiles are data, run only listed programs, and cannot exceed your credential.
- **No network service by default.** The browser client, web server and share links are an optional build (`--features web`): loopback, token, Host/Origin checks, view-only shares.
- **The MCP adapter** can do only what its credential allows. Starting programs and forcing control are off by default. Transcripts are opt-in and owner-only.
- **No sandbox.** A session runs with your privileges, and a PTY is not a sandbox.

Details: [docs/security.md](docs/security.md).

## Learn more

- [Profiles and operations](docs/profiles.md); [user guide](docs/guide.md): scripting, remote access, limits.
- [Protocol](spec/protocol.md); [Python SDK](sdk/python/README.md); [MCP adapter](docs/integrations.md).
- [R6 report](research/reports/R6_REPORT.md); [agent evaluation](research/notes/agent-evaluation.md); [platforms](research/notes/platforms.md); [research and decisions](research/reports/R0_REPORT.md).

## License

- Runtime (`crates/atermon`, including the optional browser client): `AGPL-3.0-only`, see `LICENSE`.
- Protocol specification (`spec/`), protocol crate (`crates/atermon-protocol`), SDK and MCP adapter (`sdk/`), example profiles (`profiles/`): `Apache-2.0`, see `LICENSE-APACHE`.
- Vendored xterm.js (web builds only): MIT, see `crates/atermon/web/vendor/LICENSE`.
- Release binaries also contain libghostty-vt (MIT) or alacritty_terminal (Apache-2.0), and the components listed in their `THIRD_PARTY_LICENSES.txt`.

Branding: `assets/brand/README.md`.
