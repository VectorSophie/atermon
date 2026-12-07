# Verification

Every operation result says how much is known about what happened, and from which source. Nothing is
promoted to a stronger claim than its evidence, and nothing is retried.

## Levels

| level | meaning | example |
|---|---|---|
| `none` | nothing was sent or checked (a `read` op) | `vim read` |
| `delivered` | the input reached the application | `fzf pick` (it exits; nothing left to look at) |
| `observed` | the screen changed as expected | `vim save`: the "written" message appeared |
| `state` | a recognised screen state holds afterwards | `vim insert` ends in normal mode |
| `external` | something outside the screen confirmed it: a file, or a program such as `git` | `vim add_line` (the file contains the line), `lazygit stage` (`git diff --cached`) |

`atermon actions APP` (or `atermon APP`) shows the strongest level each operation can reach. Ask for a
minimum with `--require LEVEL` (`require=` in Python, `require` in MCP): a run that ends with weaker
evidence fails as `unverified`. The screen alone can lie: `tests/fake_vim.py` shows Vim's "written" message
without writing, so `save` reports `observed` and `add_line` fails its file check.

## Before anything is sent

1. **Compatibility.** The session must run one of the profile's `programs`, started in a recognised way:
   the program itself (`nano notes.txt`), `env NAME=value ... program`, or a script run by an interpreter
   (`python3 app.py`; python, py, node, ruby, perl, bash, sh). Any other command names its own first word
   (`foo nano` is `foo`). With `[app.identify]`, the program's own `--version` output must match a variant the
   operation was written for (Vim and Neovim look alike on screen; the vim profile refuses Neovim). The
   version is asked of the session's own executable (resolved with the session's PATH when it started), with
   the session's environment and directory; if that file changed since (an update), the version is unknown
   and the operation is refused. Otherwise `incompatible`. `--assume-compatible` overrides, and the result
   says so.
2. **Arguments** validate against the operation's schema.
3. **Preconditions** (`requires`, `forbids`) hold on the current screen.
4. **Confirmation.** `destructive` and `authorize` operations need `--yes` (`confirm=True`) on every call.

A failure at any of these says `nothing was sent`.

## Checks

A step `check` reads real state outside the screen:

```toml
{ check = { file = "{file}", contains = "{text}" } }     # read-only; inside the session's directory, ≤ 1 MiB
{ check = { exec = ["git", "diff", "--cached", "--name-only", "--", "{file}"], regex = '\S' } }   # a program, no shell
```

A check proves **this run's** effect, not just a state: it is read once before the operation's first step,
and afterwards it must hold and differ from that reading. A file must match more times than before (a line
already in the file does not prove the append); a program's output must have changed (a file already staged
does not prove the stage). Otherwise the run fails with `check_failed` ("already true before the operation").

Checks poll until they pass or time out (default 3 s): background work lands late. File checks accept only
relative paths without `..`, and a symlink may not lead out of the session's directory. Programs must be
listed in the profile's `tools`. Both kinds need the owner's credential; a caller without it is refused
before anything is sent. Through the MCP adapter, an operation that runs a program (in its own steps or a
nested operation's) needs `--allow-launch`; file checks only read, and are allowed.

## When it fails

The result names the failing step, whether input had already reached the app (`delivered`), and a `next`
hint: a safe step for a person or agent to take, never taken automatically. When input was delivered, the
outcome is uncertain: look at the app before running anything again, because repeating may repeat the effect.

| code | means |
|---|---|
| `incompatible` | another program, or a version the operation was not written for |
| `precondition` | the screen is not in a state the operation starts from |
| `ambiguous` | the target text is visible more than once: pass `nth` or `within` |
| `no_progress` | navigation keys changed nothing (a popup may have the keys) |
| `check_failed` | the interaction ran, the check did not hold |
| `unverified` | it ran, but weaker evidence than `require` asked for |
| `timeout` / `exited` | the app did not reach the expected state, or exited |
