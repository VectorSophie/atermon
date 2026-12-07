# Application profiles

A profile is what Atermon knows about one application: how to recognise its screens (**states**) and how to do
things in it (**operations**). Profiles are TOML files a person can read, review and diff. Running one needs no
LLM. Examples: `profiles/claude.toml` (taught by an agent, then reviewed), `profiles/lazygit.toml`,
`profiles/vim.toml` (hand-written), `tests/profiles/menu.toml` (the test fixture).

```sh
atermon profile install profiles/lazygit.toml   # added as an untrusted candidate
atermon profile show lazygit --candidate         # read what it does
atermon profile trust lazygit --yes              # promote it: now `atermon lazygit ...` runs it
atermon lazygit                                  # the operations, and which are available right now
atermon lazygit stage README.md                  # run one; exit status 1 when it fails
```

Python: `lg = atermon.app("lazygit"); lg.stage(file="README.md")`. MCP: `app_ops`, `app_run`.

## Where they live, and trust

`$ATERMON_APPS`, else `$XDG_CONFIG_HOME/atermon/apps` (`~/.config/atermon/apps`, `%APPDATA%\atermon\apps`):

| path | what | runs |
|---|---|---|
| `NAME.toml` | installed (trusted) | by default |
| `candidates/NAME.toml` | candidates: installed files, agent-taught (`app.save`), compiled demonstrations | only when asked (`--candidate`, `candidate: true`) |
| `demos/APP/OP-N.json` | recorded demonstrations (mode 0600) | never; input to the compiler |

Nothing the terminal shows ever becomes a profile. An agent can *propose* operations (`app_teach`), a
demonstration can be *compiled*, but both land as candidates; a person trusts them. An imported profile is a
candidate too. `atermon profile trust` prints what the profile can do (effects, programs it runs) first.

## Format

```toml
[app]
name = "lazygit"                       # lowercase, digits, - and _
description = "lazygit, the git terminal UI"
command = ["lazygit"]                  # how to start it
programs = ["lazygit"]                 # program names that identify its sessions
tools = ["git"]                        # the only programs exec/check steps may run (besides command[0])
tested_with = ["lazygit 0.44.1 on Ubuntu 24.04, 100x30"]
provenance = ["authored by hand", "stage: compiled from 2 demonstration(s)"]
limitations = ["the first-run popup must be closed first"]

[app.identify]                         # optional: the program's own report of what it is
args = ["--version"]                   # default
variants = { lazygit = 'version=\d+\.\d+' }   # name = regex on the output

[states.files]                         # a state: conditions on the visible screen
all = [{ regex = '\[2\].Files' }]      # every one must hold
any = ["Files"]                        # at least one (text or { regex = ... })
none = ["Commit summary"]              # none may hold
rows = [0, -1]                         # optional: only these rows (negative counts from the bottom)

[ops.stage]
description = "Stage a file from the Files panel"
effect = "change"                      # read | navigate | input | change | submit | destructive | authorize
params.file = { description = "path as shown", pattern = '[^\s]+' }
requires = ["files"]                   # states that must hold before anything is sent
forbids = []                           # states that must not
steps = [
  { select = "{file}", within = "Files" },
  { keys = ["space"] },
  { check = { exec = ["git", "diff", "--cached", "--name-only", "--", "{file}"], regex = '\S' } },
]
verify = { text = "..." }              # optional: must hold afterwards (verification "state")
variants = ["lazygit"]                 # optional: only on these identified variants
via = "command"                        # optional: say so when an op uses the program, not the interface
```

**Parameters** (`params.NAME`): `type` (`string`, `integer`, `number`, `boolean`), `description`, `values`
(enum), `default`, `pattern` (whole-value regex), `min`/`max`, `max_len` (default 4096), `multiline`. Order is
kept: positional CLI arguments fill them in order. Values never contain control characters (unless
`multiline`, and never in a `text` step). Every declared parameter must be used by a step.

**Templates**: `{name}` in step strings; `{{` and `}}` are literal braces. State and wait regexes are never
templated. In a `check` regex a value is inserted as literal text (escaped).

**Steps** (exactly one action each):

