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

Teach Atermon to pick a file in `fzf` by doing it once, then reuse it with another value. Real output,
shortened where marked `[…]` ([`examples/teach.sh`](examples/teach.sh) on Linux; the full transcript is
[`examples/teach-output-linux.txt`](examples/teach-output-linux.txt)):

```console
$ atermon run -d -n pick -- fzf
$ atermon observe pick --detail outline
session s1 · 80x24
  >
  6/6 ─────────────────────────────────────────────────────────────────────────
  > alpha.txt  ← highlighted (likely the selection: not confirmed)
  bravo.md
  charlie.py
  delta.log
  echo.json
  foxtrot.csv
operations: no installed profile for this program (`atermon profile list`)

$ atermon learn pick
$ atermon send pick down down up down down
$ atermon send pick enter
$ atermon learn pick --stop --app fzf --op pick --param item=delta.log --description "pick a file"
[…]
[[ops.pick.steps]]
select = "{item}"

[[ops.pick.steps]]
keys = ["enter"]
[…]
saved to /tmp/tmp.IBU9l27oa6/apps/candidates/fzf.toml (candidate; test with `atermon fzf pick --candidate ...`)

$ atermon profile trust fzf --yes
[…]
  pick         change      2 steps, verifies: delivered  pick a file

$ atermon run -d -n again -- fzf
$ atermon fzf pick bravo.md --session again
ok · pick · 2 steps · verification: delivered
  matched: program name `fzf` (version not identified)
$ atermon show again
bravo.md

$ atermon run -d -n third -- fzf
$ atermon fzf pick zulu.txt --session third
failed · pick · no_progress: 'down' changed nothing; "zulu.txt" was not reached
input already reached fzf: the outcome is uncertain, and nothing was retried
```

The demonstration wandered (down, down, up, down, down) to `delta.log`. Because `delta.log` was named as the
parameter, the compiler kept the goal, not the keys: `select = "{item}"` finds the item with fzf's own
navigation, so `bravo.md` works too. Nothing learned runs before `profile trust`. The result says only what is
known: fzf exits after Enter, so the input was `delivered`, and `atermon show` shows what fzf printed.

From Python, and for agents over MCP (`atermon-mcp`: `app_ops`, `app_run`), it is the same operation:

```python
import atermon
atermon.app("fzf").pick(item="charlie.py")    # the session running fzf
```

## Quick start

The current release is `v0.1.1`, an **alpha**: the protocol, CLI, SDK, MCP tools and profile format may still
change between releases (see [CHANGELOG](CHANGELOG.md)).

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh   # Linux, macOS
```
```powershell
irm https://github.com/VectorSophie/atermon/releases/latest/download/install.ps1 | iex          # Windows
```

Each installer installs the release it came from and checks its SHA-256 sum. Archives include the example
profiles (`profiles/`). Python SDK and MCP server: the wheel attached to each release (not on PyPI yet):
`pipx install https://github.com/VectorSophie/atermon/releases/download/v0.1.1/atermon-0.1.1-py3-none-any.whl`
(or `pip install` the same URL for the module alone).

```sh
atermon run -- htop                       # a persistent session; Ctrl-] detaches, htop keeps running
atermon attach htop                       # come back from any terminal, or take over from an agent
atermon observe htop --detail outline     # what is on screen, and how it is known

atermon profile install profiles/vim.toml # an example profile, as a candidate
atermon profile trust vim --yes           # after reading what it can do
atermon run -d -n notes -- vim notes.txt
atermon actions vim                       # its operations, and which are available right now
atermon vim add_line notes.txt "hello"    # append, save, and check the file on disk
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
  check (`tests/fake_vim.py`). A check compares with a reading taken before the operation, so text that
  was already in the file proves nothing.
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
