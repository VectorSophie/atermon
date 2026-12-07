# Cross-agent teaching and reuse (nano), 2026-12-07

A small demonstration, not an evaluation: one agent teaches an operation, a different agent and a plain
program reuse it with other values and a different starting screen. Local models only. Script, prompts and
harness: `research/experiments/cross-agent/` (`run.sh`, `teach.txt`, `reuse.txt`) and
`research/experiments/e10-operations/agent.py` (`--prompt`). Lab host, image `atermon-dev:r2`, GNU nano 7.2,
the ghostty build of this branch.

| | who | task |
|---|---|---|
| teach | Agent A: Qwen4-35B-A3B (lab endpoint, use only), MCP with `--teach` | teach `nano add_line(file, text)`: the text becomes the file's new last line, saved, nano still open |
| review | a person | read the candidate, trust it (`profile trust nano --yes`) |
| reuse | Agent B: Qwen3-Coder-30B-A3B (our vLLM), fresh context, MCP without `--teach` | add `- book dentist` to `todo.md`, which it has never seen; **starting screen changed**: cursor moved down, nano's search prompt open |
| script | a Python program (SDK `run_op`, `require="external"`) | add `2026-12-07 reused` to `log.txt` |

The files on disk were read after each phase, independently of what any agent reported.

## What happened

**Teaching, runs 1 and 2** (the prompt prescribed `check = { file = "{file}", contains = "{text}" }`):

- Run 1 (26 turns): the op began with `alt+\`, which is nano's *first* line. Each test put the text after line 1.
  It passed its own check every time: `contains` proves the text is somewhere in the file, not where. The
  check was the one the task prompt gave, so the mistake was in the prompt, not the agent. `candidate-1.toml`.
- Run 2 (9 turns): `ctrl+end`, `enter`, text, save. Correct except for a blank line before the text (see
  below). `candidate-2.toml`.

**Teaching, run 3** (the prompt now gives a check that matches the claim:
`regex = '^{text}\n?\z'`, i.e. the text is the file's last line):

- 35 turns, 3 saves (two refused for invented `wait` fields with a readable error), 1 test: `ok, verification:
  external` with the regex matching once at the end of the file. `candidate-3.toml`, trusted unchanged as
  `nano-as-taught.toml`.
- The agent's summary says it then removed its test line and "restored notes.txt to its original content".
  The file on disk has extra blank lines, so that claim is false. Nothing checked it, and nothing could have:
  it was outside any operation.

**Reuse 1** (`reuse-1.jsonl`, profile as taught):

1. `app_ops` showed `add_line` as available ("state now: unknown"). The profile had no states, so nothing
   could say otherwise.
2. `app_run`: the keys went into the open search prompt, which closed (what each key did there was not
   recorded). The text was typed at the start of line 2 and saved. The check
   failed: `check_failed: todo.md contains /^\- book dentist\n?\z/ 0 time(s)`, "Input HAD reached the app...
   inspect the app and the files before running it again". The report was right, and the file had been changed.
3. Agent B fell back to `terminal_act` with text `"\n- book dentist"`. A raw newline is Ctrl+J, which is
   *Justify* in nano: three lines were joined and saved. It then pressed Ctrl+X (nano exited, against the
   task's instruction), tried to type shell commands into the exited session, and ran out of turns.
   Final `todo.md`: `- book dentist- write report - call the bank - fix bike - book dentist` plus a line `- book dentist`.

**Changes made because of this** (each a separate commit on `product/interface-engine`):

- `act()` / MCP `terminal_act` refuse a newline in typed text, naming the key to use. Operations already
  refused this.
- The `bad_args` hint no longer says "nothing was sent" when earlier steps went out (seen in teaching run 1).
- Review: `nano-reviewed.toml` adds one state, `editing` (`all = ["^O Write Out"]`, the editing screen's
  shortcut bar), and `requires = ["editing"]`. Nothing else was changed, and the blank-line defect was left in on purpose.

**Reuse 2** (`reuse-2.jsonl`, reviewed profile, same changed screen, fresh Agent B):

1. `app_ops`: `add_line ... unavailable: needs editing`. `app_run`: `precondition: needs editing (now: no
   known state); nothing was sent`.
2. Agent B left the prompt (`ctrl+t`, then `ctrl+v`, which in that prompt jumps to the last line). It tried
   `"\n- book dentist"` again and was refused before anything was sent. It then used `enter` and the text,
   and saved.
3. It did not go back to the operation once nano was in the editing state; it finished with raw keys. Its
   claim ("added at the end ... saved") matches the file except for a blank line before the new line, which
   came from its own `enter`.

**Script** (`script-1.json` with the profile as taught, `script-2.json` reviewed): both `{"ok": true,
"verification": "external"}`. `log.txt`: `2026-12-01 started`, a blank line, `2026-12-07 reused`.

## Reading it

- Teaching and reuse across agents worked when the starting screen was the one the op was taught from (the
  script, different file and text). It did not work for Agent B from a changed screen. Without states, the op
  ran and damaged the file, and the check reported that honestly. With one reviewed state, the op refused
  before sending anything.
- A check proves only what it tests. `contains` could not tell the first line from the last. The last-line regex
  could, and caught reuse 1. Neither catches the blank line: a regex demanding a non-blank line before the
  text (`(?:\A|[^\n]\n){text}\n?\z`) would. External verification is only as relevant as the check behind it.
- Agents' own claims about what they did afterwards (run 3's "restored", reuse 2's "verified") were partly
  wrong or rested only on the screen. The files are the record.
- Known defect in the taught op, unfixed: on a file that ends with a newline, `alt+/` lands on nano's empty
  last line, and `enter` then adds a blank line before the text.

Spend: about 4 minutes of model time across the five agent runs (sum of `elapsed_s`: 153 + 8 + 55 + 15 + 9 s
of agent time; tokens in each log's summary line), on the lab's GPUs. Our vLLM (GPU 0) ran from 12:22 to 12:33
and was stopped. No external services.
