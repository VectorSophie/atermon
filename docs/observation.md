# Observation

What Atermon reads from a screen, and how much each part can be trusted.

## The foundation: cells

A terminal engine (libghostty-vt; alacritty_terminal on Windows) turns the application's output into cells:
text, colours, attributes, cursor, modes. Everything else is computed from these cells at a **revision**: a
counter that moves whenever the screen changes. Input can be guarded with the revision it was decided on, so a
screen that changed in the meantime refuses it instead of receiving keys meant for something else.

## Views

`atermon observe SESSION --detail LEVEL` (`observe(detail=...)` in Python, `terminal_observe` in MCP):

| detail | gives | for |
|---|---|---|
| `brief` | rows of text | command lines, logs |
| `normal` | numbered rows, then elements with refs (`@N`) | acting on specific things |
| `full` | normal, plus every styled run (exact colours, attributes) | inspecting a busy region (`--rows TOP,BOTTOM`) |
| `outline` | panels with their lines, the focus, visible key hints, available operations | full-screen apps, in few tokens |

`since_last` returns only rows changed since your previous observe. `atermon show` prints the plain screen.

In Python, the view is in `observe(...)["view"]` (giving `detail` implies `render=True`), and
`outline(session)` returns the outline as text. The rows are always in `["text"]`; `["rows"]` is their count.

## Elements and evidence

Each element says how it was found:

- `physical`: cells as they are.
- `derived`: deterministic from cells: a run whose background differs from its surroundings (`highlight`),
  same-background blocks (`region`), box-drawing geometry (`box`, with its title), a row of highlights (`bar`).
- `heuristic`: a text pattern that usually means something: key hints (`F1 Help`, `^X Exit`, `[q] quit`),
  checkboxes and radio buttons.
- `app`: the application said so: OSC 133 prompts, OSC 8 links.

A `highlight` means "background differs", never "selected". Which highlight is the focus is learned by
watching what moves when navigation keys are pressed (`select`), and remembered for the session.

## The outline

Real output, for the test fixture `tests/menu_app.py` after `atermon select menu delta` (window title omitted):

```
session s1 · 80x24 · full-screen
▸ Items  [panel r2-9]
  alpha
  bravo
  charlie
  delta  ← focus (seen moving with navigation keys)
  echo
  foxtrot
outside panels:
  Menu demo
  [x] verbose [ ] dry run
  status: ready selected=3
keys shown on screen (not verified to work): F1 Help · F5 Refresh · F10 Quit
profile menu · state: list
  cancel() unavailable: needs confirm
  choose(item) available
  delete(item) available · needs confirmation
  status() available
  toggle() available
  touch(name) available
```

Panels nest by containment; long lists are shortened around the focus; repeated lines are counted. The focus
label says how it is known:

- `focus (seen moving with navigation keys)`: exactly one line in the style that moved.
- `in the focus style (several are: which one has focus is not known)`: a button bar or menu drawn like the
  selection.
- `highlighted (likely the selection: not confirmed)`: one highlight, nothing seen moving yet.

On 12 real applications, the outline identified the focus after `select` in 7 of 10 cases (rows plus
elements: 4), never named a wrong item, and used about 40% of the tokens of the element view
([evaluation](evaluation/README.md)).

## Limits

An application is understood only as far as its screen shows. Focus shown only by a cursor or by bold text is
not detected as a highlight. A text condition hides focus shown only by colour. Rows that change by
themselves (clocks, spinners) are noise until they are learned.
