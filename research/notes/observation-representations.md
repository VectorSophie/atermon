# Observation representations (R3, experiment E8)

Question: what should an agent read to understand a TUI screen and act on it, and what does it cost?
Experiment: `research/experiments/e8-agent-observation/` (`eval.py`, `summarize.py`). Results:
`research/results/r3/e8-{ghostty,alacritty}.json`, tables in `e8-summary.md`. 17 scenarios on both
engines, 100x30, tokens counted with tiktoken 0.8.0 (o200k_base and cl100k_base, which differ by about 1%
for these texts).

**These are measurements of representations, not of agents.** No model was prompted. "The selected item is
inside a highlight element" is a property of the data an agent would receive; whether a given agent uses
it well was not measured.

## Representations compared

| name | what it is |
|---|---|
| `text` | `screen.get` text rows (the R1 baseline) |
| `view` | `observe {render: true}`: numbered rows, blank runs collapsed, then elements with refs and evidence |
| `observe_json` | the same observation as JSON (rows, elements) |
| `styled_text` | rows with inline SGR-like markup per style change |
| `spans_json` | `observe {spans: true}`: run-length spans plus a style dictionary |
| `vt` | the VT snapshot (what a renderer needs) |
| raw PTY bytes | what the app wrote for one key press (agents reading the stream would see this) |

## Size (ghostty; alacritty within a few percent except `vt`)

Median ratio to plain text, o200k tokens: **view 2.30**, styled_text 2.69, observe_json 4.53,
spans_json 5.88, vt 9.50 (alacritty's simpler serializer: 5.93). Per scenario the view costs 1.1x text
on dense screens (btop, bash) and up to 4x on nearly empty ones (w3m, fzf), where the element list
dominates a short screen. Absolute: htop 803 → 1251 tokens; lazygit 465 → 724; fzf 32 → 111.

JSON is the wrong format for a model: the same information costs about twice the view. Spans are for
programs (renderers, test assertions), not prompts. Raw VT is never worth reading.

## Does the representation show what is selected?

Ground truth for 10 scenarios (fzf, dialog, whiptail, htop, mc ×2, vim, nvim, lazygit, yazi): the item
the app considers current, known from the scenario setup.

| check | ghostty | alacritty |
|---|---|---|
| plain text shows the selection at all (a `>` marker or similar) | 3/10 | 3/10 |
| the item is inside a `highlight` element | **10/10** | **10/10** |
| "the highlight with the rarest background is the selection" | 4/10 | 4/10 |
| after one key, the highlight moved (or extended) to the expected item | **10/10** | **10/10** |

Plain text is not enough for 7 of 10 menus: the selection exists only as colour. Highlights capture it
every time, but there is usually more than one (htop: 5, yazi: 6, mc-color: 5: tabs, headers, the parent
directory, status lines), and no static rule picks the right one; the rarest-colour rule fails on
dialog (item and OK button share a colour), htop (the sort column shares the row colour), mc, nvim, yazi.
What works is **change**: press a navigation key, observe `since_last`, and the highlight that moved is
the selection. The diff reports it as a new element plus the old ref in `gone:`; that is why `since_last`
reports elements and not only text rows. In vim/nvim visual mode the old highlight stays (the selection
extends), which the diff also shows correctly.

## After one key (ghostty, 11 scenarios, o200k tokens, summed)

| what the agent reads | tokens | shows the selection change |
|---|---|---|
| the full text again | 3490 | no for 8/11 (colour only) |
| changed text rows only | 235 | no: 6 of 11 keys changed **no text at all** (dialog, whiptail, htop, vim, w3m...) |
| `view` with `since_last` | **1076** | yes (new highlight + `gone: @old`) |
| raw PTY output of the key | 4822 (lazygit alone 3383) | only as escape sequences |

A text-only diff is cheapest and wrong: it says "nothing changed" when the selection moved. The view diff
costs about a third of re-reading the screen and carries the change.

## Latency

`observe` + render: median 1.2–1.7 ms per call (max 4 ms, htop/btop), `screen.get` text 0.3 ms
(ghostty), on the lab host. Cheap enough to observe after every action.

## Fragile cases, measured

- **Prose that looks like UI** (`adversarial-text`: a file containing `[x] done`, `F1Help  ^X Exit` and a
  line of inverse text): 2 checkboxes and 2 keys (heuristic) and 1 highlight (derived, true: it *is*
  inverse). They are labelled heuristic, and a prompt-injection line in the same file is just text; the
  MCP adapter prefixes all output as untrusted.
- **Key labels run together**: htop's bar is `F6SortBy` and `F7Nice -`; the heuristic reports "Sort" and
  "Nice". The key is right, the label is truncated.
- **Panels from a colour fill**: fzf's gutter produces a `region` one column wide.
- **btop**: dense graphs and no highlights; the view is just text plus 10%.
- Continuous redraw (htop, btop) makes `since_last` diffs include meter rows; refs whose cells did not
  change keep their numbers.

## Recommendation

Default for agents: `view` once, then `view since_last` after each action. Use `find` for "where is X"
instead of reading the screen. Use spans/JSON only for programs.
