# Release readiness: the complete stack (2026-12-07)

Nothing has been merged, tagged or published. This report covers the stack as it stands. Levels used below:
**tested** (ran, here or on the lab host), **CI** (GitHub-hosted job, result read once), **expected**
(from source, not run).

## The stack

| PR | branch → base | contents | CI |
|---|---|---|---|
| #1 | r1/runtime → main | runtime, protocol `atermon/0`, R0 research | earlier rounds |
| #2 | r2/product → r1/runtime | packaging, shares, browser tests | earlier rounds |
| #3 | r3/agent → r2/product | observation model, refs, act, MCP | earlier rounds |
| #4 | r4/eval → r3/agent | agent evaluation and the fixes it forced | earlier rounds |
| #5 | r5/alpha → r4/eval | native Windows, CI on three OSes, packaging, `0.1.0-rc.1` | earlier rounds |
| #6 | r6/interfaces → r5/alpha | operations, profiles, learning, `web` optional | Linux, macOS, Windows pass (`b1a3ffd`) |
| #7 | product/interface-engine → r6/interfaces | compatibility, `require`, file checks with baselines, outline, the fixes below | see "Platform results" |
| #8 | product/restructure → product/interface-engine | docs by task, README, research archived, `profile check`, this report | Linux only (no `platforms` label) |

