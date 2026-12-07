# Teaching

Three ways to give Atermon an operation, all ending in the same place: a **candidate** in
`$ATERMON_APPS/candidates/` (default `~/.config/atermon/apps/candidates/`) that runs only with `--candidate`
until you review it and run `atermon profile trust APP`. Nothing is promoted automatically, and terminal output
never becomes configuration.

## Write it

A profile is a TOML file: [format](profiles.md#format). `atermon profile validate FILE` checks it, and
`atermon profile install FILE` installs it as a candidate.

## Demonstrate it

```sh
atermon learn lazygit                                         # start recording (anyone's input: attach, send, an agent)
#   ...do the task once by hand...
atermon learn lazygit --stop --app lazygit --op stage --param file=README.md --effect change
```

The compiler turns the recording into a candidate:

- values you name become parameters (`{file}`); navigation that ended on a named value becomes
  `select = "{file}"`, so it works when the list changes (one demonstration was right 16/16 times when the
  item, order or list length changed; replaying the keys, 4/16);
- text that differs between two demonstrations becomes a parameter;
- waits come from the states or text that appeared.

While recording, each input is matched to the screen change it caused: the recorder waits for the app to
react before reading the screen, ignores rows that change by themselves (clocks, counters, learned at
`learn` start), and counts a moved highlight as a change. `--stop` lists inputs that showed no change, so
you can review those steps.

One demonstration gives weak waits (the notes say so); a second one with other values fixes them. It must use
other values: demonstrations that typed the same values count as one, because they cannot show which text
depends on the value. A line holding a cursor position, count or clock (`1:12`, `6/6`, `12:30`) never becomes
a wait; a status bar such as `1:12 * [notes.txt]` changes with the value and the file. If the
demonstration does not show how a named value is chosen (it was already selected), compiling fails rather
than producing an operation that ignores its argument. A working example: [`examples/teach.sh`](../examples/teach.sh).

## Let an agent teach it

With `atermon-mcp --teach`, an agent gets `app_teach` (save candidate operations as TOML) and `app_record`
(demonstrate). It tests them with `app_run candidate=true`. The result is still a candidate: the Claude Code
profile an agent taught needed three repairs in review (see the provenance in `profiles/claude.toml`).

## Review

`atermon APP --candidate` lists a candidate's operations with effect, steps and provenance. Check that
destructive steps are marked `destructive`, that checks read real state (a file, `git status`), and that
every parameter is used. Then `atermon profile trust APP`.
