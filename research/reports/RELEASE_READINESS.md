# Release readiness: v0.2.0-rc.1 (2026-12-07)

State: the stack (#1–#8) and the release fix (#9) are merged into `main` with merge commits. `v0.2.0-rc.1` is
tagged on `dec335d`. The release workflow made a **draft pre-release**. Nothing is published, nothing is
uploaded to a registry, and the repository is still private.

Levels: **tested** (ran here or on the lab host), **CI** (GitHub-hosted job), **checked** (artifact
inspected, not run).

## Release blockers resolved

| blocker | resolution |
|---|---|
| Identity matched any `argv[1]` | Only these launches are recognised: the program itself, `env NAME=value ... program`, or a script run by a known interpreter (python*, py, node, ruby, perl, bash, sh). Anything else is refused as `incompatible` and nothing is sent. |
| Version identification used the daemon's binary and environment | `--version` runs the session's own executable, resolved at spawn time with the session's PATH. It uses the session's environment and working directory and keeps arg0. It is refused if the file changed after the session started. |
| Windows listener unbounded | At most 64 unauthenticated connections. Each is closed after 5 s without authentication, and closed at once after a failed hello. |
| Profile validation silent about weak operations | Warnings for operations that type into the app with no precondition, and for effects nothing confirms. Each check also says what it proves and what it does not. Shown by `profile check`, `install` and `trust`, and returned to agents on save. |
| Pre-release install instructions | The docs install from `releases/download/v0.2.0-rc.1/`. A release's installers default to their own tag, so they work when no stable release exists. |
| History and artifacts | See `HISTORY_AUDIT.md`. Rewritten with approval; authorship kept. |
| Found during artifact validation | `atermon-mcp` failed when no daemon was running yet, which is the documented first-time setup. It now starts the daemon (#9; the new test fails without the fix). |

## Results on the final candidate

| platform | level | result |
|---|---|---|
| Linux x86_64, ghostty and alacritty | tested, lab, `dev/full-suite.sh` | ALL PASSED: unit, integration 13/13, agent 8/8, operations 15/15, Chromium 8/8, 44/44 real-app interactions, 40/40 exact reconnect, flood |
| Linux, example profiles against real lazygit and vim | tested, lab | 14/14 as expected |
| Linux, script identification | tested, lab | direct and `env` launches matched; `timeout` wrapper refused; a binary replaced after start was refused |
| Windows 11 x86_64 | tested, local | `tests/windows.py` 9/9, `tests/apps.py` 15/15, unit tests, clippy clean |
| Linux, macOS, Windows | CI on `main` at `dec335d` | ci pass; platforms (macOS 15, Windows 2025) pass |
| Linux aarch64 musl, macOS x86_64/aarch64 | checked | binaries of the right format (ELF aarch64, Mach-O x86_64 and arm64); not run |

## Artifact validation (the downloaded draft)

- `SHA256SUMS` matches all 9 files. A corrupted archive is refused by both `install.sh` and `install.ps1`.
- Every archive holds `atermon` (or `atermon.exe`), `LICENSE`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.txt`,
  `README.md` and `profiles/{claude,lazygit,vim}.toml`.
- `install.sh` (lab) and `install.ps1` (Windows) default to `v0.2.0-rc.1`. Both were run end to end from a
  loopback mirror, and the installed binary reports `atermon 0.2.0-rc.1`.
- The bundled profiles validate with the released binaries.
- The wheel `atermon-0.2.0rc1` (Apache-2.0) installs in a clean venv on both systems. `atermon-mcp` starts
  from a cold machine, reports version `0.2.0rc1` and lists its 8 tools.

## Remaining limitations

- A local user who holds 64 unauthenticated slots can delay the owner's clients for up to 5 s (Windows).
- Identification is refused for launchers it does not recognise, by design.
- `verifies` is a ceiling: it assumes conditional steps run.
- Highlight attribution can credit a self-changing highlighted row to the last input. `select` in yazi is
  `ambiguous`. Claude Code answers taller than the screen cannot be read from the screen.
- macOS is tested in CI only. Linux aarch64 is built but not run. ConPTY mouse modes and the kitty keyboard
  protocol are not characterised.
- A PTY is not a sandbox.
- The installers download from GitHub. They work only once the repository is public, or with authenticated
  access.

## Not done, awaiting approval

Publishing the draft, uploading to PyPI or other registries, and changing repository visibility.