They merge in order (#1 first); each is based on the previous one. `0.1.0-rc.1` was prepared in #5 but never tagged.
Operations, profiles, teaching and the outline (#6–#8) are in no release.

## Review of this round

| area | result |
|---|---|
| Compatibility enforcement | Fixed: identification ran `--version` in the daemon's directory with a 3 s limit and could be stale. It now runs in the session's directory, with the session's own binary on Linux (`/proc/PID/exe`) and a 10 s limit; the cache key includes the identify rules. Limitation: a program is matched at `argv[0]`, or at `argv[1]` after any `argv[0]` (meant for `python3 app.py`), so `foo nano` counts as nano. |
| Verification permissions | Confirmed: checks (program and file) need the owner's credential and are refused before anything is sent. Fixed: a file check could follow a symlink out of the session's directory. Fixed: the MCP adapter's `--allow-launch` gate read only an operation's own steps, so a program run by a nested operation passed it; nested operations are now included (test fails without the fix). |
| Outcome claims | Fixed: a check that already held before the operation counted as proof. Each check is now read before the first step; afterwards it must hold and differ (more file matches, or different program output). Tests: pre-existing text fails, as does an editor that shows "written" without writing. Fixed: the advertised ceiling (`verifies`) disagreed with runs (`select` then Enter showed `observed`, runs report `delivered`). It is now computed the way a run computes it, and input after a check clears `external`. |
| Recording attribution | Confirmed with tests: an input is credited with a change only if a non-volatile row or a highlight changed; volatile rows are learned at `record.start`. Limitation: a highlight on a row that changes by itself can still be credited to the last input. |
| Profile trust | Confirmed: `app.save` and `learn` write candidates only; candidates run only with `--candidate`; `profile trust` shows the summary and needs `--yes`; terminal output never becomes a profile; nothing is promoted automatically. |
| Colour-only revisions | Fixed: the alacritty engine did not bump the revision when only colours changed (a moved highlight), so waits and recording missed selection moves. Unit test `colour_only_change_is_dirty`; the flaky CI case went from 0/5 to 8/8. |
| Agent input | Fixed: `act()` / MCP `terminal_act` passed a newline in typed text, which the app receives as Ctrl+J. In the cross-agent run, that triggered nano's Justify and joined three lines of a file. It is now refused with the key to use. Fixed: the `bad_args` hint said "nothing was sent" after earlier steps had been sent. |

## First-time user pass

README and docs were checked against the implementation by running them:

- The README demonstration is a regenerated real transcript (`examples/teach.sh`; omissions marked). The
  previous version combined two commands and ran Python against a session that had already exited.
- The quick start now installs and trusts the vim profile before using it. The exact sequence was run on
  Windows with Vim 9.1: `add_line` verified on disk.
- Release archives now include `profiles/` (tar and zip checked on the lab).
- `verification.md` had a program-check example that validation refuses; it is fixed. The version-pinning
  example named a version that does not exist.
- Internal terms removed from public surfaces: the `ponytail:` comment marker (now `simplification:`),
  phase and experiment codes. `python3 dev/check-links.py`: 77 files, links ok.

## Platform results (final tree)

| platform | level | result |
|---|---|---|
| Linux x86_64, ghostty and alacritty | tested, lab, `dev/full-suite.sh` at `e8cb15b` | ALL PASSED: unit, integration 13/13, agent 8/8, operations 15/15, Chromium 8/8, 44/44 real-app interactions, 40/40 exact reconnect, flood |
| Linux, example profiles against real lazygit and vim | tested, lab | 14/14 as expected: stage, stage_cli and commit verified `external` with baseline checks; injection, precondition and confirmation refusals hold |
| Windows 11 x86_64 (alacritty) | tested, local, Rust 1.99 | unit tests, `tests/windows.py` 9/9, `tests/apps.py` 15/15, clippy `-D warnings` clean |
| macOS (`macos-15`) | CI | #6 pass; #7 pass at `24ac11a` (the head) |
| Windows (GitHub runner) | CI | #6 pass; #7 pass at `27f477f`; at the head `24ac11a` still running when this was written |
| Linux (GitHub runner) | CI | #6 pass; #7 pass at `24ac11a`; #8: earlier heads passed; runs at `e8cb15b` and the head still running when this was written |
| Linux aarch64, musl | compiles (release workflow) | not run |

`tests/agent.py` does not run on Windows: it needs POSIX shells and the `web` build. This is known and is why it is not
in Windows CI.

## Packaging

- `release.yml` makes **draft** releases only; `-rc` tags become pre-release drafts. Artifacts: Linux
  x86_64/aarch64 (musl, static), macOS, Windows zip, Python wheel, `install.sh` / `install.ps1` (SHA-256
  checked), `THIRD_PARTY_LICENSES`, and `profiles/`.
- Release binaries are built without `web` (no web server). Licences: runtime AGPL-3.0-only; protocol crate,
  spec, SDKs and example profiles Apache-2.0.
- Installers fetch `releases/latest`, which skips pre-releases: an RC needs `ATERMON_VERSION`.
- Not done, by instruction: tag, release, package upload, visibility change.

## Cross-agent demonstration (small)

`research/results/cross-agent/`: Agent A (Qwen4-35B-A3B) taught `nano add_line`; Agent B (Qwen3-Coder-30B,
fresh context) and a plain program reused it on other files and values.

- **Script:** `ok`, `external`, twice.
- **Agent B from a changed screen (search prompt open), profile as taught:** the op had no states, so it ran
  anyway. It wrote the text to the wrong line and saved; the check reported `check_failed` with input delivered.
  Agent B's raw-key fallback then joined lines (the newline defect, now fixed).
- **Same, with one state added in review:** the op was refused before anything was sent. Agent B finished by
  hand, and did not go back to the op.
- **Check relevance:** a `contains` check, prescribed by my teaching prompt, passed an op that inserted after
  line 1. The last-line regex caught the wrong-line run. Neither catches the extra blank line the taught op adds.

## Known defects (open)

- Taught nano op: adds a blank line before the text on files ending with a newline (left as found; it is a
  research result, not a shipped profile).
- Program matching at `argv[1]` after any `argv[0]` (above).
- Highlight-based attribution can credit a self-changing highlighted row to the last input.
- Identification uses the daemon's environment: a session's own environment is not stored.
- `verifies` assumes conditional steps run: it is a ceiling, not a promise (documented).
- `select` in yazi: `ambiguous` (the focused name repeats in other panes); fails safely.
- Claude Code: answers taller than the screen cannot be read from the screen (`ask` uses `claude -p`).

## Remaining limitations (by design or not yet characterised)

- A check proves only what it tests. External verification is as relevant as the profile author's check, and
  the review step is the safeguard.
- Operations without states run in any state. Profiles should declare the state they start from.
  Agent-taught profiles often don't.
- Agents' reports about their own work were partly wrong in this round and in earlier ones. Only operation
  results and the files are evidence.
- A PTY is not a sandbox. Windows: unauthenticated loopback connections are not capped; the endpoint file
  relies on the profile directory's ACL. ConPTY mouse modes and the kitty keyboard protocol are not
  characterised. macOS: CI only, no physical Mac. Linux aarch64: built, not run.

## Before a release (needs approval)

1. Read the final CI on #7 and #8 (and add `platforms` to #8 if wanted; that costs Actions minutes).
2. Merge #1 → #8 in order, or squash the stack into `main`, whichever you prefer.
3. Choose the version. Operations change the surface a lot compared with `0.1.0-rc.1`, so a new RC
   (e.g. `v0.2.0-rc.1`) seems clearer than re-using rc.1. Then tag; the workflow makes a draft for you to publish.

Not started, as agreed: behavioural state learning, native semantic providers, operation composition beyond
nested ops, a broader profile ecosystem.