| step | does | modifiers |
|---|---|---|
| `keys = ["ctrl+u", "enter"]` | named keys (as in `atermon send`: enter, esc, up, ctrl+c, f5, ...) | `repeat` |
| `text = "{msg}"` | types text (no newline) | |
| `paste = "..."` | bracketed paste when the app enabled it | |
| `click = "OK"` | clicks visible text (mouse) | `nth` |
| `select = "{item}"` | moves the app's own focus onto the text (see below); never presses Enter | `nth`, `within`, `next`, `prev` |
| `wait = { ... }` | until a condition holds: `text`, `regex`, `gone`, `state`, `not_state`, `change`, `quiet_ms`, `exit` | `timeout_ms` |
| `expect = { ... }` | like wait, but checked once | |
| `read = { rows, after, before, inclusive, history }` | returns text: below the **last** line matching `after`, above the next line matching `before` | `into` (name in `returns`) |
| `exec = ["git", "add", "--", "{file}"]` | runs a program from `tools`, no shell, owner only | `into`, `timeout_ms` |
| `check = { exec = [...], regex = '...' }` or `{ file = '...', contains = '...' }` | external verification: read before the operation and after; passes only if it holds and changed (more matches in the file; different program output). Polled until `timeout_ms` (3 s) | `timeout_ms` |
| `op = "prompt"` | another operation of the same profile (not a stronger one) | `args = { text = "{text}" }` |

Any step can carry `when = { ... }` (skipped unless the condition holds) and `timeout_ms`.

## Running: what is guaranteed

- **Compatibility first**: the session must run one of `programs`; with `[app.identify]`, the program's own
  `--version` output must match a variant (Vim and Neovim look alike on screen: the vim profile refuses
  Neovim). Otherwise `incompatible`, nothing sent. `--assume-compatible` overrides, and the result says so.

- **Before sending anything**: the op exists, arguments validate, `requires`/`forbids` hold. A failure here
  says `nothing was sent`.
- **Effects** are ordered; `destructive` and `authorize` need explicit confirmation on every call (`--yes`,
  `confirm=True`, the MCP adapter's `--allow-confirm`). Programs (`exec`, `check`) need the owner and are
  offered to agents only with `--allow-launch`.
- **Verification** is reported, never assumed: `none`, `delivered`, `observed`, `state`, `external`.
  `--require external` (`require="external"`) turns anything weaker into a failure (`unverified`);
  `atermon APP` shows the strongest level each operation can reach.
- **No retries.** If a step fails after input reached the app, the result says so (`delivered: true`) and
  stops: whether the app acted is unknown until someone looks.

## `select`

`select` finds the target text, presses the navigation keys (default down/up) and watches which highlight or
pointer moves. The one that moves is the focus, and its style is remembered for the session. It reverses when
it overshoots, and stops when nothing moves (`no_progress`, e.g. a popup scrolls instead), when the text is
visible several times (`ambiguous`: use `nth`, or `within = "Panel title"`), or after `max_keys`. It never
presses Enter, and works without knowing the app (E10 C: 10 of 12 real-app cases, the 2 others stopped
correctly).

## Learning by demonstration

```sh
atermon learn lazygit                                         # start recording (anyone's input: attach, send, an agent)
#   ...do the task once by hand...
atermon learn lazygit --stop --app lazygit --op stage --param file=README.md --effect change
```

The compiler turns the recording into a candidate: values you name become `{file}`; navigation that ended on
a named value becomes `select = "{file}"` (so it works when the list changes); text that differs between two
demonstrations becomes a parameter; waits come from the states or text that appeared. One demonstration gives
weak waits (it says so in its notes); a second one with other values fixes them. If the demonstration does not
show how a named value is chosen (it was already selected), compiling fails rather than producing an operation
that ignores its argument.

## Teaching by an agent

With `atermon-mcp --teach`, an agent gets `app_teach` (save candidate operations as TOML) and `app_record`.
It tests them with `app_run candidate=true`. The result is still a candidate: E10's taught Claude Code profile
needed three review repairs before it was reliable (see `profiles/claude.toml` provenance).
