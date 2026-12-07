# R6 report: terminal intelligence and programmable interfaces

Branch `r6/interfaces`. Decision record: ADR 0012. Format: `docs/profiles.md`. Prior art: `research/notes/r6-operations.md`.
Evidence: `research/results/r6/` (E10). Spend: `research/results/r6/resources.md` (USD 0, 0.8 GPU-hours).
Marks: **[tested]** we ran it and checked the outcome independently; **[run]** we ran it, outcome as reported
by Atermon; **[src]/[doc]** read in source or docs. All model runs used local models; sample sizes are small
and are given with every number.

## 1. What Atermon is now

A runtime that makes existing terminal applications **programmable**: persistent sessions, an observation
model that says what is on screen and how it knows (R3), and, new in R6, **operations**: reusable,
parameterised, checked actions per application, stored in reviewable profiles and callable from the CLI
(`atermon claude chat "..."`), Python (`atermon.app("claude").chat(text=...)`) and MCP (`app_ops`, `app_run`)
with no LLM at run time. It is not a web terminal, remote shell or multiplexer. Interface priority: CLI >
SDKs > MCP > profiles > remote.

## 2. What was removed

- From the default build: the browser client, the web server, share links (now the `web` cargo feature).
  Release binaries have none. Dependencies 98 → 65; binary 11.49 → 11.79 MB (ghostty; operations added more
  than web removed), alacritty 9.43 MB; no TCP listener on Unix; idle RSS about 7–7.7 MB **[tested]** (E10 F,
  `footprint.jsonl`).
- Human takeover is native `atermon attach`; the browser's "Take control" exists only in web builds.
- Kept, behind the feature: R2's shares and browser tests (`--features web` in CI and the full suite), because
  they remain the only way to view a session from a phone.

## 3. What external projects taught us

Details and revisions: `research/notes/r6-operations.md`, `research/revisions.md` (26 repositories).
- **OpenAdapt** [doc] reached the same core conclusions independently: compile demonstrations into
  deterministic replays, no retry after an uncertain write, report how each write was checked. It is the
  closest prior art; we do not claim the idea is new.
- **AWM, Voyager** [src]: skill/workflow libraries, but induced and verified by a hosted LLM, and reused as
  prompt text (AWM) or retrieved by embedding (Voyager). We kept their parameterisation idea and refused the
  model-as-verifier part.
- **DroidBot, AALpy** [src/doc]: exploration builds transition graphs; active learning needs resets and an
  equivalence oracle that live TUIs lack.
- **terminal-control semantic protocol** [doc]: the right shape for app-declared semantics (opt-in socket,
  roles, focus, untrusted snapshots), but one framework today. **TUI frameworks** [src]: none we read exposes
  accessibility data. So derived and observed semantics are the general path.
- **AccessKit / UIA** [src/doc]: the action vocabulary (Focus, Click, Expand, SetValue, ScrollIntoView) that
  `select`, `click` and operations approximate.
- **carapace, fig** [doc]: CLIs can describe themselves; that is better evidence than scraping help screens
  for `via = "command"` operations (not yet imported).
- **tui-test** [doc]: text locators plus auto-waiting, the model our steps follow.

## 4. Perception

R3's model is unchanged (elements, refs, evidence levels `physical`/`derived`/`heuristic`/`app`, progressive
`detail`). R6 added two things:
- **Focus from interaction.** `select` learns which highlight is the focus by pressing a key and seeing what
  moves, remembers that style per session, and treats pointer glyphs (`>`, `❯`, `▶`) as candidates. E8 had shown
  static rules find the selection 4/10, interaction 10/10.
