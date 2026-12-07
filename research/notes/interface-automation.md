# Interface automation: what existing systems teach (R3)

Sources were cloned outside the repo (`~/atermon-lab/r3/refs`) at the revisions in
`research/revisions.md` (R3 section). Each finding is marked **[src]** (read in source), **[doc]** (stated
in their docs or README) or **[run]** (we executed it). We copied no code; everything below is a
description of designs.

## Browser automation

| system (licence) | observation | references | staleness / actionability | what we took |
|---|---|---|---|---|
| Playwright (Apache-2.0) | aria snapshot: YAML-like role/name tree **[src]** `injected/src/ariaSnapshot.ts` | `[ref=eN]`; a ref is stored on the DOM node and reused while role and name stay the same **[src]** `computeAriaRef` | locators are live and strict: more than one match throws; actions wait for visible, stable, enabled, receiving events **[doc]** | stable refs keyed on identity; live locators that refuse ambiguity (`{find}` targets, `ambiguous`) |
| playwright-mcp (Apache-2.0) | `browser_snapshot` text; every action reply carries a fresh snapshot unless `--snapshot-mode none` **[doc]**; `browser_find` returns matching nodes with a few lines of context, "cheaper than capturing the whole snapshot" **[src]** `tools/backend/find.ts` | tools take `target` (a ref) plus a human `element` description used for permission **[src]** `snapshot.ts` | a bad ref gets an error that names the ref and says to use the snapshot **[src]** `tab.ts` | `find` as a cheap locator that returns refs; act-then-observe in one tool |
| agent-browser, Vercel (Apache-2.0) | `snapshot -i`: interactive elements only, `@e1 [button] "Submit"`; `-c` compact **[doc]** | `@eN`; "refs describe the page at the time of the snapshot; take a new snapshot after a DOM change" **[doc]**; hints disambiguate controls with the same name **[doc]** | a click fails (instead of reporting success) when the target is hidden, disabled, outside the viewport or covered **[doc]**; `diff snapshot` is a line diff against the previous snapshot of the same options, `baseline_mismatch` otherwise **[doc]** `diffing.mdx`, **[src]** `native/diff.rs` | `@N` spelling; diffs against *your own* last observation with a stated base; failing loudly |
| browser-use 1.0 (MIT) | moved from a DOM dump to a Python REPL: `bu.state()` prints `[id] role "name"`, `*` marks ids new since the last look **[src]** `ax.py` | ids are Chrome backendNodeIds | every action prints one line, `page changed` / `no change` / `navigated`, from a DOM-mutation counter probe **[src]** `_change` | marking what is new; a one-line outcome for each action |
| chrome-devtools-mcp (Apache-2.0) | `take_snapshot`, a11y tree with `uid=` **[src]** `SnapshotFormatter.ts` | uids from the last snapshot | "Element with uid … no longer exists … take a new snapshot" **[src]** `McpPage.ts` | stale is an explicit error, never a silent retarget |
| Stagehand (MIT) | `observe("find the email input")` asks an LLM for selectors; `act()` "self-heals" **[doc]** | CSS/XPath from the model | model-dependent | the opposite choice: no LLM in the core, no self-healing retargets |
| BrowserGym (Apache-2.0) | AXTree flattened to text with `bid`, options for visibility, clickability, coordinates, set-of-marks **[src]** `utils/obs.py` | `bid` | action space `click(bid)`, `fill`, `press`, `scroll`, `mouse_click(x, y)` **[src]** `action/functions.py` | element ids *and* coordinates as fallback; options to trade detail for size |

## GUI automation and accessibility

