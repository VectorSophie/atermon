<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="260">
</picture>

**Atermon makes terminal applications programmable.**

Run any CLI or TUI in a persistent session, see what is on its screen and how that is known,
and give it reusable, verified operations. No changes to the application, no cloud, no model required.

![status: alpha](https://img.shields.io/badge/status-alpha-orange)
![platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-informational)
![license: AGPL-3.0 runtime, Apache-2.0 protocol and SDK](https://img.shields.io/badge/license-AGPL--3.0%20%2F%20Apache--2.0-blue)

[Getting started](docs/getting-started.md) · [Docs](docs/README.md) · [Protocol](spec/protocol.md) · [Profiles](profiles/) · [Design](docs/design/README.md)

</div>

## Try it

Teach Atermon to pick a file in `fzf` by doing it once, then reuse it with another value.
Real output ([`examples/teach.sh`](examples/teach.sh), Linux; full transcript in
[`examples/teach-output-linux.txt`](examples/teach-output-linux.txt)):

```console
$ atermon run -d -n pick -- fzf
$ atermon observe pick --detail outline
session s1 · 80x24
  6/6 ─────────────────────────────────────────────────────────────────────────
  > alpha.txt  ← highlighted (likely the selection: not confirmed)
  bravo.md
  charlie.py
  delta.log
  echo.json
  foxtrot.csv
operations: no installed profile for this program (`atermon profile list`)

$ atermon learn pick                                # record a demonstration
$ atermon send pick down down up down down enter    # wander to delta.log and choose it
$ atermon learn pick --stop --app fzf --op pick --param item=delta.log
[[ops.pick.steps]]
select = "{item}"          # the value you used became a parameter: navigate to it, don't replay keys
[[ops.pick.steps]]
keys = ["enter"]
saved to …/apps/candidates/fzf.toml (candidate; test with `atermon fzf pick --candidate ...`)

$ atermon profile trust fzf --yes                   # nothing learned runs before you review it
$ atermon fzf pick bravo.md --session again         # a new session, another value
ok · pick · 2 steps · verification: delivered
  matched: program name `fzf` (version not identified)

$ atermon fzf pick zulu.txt --session third
failed · pick · no_progress: 'down' changed nothing; "zulu.txt" was not reached
input already reached fzf: the outcome is uncertain, and nothing was retried
```

The same operation is available from Python and to agents over MCP:

```python
import atermon
atermon.app("fzf", session="again").pick(item="bravo.md")
```

## Quick start

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh   # Linux, macOS
```
```powershell
irm https://github.com/VectorSophie/atermon/releases/latest/download/install.ps1 | iex          # Windows
```

Both check SHA-256 sums. The release candidate needs `ATERMON_VERSION=v0.1.0-rc.1`. Operations, profiles and
the outline are not in a release yet: [build from source](docs/getting-started.md#from-source).

```sh
atermon run -- htop          # a persistent session; Ctrl-] detaches, htop keeps running
atermon attach htop          # come back from any terminal, or take over from an agent
atermon observe htop --detail outline
atermon actions vim          # what Atermon can do in vim, and what is available right now
atermon vim add_line notes.txt "hello"   # with vim running: append, save, check the file on disk
```

## What it does

| | |
|---|---|
| **Sessions** | Apps run in a pseudo-terminal owned by a local daemon. Any number of clients watch; one holds the input lease. Revisions guard input against a screen that changed. Reattach, take over, or reach another machine over SSH. |
| **Observation** | Rendered rows from a real terminal engine (libghostty-vt; alacritty_terminal on Windows), elements found on screen (highlights, panels, key hints, checkboxes, prompts), each with how it was found: `physical`, `derived`, `heuristic`, `app`. The outline gives panels, the focus, and available operations in a few hundred tokens. |
| **Operations** | Profiles (TOML) list an app's states and operations: typed parameters, preconditions, effect class (`read` … `destructive`), and how the result is verified. `select` reaches items with the app's own keys by watching what moves. |
| **Teaching** | Write a profile, demonstrate once (`atermon learn`), or let an agent propose one over MCP. Learned operations stay candidates until you trust them. Terminal output never becomes configuration. |
| **Verification** | Every run reports what is known: `delivered`, `observed`, `state`, or `external` (a file or a program such as `git` confirmed it). `--require external` turns weaker evidence into a failure. Nothing is retried. |
| **Compatibility** | Operations run only against the programs, and identified versions, they were written for. Vim is not Neovim. |

Current: everything above, on Linux and Windows (tested natively) and macOS (tested in CI). Experimental: kernel input hints (`inspect`), the
browser client and share links (an optional `web` build, off by default).

## How it works

<p align="center"><img src="docs/architecture.svg" alt="Clients (CLI, SDK, MCP, SSH bridge) speak atermon/0 to a local daemon that owns sessions, observation and operations; applications run unmodified." width="760"></p>

A client speaks the `atermon/0` protocol (JSON lines over a local socket, or SSH) to a daemon. Each session's
actor owns the PTY, the terminal engine and a revision counter. Observation is computed from the engine's cells.
Operations run through the same protocol calls a client would make, with the same permissions and input lease.
Details: [docs/architecture.md](docs/architecture.md).

## Evidence

Measured on real applications with local models only; small samples ([evaluation](docs/evaluation/README.md)).

- **Outline:** after `select`, it identifies the focus in 7 of 10 real apps, against 4 for rows plus elements
  and 0 for rows. It never names a wrong item, and uses 40% of the tokens of the element view.
- **One demonstration vs a recorded macro:** 16/16 against 4/16 when the item, order or list length changed.
- **`select` with no app knowledge:** 10 of 12 real-app cases; the other 2 stopped instead of guessing.
- **Verification:** an editor that claims to save without saving passes a screen check and fails the file
  check (`tests/fake_vim.py`).
- **Agents:** with the full toolset, two local models needed about 0.6× the turns of plain text and keys.
  Higher success rates were not established.

Limits: an app is understood only as far as its screen shows. Profiles cover a few apps (Claude Code, lazygit,
vim). The focus is certain only after navigation has been seen. A PTY is not a sandbox.

## Security

Local access is your user only (Unix socket in a 0700 directory with a uid check, or a loopback port with a
token on Windows). No network service by default. Agents cannot start programs, confirm destructive
operations, or take control from a person unless you allow it. [docs/security.md](docs/security.md).

## Documentation

[Getting started](docs/getting-started.md) · [Usage](docs/usage.md) · [Observation](docs/observation.md) ·
[Operations and profiles](docs/profiles.md) · [Teaching](docs/teaching.md) · [Verification](docs/verification.md) ·
[Integrations (SDK, MCP)](docs/integrations.md) · [Platforms](docs/platforms.md) · [Security](docs/security.md) ·
[Development](docs/development.md) · [Design](docs/design/README.md) · [Evaluation](docs/evaluation/README.md)

## License

Runtime (`crates/atermon`): AGPL-3.0-only. Protocol (`spec/`, `crates/atermon-protocol`), SDK and MCP adapter
(`sdk/`), example profiles (`profiles/`): Apache-2.0. Release binaries include libghostty-vt (MIT) or
alacritty_terminal (Apache-2.0) and the components in `THIRD_PARTY_LICENSES.txt`. Branding:
[assets/brand](assets/brand/README.md).
