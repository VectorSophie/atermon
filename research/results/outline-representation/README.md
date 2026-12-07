# Interface representations: rows, elements, outline

Question: does a compact interface outline tell a reader where the focus is more reliably than rows or
rows plus elements, and at what size?

Method: `research/experiments/outline-representation/compare.py`, on the lab (atermon-dev image, ghostty
engine, 100x30). Same 12 scenarios and targets as the `select` benchmark. Each app is observed before and
after `select` moves its highlight to the target; after a successful select, the target is ground truth.
A view "identifies the focus" when exactly one line or element is marked as the focus (or, without a
learned focus style, exactly one is highlighted) and it holds the target. Tokens: cl100k. Measures views,
not agents: no model read them.

| view | focus identified (10 completed selects) | wrong but unambiguous | tokens, all 12 apps |
|---|---|---|---|
| `brief` (rows) | 0 | 0 | 5,500 |
| `normal` (rows + elements) | 4 | 0 | 7,590 |
| `outline` | 7 | 0 | 2,966 |

Per app (`results.json`; each view saved as `APP.{before,after}.{brief,normal,outline}.txt`):

- outline only: gum (a `>` marker, no colour), ranger, nnn.
- both: fzf, fzf offscreen, whiptail, lazygit.
- neither: dialog and mc (a button bar or menu bar drawn in the same colour as the selection: the
  outline says "in the focus style (several are: which one has focus is not known)"), htop (several rows
  share the style).
- not scored: mc without `nth` (two panels list the same file: `select` reports `ambiguous`), lazygit with
  its first-run popup (`no_progress`).

Two defects found and fixed during the run: the first version marked every line in the learned style as
"focus" (dialog's buttons, mc's menu bar), and it ignored marker rows (gum). The table is from the fixed
version; the earlier run is not kept.

Limits: one run, one engine, one size; the focus is known only after `select` has run in the session
(before it, a single highlight is labelled "likely the selection: not confirmed"). Agent success with the
outline is not measured here.
