# Terminal semantics: what the engines expose, and how sure we are (R3)

Engines: libghostty-vt vt-1.0.2 (573c4a2) through the `libghostty-vt` Rust crate, and alacritty_terminal
0.26.0. Everything in the "exposed" columns is **verified in source** and read by
`Engine::grid()` / `history()` / `wrapped()`; rows marked *tested* have a check in
`engine::tests::grid_styles_and_history` or `tests/agent.py`, which run on both engines.

## Inventory

| information | ghostty | alacritty | how atermon uses it |
|---|---|---|---|
| text, wide cells, graphemes | yes (grapheme clusters; spacer head/tail skipped) | yes (`WIDE_CHAR`, spacer skipped) | `text[]`, cell widths for refs (*tested*: wide `find`) |
| fg / bg: palette, RGB, default | yes | yes (named 0–15, dim mapped to its base index) | effective background → highlights (*tested*) |
| background of erased blank cells (`ESC[44m ESC[K`) | yes, stored as cell **content** (`BgColorPalette`/`BgColorRgb` tag), not style; we read it | yes, in the cell's bg | dialog/whiptail panels; without the content tag ghostty showed panels as default background (*tested*) |
| bold, dim, italic, inverse, invisible, strike | yes | yes | spans; inverse resolved for highlights (*tested*: inverse, bold) |
| underline style (single/double/curly/dotted/dashed), underline colour | yes | yes | spans (*tested*: single) |
| blink, overline | yes | **no** (not attributes in alacritty_terminal 0.26) | spans; absent means "unknown" on alacritty, not "off" |
| OSC 8 hyperlinks | yes (`has_hyperlink`, URI from the page) | yes (`cell.hyperlink()`) | `link` style and `link` elements, evidence `app` (*tested*) |
| soft-wrap flag per row | yes (`is_wrapped`) | yes (`WRAPLINE` on the last column) | waits match text across wrapped rows (*tested*) |
| scrollback | yes (`Point::History`) | yes (negative lines) | `observe.history` (*tested*) |
| cursor position, visibility | yes | yes | cursor in header; cursor-adjacent highlight extension |
| cursor shape | block, bar, underline, block_hollow | block, beam (→ `bar`), underline, hollow block | `cursor_style` |
| OSC 133 prompt rows (`prompt` / `continuation`) | yes (`RowSemanticPrompt`) | **no** (OSC 133 not parsed) | `prompt` elements, evidence `app` (*tested*: ghostty prompt rows; alacritty none) |
| OSC 133 cell content (`prompt` / `input`) | yes (`CellSemanticContent`) | no | read into the grid; not yet surfaced as elements |
| OSC 133 `D` exit status | parsed, **not exposed** by the C API | no | not reported (spec section 9) |
| password input | `password_input` exists but is set by the embedder, not detected from the stream | no | not used; see `hidden_input` below |
| modes (alt screen, mouse, bracketed paste, DECCKM) | yes | yes | header and Snapshot `modes` |
| kitty keyboard protocol | yes (encoder follows the app's flags) | no (legacy encoding only) | input encoding (R1) |
| title | yes | yes | header |

Capability differences are reported, not equalised: ghostty-only fields appear when present and are
simply absent on alacritty. Nothing was removed from the ghostty path to match alacritty.

## Evidence levels

Every element carries one, and the view prints it whenever it is not `derived`.

| level | meaning | examples | can be wrong because |
|---|---|---|---|
| `physical` | the cells as they are | `find` matches, `text[]`, spans | never, for the revision it names |
| `derived` | a deterministic function of cells and styles | highlight, region, bar, box | the function is exact, but its *meaning* is not: a highlight is "differently coloured", not "selected" |
| `heuristic` | a pattern that usually means something | key hints, checkboxes, radios, a highlight that includes the cursor cell | prose can look like a key hint (`adversarial-text` in E8 produced 2 keys and 2 checkboxes from a plain text file) |
| `app` | the application declared it | OSC 133 prompts, OSC 8 links | the app can lie; it is still untrusted output |

Kernel facts sit beside these: `hidden_input` comes from the PTY's termios (echo off, canonical on), read
by the host with `tcgetattr`. It is a physical fact about the line discipline; "this is a password prompt"
is the inference, and the view words it as a question (`INPUT-NOT-ECHOED(password prompt?)`).

## Shells and CLIs

- **Prompts**: when the shell or prompt emits OSC 133 (shell-integration scripts do; `tests/agent.py` sets a
  bash `PS1` that does), ghostty reports prompt rows; we expose them as `app` elements. Without it, prompts are text and the existing R0
  readiness evidence applies (kernel heuristics, `quiet_ms`).
- **Exit status**: not available (see above). Agents read it from the shell (`echo $?`) when they need it.
- **New output**: `observe {since_last}` returns only changed rows; `observe {history: N}` returns lines
  that scrolled off. A command whose output scrolls more than a screen between two observations needs
  `history`.
- **Password prompts**: `hidden_input` (above). The MCP adapter adds a note telling the agent to ask the
  user. We never record input, so nothing typed there is stored by atermon.
- **Pipe execution** (run a command with captured stdout instead of a PTY): skipped. The SDK user can run
  `subprocess` directly; it is not a terminal problem.

## Native semantics (app-provided structure)

Only OSC 133 and OSC 8 reach the terminal today. A widget-metadata side channel (an OSC carrying role/
name/bounds, or a socket from the app) would give level-4 evidence for cooperating toolkits such as
OpenTUI or Textual, which already hold a widget tree. It is optional by design and not built in R3
(ADR 0009).