- **Scoping.** `within` limits a search to a box by its title (lazygit's Files panel).

Experiment A (rebuilding an app's interface model from the screen alone) was **not run as a separate
experiment** in R6; its observation side is R3/E8's evidence. Experiment B (interaction-derived knowledge) is
covered by C below: focus learned from movement is what makes `select` work on unseen apps.

## 5. Discovery and teaching

- **Discovery:** `atermon APP` (or `app.describe`, MCP `app_ops`) lists operations with JSON Schemas, effect,
  whether confirmation or programs are needed, and whether each is **available now** given the screen's states
  and why not.
- **Teaching by an agent** **[run]**: Qwen4-35B-A3B (local), through MCP with `--teach`, against an unmodified
  Claude Code 2.1.336 (backed by our local vLLM, no internet route). Run 1 hung on an unbounded wait (fixed:
  waits capped at 120 s). Run 2 looped: 80 turns, 1.5 M prompt tokens, 31 saves of an identical profile (fixed:
  saves now report what changed or "NOTHING CHANGED"). Run 3: 40 turns, 480k prompt tokens, 3 states and 5
  operations, each tested by the agent.
- **Review found three defects** before the profile was reliable: `status` returned nothing; a long prompt's
  Enter was swallowed by Claude Code's paste detection; leftover input from another client was merged into a
  new prompt. All are recorded in `profiles/claude.toml` provenance. **An agent's own testing was not enough.**
- **Teaching by demonstration** **[tested]**: `atermon learn` records any client's input; the compiler names
  parameters, turns navigation that ended on a named value into `select`, and derives waits.

## 6. Storage and reuse

- Profiles are TOML files in the user's profile directory; agent-taught, compiled and imported ones are
  **candidates** until `atermon profile trust`. Terminal output never becomes a profile.
- **Reuse without an LLM** **[tested]**: `atermon claude prompt/read/status/chat`, `examples/claude_ops.py`, and
  the cancel refusal (needs confirmation) all worked in a fresh session.
- **Reuse by a different agent** (E10 E, Qwen3-Coder-30B-A3B, task: ask Claude Code what `app.py` does,
  3 runs per condition) **[run]**:

| condition | correct | turns | prompt tokens | tool schema |
|---|---|---|---|---|
| operations | 1/3 | 2–3 | 4.5–7.2k | 6,034 chars |
| low-level tools only | 1/3 | 4–9 | 9.9–25.4k | 4,643 chars |
| operations, addendum (after adding `chat`) | 3/3 | 3 | 7.2–7.9k | 6,034 chars |

  Failures with operations: the agent ran `prompt` but not `read`, then invented an answer ("Flask"). With
  low-level tools: shell commands typed into Claude Code's input, then a guess. In the addendum the agent
  still used `prompt` + `read`, not the new `chat`, so the improvement is **not attributable** to the change;
  n=3. Fewer turns and tokens with operations is consistent across all 9 runs; higher success is not shown.
- **Break-even** (tokens only): teaching run 3 cost 480k prompt tokens; each reuse saved about 10–13k against
  low-level tools (means 5.4k / 7.7k vs 18.1k). That is roughly **40 agent reuses** for run 3 alone, about
  **180** counting the failed run 2 as well. A program or script reusing an operation costs no tokens at all,
  which is the stronger argument, but the human review time is not in these numbers.

## 7. Automatic vs agent-assisted learning

| mode | built | result |
|---|---|---|
| hand-written profiles | yes | lazygit, vim: 14/14 independent checks incl. refusals **[tested]** |
| demonstration → compiled op | yes | 16/16 vs 4/16 for a literal macro (gum, fzf, whiptail, dialog; changed item, order, length), 0 false successes **[tested]** |
| agent-assisted teaching, human review | yes | Claude Code profile usable after 3 review repairs **[run]** |
| autonomous exploration | **no** | brief forbids unrestricted key exploration on live sessions; no resets or oracle |
| automatic synthesis without review | **no** | candidates are never trusted automatically |

## 8. Verification

Every run reports one of `none`, `delivered`, `observed`, `state`, `external`, and on failure whether input
reached the app. Nothing is retried; only read-only `check` programs poll. Operations with an independent check
(lazygit `stage`/`commit` via `git`, vim `save` via the file) report `external`. Evidence that this matters:
- lazygit's `git add` lands after the screen updates: a single check failed; polling fixed it.
- E10 G: nvim with the vim profile reported every operation `ok`, each step's own claim held, and the file was
  still wrong (`nostartofline` put the cursor elsewhere). Only the external check saw it. **Screen-level success
  is not task success.**

## 9. What works without an LLM

Everything at run time: profiles, operations, `select`, demonstrations and their compiler, discovery, the
CLI/SDK/MCP surfaces, verification. LLMs were used only as clients (teaching and reuse experiments). No model
is in the runtime, the compiler or replay.

## 10. Applications demonstrated

- **Claude Code 2.1.336** (priority demonstration): taught by Qwen4 (session 1), reused by Qwen3-Coder and by a
  plain Python program and the CLI (session 2, fresh instance). Profile `profiles/claude.toml`.
- **lazygit 0.44.1**: `stage` (interface, `select within "Files"`), `stage_cli` (via command), `commit`, `status`;
  externally checked with git.
- **vim 9.1** (`vim.basic`): insert, append_line, goto, save (checked), quit (destructive), read.
- **`select`** on fzf, gum, dialog, whiptail, mc, ranger, nnn, htop, lazygit: 10/12 cases reached the target
  (5 with an independent check); mc without `nth` stopped `ambiguous`, lazygit with its first-run popup open
  stopped `no_progress`. Both refusals are correct **[tested]**.
- **Unseen apps** (E10 G, harness frozen in commit ece022f before its first run): tig, ncdu, yazi; and nvim
  run with the vim profile as a "changed app".

## 11. Generalisation (E10 G)

| app | result | after fix (addendum) |
|---|---|---|
| tig (unseen) | 3/3 correct, checked | 3/3 |
| ncdu (unseen) | **3 false successes**: the demonstration started with the item already selected, so the compiled op had no navigation and ignored its argument | the demonstration is now **refused at learning time** (unused parameter) |
| yazi (unseen) | 0/3, all `ambiguous` (names repeat across panes): failed safely | unchanged |
| nvim with vim profile (changed app) | every op `ok`, file wrong | unchanged (needs a profile change, not a runtime one) |

The mechanism generalises to apps that show one focus in one list. It does not yet handle apps that repeat
the focused name in several panes without box titles, and it cannot tell that a "compatible" app behaves
differently unless an external check exists.

## 12. Limitations

- Small samples throughout (n=3 per agent condition); no success-rate claim is established.
- Claude Code answers taller than the screen cannot be read (alternate screen, no scrollback); `ask` uses
  `claude -p` instead, and says so (`via = "command"`).
- Agents fabricate: skipping `read` and inventing an answer happened in 2 of 6 operations-condition runs and in
  the low-level condition. Operations reduce the steps where this can happen; they don't prevent it.
- Profiles break when apps change; there is no automatic repair, by design.
- `select` needs visible text and up/down-style navigation; trees, grids and wrap-around lists are partly handled.
- Windows: operations were not re-tested on Windows in R6 (unit tests and clippy only).
- Experiment A was not run separately.

## 13. Costs

USD 0 external. 0.80 GPU-hours (our vLLM on GPU 0); the lab's shared Qwen4 endpoint used, not counted as ours.
Local tokens: 1.98 M prompt (teaching), 94k (reuse). Details: `research/results/r6/resources.md`.

## 14. Next steps

1. More apps and a second taught profile by a different model, to measure teaching variance.
2. Import carapace/completion specs as evidence for `via = "command"` operations.
3. Optional reader for the terminal-control semantic protocol (evidence level `app`).
4. Profile tests (`atermon profile test`) that replay recorded fixtures, so app updates are caught early.
5. Larger reuse study (n ≥ 10 per condition, more tasks) before claiming success-rate gains.

## Unsuccessful approaches (kept for the record)

- Static focus rules (largest highlight, inverse video): wrong on F-key bars and diff colours; replaced by
  movement.
- Typing a prompt and Enter in one burst to Claude Code: Enter swallowed. `ctrl+u` to clear input: clears one
  line only. Both replaced (wait for redraw; require an empty box).
- Pressing lazygit's panel number to focus Files: switches tabs when already focused. Removed.
- A single external check right after input: raced lazygit's background `git add`. Replaced by polling.
- Teaching without "nothing changed" feedback: 31 identical saves.
- Unbounded agent waits: a teaching run hung for the whole session.
- Recording read the screen after a 60 ms quiet only: with back-to-back input, the focus was sometimes read
  before the app moved, so navigation was not compiled into `select`. The final full suite caught it (on
  both engines); recording now waits for a new revision first. E10 D's demonstrations were recorded with
  the old code and all compiled correctly, so its results stand.
- whiptail/dialog `--notags` in benchmarks: hid the items from both screen and test. Numeric tags used.

## GO / NO-GO

| capability | verdict | why |
|---|---|---|
| declarative operations and profiles | **GO** | 14/14 checked; reusable by CLI, SDK, MCP with no LLM |
| `select` generic navigation | **GO** | 10/12 reached (5 independently checked, none wrong), 2 correct refusals |
| demonstration → operation | **GO** | 16/16 vs 4/16; the false-success path found by G is now refused |
| agent-assisted teaching with human review | **GO (with review)** | worked, but needed 3 repairs; candidates stay untrusted |
| operations for agents (cost) | **GO** | fewer turns and tokens in all 9 runs |
| operations for agents (success rate) | **not established** | 1/3 vs 1/3, then 3/3 not attributable |
| autonomous exploration | **NO-GO** | not safe on live sessions; no resets/oracle; not built |
| automatic synthesis/promotion without review | **NO-GO** | false successes (ncdu), looping, fabricated answers, defects an agent's own tests missed |