| system (licence) | lesson |
|---|---|
| Appium (Apache-2.0) | W3C WebDriver over the platform accessibility tree; the app's own metadata (accessibility ids) beats inference **[doc]**. Our level 4 ("native app metadata") is the terminal equivalent, and terminals have almost none of it today. |
| OmniParser, Microsoft (CC-BY-4.0 licence file) | a vision model turns a screenshot into numbered boxes, `ID: n, Text: …` / `ID: n, Icon: …` **[src]** `omniparserclient.py`. Terminals do not need this: the grid is exact text. We keep vision out of the core. |
| BRLTTY (LGPL-2.1) | a screen reader for consoles works from the same two signals we use: attributes and the cursor. Commands `ATTRUP`/`ATTRDN` jump to the nearest line with different highlighting; attribute underlining can be shown on the braille display; cursor tracking follows the screen cursor **[doc]** `README.CommandReference`, **[src]** `defaults.h`. "Different highlighting" is exactly our `highlight` element. |
| AT-SPI, Speakup | not read in source this round; they expose GUI trees and console text respectively. Speakup confirms the console model: text plus attributes plus cursor. |

## Terminal tools

| tool (licence) | style | refs / locators | notes |
|---|---|---|---|
| tui-test, Microsoft (MIT) | style selectors (fg, bg, bold, dim, italic, underline, inverse, ...) **[src]** `trace-viewer/src/format.js`, `api.rs` | `getByText` / `getByStyle` / `getByLink`, relative (`after`/`before` text), occurrence `Unique` (default), `First`, `Last`, `Nth`, `Any`; `LocatorAmbiguous` error **[src]** `api.rs`, `diagnostics.rs` | the closest prior art for locators; strict-by-default validated our `{find, nth}` design. Test framework, not a shared runtime |
| agent-tui, ConductorOne (Apache-2.0) | snapshot can keep colour as self-contained SGR runs **[src]** `handlers/snapshot.rs` | a single `@e1 [buffer]` node: refs exist but the terminal is one element **[src]** | alacritty engine; per-agent daemon |
| terminal-use (MIT) | xterm.js headless; maps palette and inverse to hex for rendering **[src]** `emulator/palette.ts` | none | scrollback 5000; attach replays scrollback |
| terminal-control, Anomaly (MIT) | styled screenshots and recordings **[src]** | none | readable scrollback or the raw stream **[src]** `session.rs` |
| agent-tty, Coder (Apache-2.0) | de-duplicated styled grid frames for replay **[src]** `replay/gridFrames.ts` | none | review bundles for humans |
| termless (MIT) | inverse and other attributes in a viewport adapter **[src]** | none | scrollback/viewport model |
| provide-uterm (AGPL-3.0-or-later, `LICENSES/`) | read only | | the licence is clear after all (R0 listed it as unclear); we still copy nothing |
| tmux-mcp-server, lox (no licence file) | plain `capture-pane` text | none | read only |

**What no terminal tool did:** report *where the highlight is* as data, give refs that survive across
observations, guard an action by the content of one region, or tell the agent which claims are exact and
which are guessed. Most return text (sometimes with SGR) and leave interpretation to the model.

## Native semantics (level 4)

OpenTUI (MIT) and Textual (MIT) keep a widget tree in-process (Textual has a DOM and devtools). Ratatui,
Bubble Tea, Ink and ncurses do not expose one outside the process. A terminal carries only what the app
writes; the two app-declared signals that exist today are OSC 133 (shell prompts) and OSC 8 (links), and
we report both with `evidence: app`. A side channel for widget metadata would need app cooperation; we did
not build one (see ADR 0009, next steps).

## Lessons applied

1. Refs are cheap and loved, but stale refs must fail loudly (agent-browser, chrome-devtools-mcp). Ours
   fail with what is there now and where the text went.
2. Live locators must be strict (Playwright, tui-test).
3. Agents need "what changed", against a base they know (agent-browser `diff snapshot`, browser-use `*`).
4. Every action should report an outcome (browser-use, playwright-mcp).
5. Do not put a model in the loop to find things (Stagehand, OmniParser): the grid is exact; spend effort on
   deterministic structure and say how sure each piece is.
