# Product investigations: short-lived automation, the browser client, related systems

Findings from reading this repository's code, and from the public documentation of the systems named (not
verified in their source unless stated). Decisions not yet taken are marked as recommendations.

## A daemon-less path for short-lived automation

The need: a script that runs one app, does one operation and exits, without a long-lived per-user daemon.

- `server::serve()` is already transport-independent (lines in, lines out), so the runtime needs no second
  implementation. A private daemon is one environment variable away: `ATERMON_SOCKET=$(mktemp -d)/s` makes the
  first command start a daemon used only by this script, and `atermon shutdown` ends it.
  `examples/teach.sh` and every test suite already work this way.
- An in-process mode for the Python SDK would mean embedding the Rust runtime (a native extension). That is a
  packaging cost (wheels per platform), and a second way to get the same `serve()`.
- **Recommendation:** document the ephemeral-daemon pattern and add `atermon exec -- CMD ... --op OP` only if
  scripts need a single command; do not build an embedded runtime.

## The browser client as a separate extension

- `web.rs` (193 lines) depends on the daemon only through `serve(daemon, trust, ...)`, `Daemon`, `Trust`
  and `WebConfig`; the browser page (`web/app.js`) speaks the same `atermon/0` protocol over WebSocket.
- It is already isolated: the `web` cargo feature, off by default, absent from release binaries.
- A separate `atermon-web` binary could instead connect to the daemon as an ordinary client over the local
  socket and relay WebSocket frames, as `atermon bridge` relays stdio. Shares would then need a scope the
  daemon issues to that client (today `share.*` lives in the daemon, so this part stays).
- **Recommendation:** keep the feature flag for now (it costs nothing in the default build); move to a relay
  binary when the browser client changes next, so that the daemon has no HTTP code at all.

## What related systems suggest

| family | what they do | what Atermon takes, or not |
|---|---|---|
| Accessibility trees: AccessKit, UI Automation, ARIA, AT-SPI, macOS AX | Apps publish a tree of roles, names, states and actions | The shape of the outline and elements (role, name, state, focus, available actions). Terminal apps publish nothing, so every node needs an evidence level; `app` evidence is reserved for apps that do say (OSC 133, OSC 8) |
| Screen readers for consoles: BRLTTY, Speakup | Read the screen buffer; track the cursor and highlighted text | Confirms that a focus heuristic from highlights and cursor is the established approach, and that it is a heuristic |
| Browser automation: Playwright (and its MCP server), Browser Use, Stagehand, BrowserGym | Accessibility snapshot with refs; actions on refs; locators re-resolved at action time | Refs, guarded targets, snapshot-then-act. Not taken: silent retargeting (Atermon refuses with `stale`) |
| Screen parsing: OmniParser, SikuliX | Vision models or image matching over pixels | Not needed: a terminal's cells are exact. No model in the runtime |
| Mobile and desktop: Appium, UiPath, DroidBot | Element trees, recorded selectors, app exploration | Selectors that survive layout changes (`select` by text, `within` a panel). Exploration only when authorised and bounded |
| Demonstration learning: Selenium IDE, Playwright codegen, OpenAdapt, WebRobot, DiLogics | Record actions, generalise values into parameters | `atermon learn`: values become parameters, navigation becomes `select`, two demonstrations find what varies. Results stay candidates |
| Agent skill libraries: Agent Workflow Memory, Voyager | Agents store reusable procedures | Profiles are that store, but reviewed, typed and verified instead of free text |
| Model learning: LearnLib, AALpy | Learn state machines by active queries | Possible for passive transition logs; active learning against a live session is not done (it could take actions with effects) |
| Terminal testing: tui-test and similar | Drive a TUI in tests, assert on screen text | Overlaps with waits and snapshots; Atermon adds shared sessions, leases and evidence |
| CLI introspection: carapace, Fig specs, shell completions, argparse, clap, cobra, click, typer, OSC 133 | Machine-readable command and flag descriptions; shell integration marks | A source of operations for command-line programs (generate `exec` ops from a spec); OSC 133 already gives `app`-level prompts |
| Native providers: Textual, Ratatui, Bubble Tea, Ink, prompt_toolkit, ncurses, Notcurses, FTXUI, OpenTUI | Frameworks that know their own widget trees | The strongest evidence available: a framework could emit its tree (an OSC sequence) for `app`-level elements. Not built; it would need each framework's cooperation |
