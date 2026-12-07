# ADR 0011: R5: public alpha preparation

**Status:** proposed for R5. The release candidate is `0.1.0-rc.1`; nothing is merged, tagged or published.

## Context

R1–R4 built and evaluated the runtime on Linux. Before a first public release, the brief was:
- native Windows and macOS hosting, with real cross-platform testing;
- release workflows and straightforward installation, plus convenient SDK and MCP setup;
- a focused security review;
- a public README with reproducible demonstrations;
- an accurate account of the evaluation.

It asked for polish over new features, and no new evaluation phase.

## Decisions

1. **Windows hosts natively, over loopback TCP with a local token.**
   - The daemon listens on `127.0.0.1:0` and writes the address and a fresh local token to `%LOCALAPPDATA%\atermon\endpoint`.
   - `hello` must carry that token (`Trust::LocalToken`). The web token is not accepted there.
   - Named pipes were rejected: synchronous pipe handles serialise reads and writes, so both clients would need overlapped I/O. Token-in-`hello` already existed.
   - No protocol method changed; the transport table in the spec gained one row.
2. **Windows releases use the alacritty engine** until libghostty-vt has been built and checked on Windows. The CI job tries it without blocking.
3. **Signals on Windows are TERM, KILL and HUP, all meaning terminate.** Others are refused with `unsupported` rather than emulated.
4. **Cross-platform CI is opt-in per PR** (the `platforms` label) and runs on `main`. macOS minutes cost 10× and Windows 2× on a private repository. The Linux suite still runs on every PR.
5. **The MCP adapter ships in the Python package** as `atermon-mcp`. The old path, `integrations/mcp/atermon_mcp.py`, was kept as a shim, so existing client configs kept working (removed later; use `atermon-mcp`).
6. **Installers verify checksums** on every platform (`install.sh`, `install.ps1`). Drafts for `-rc` tags are marked pre-release, which is why the installers need `ATERMON_VERSION` for an RC.
7. **Demonstrations are scripted and reproducible** (`examples/demo.py` on an unmodified vim). The real-model demonstrations from R4 remain the evidence of agent behaviour. The scripted agent shows the interface, not model quality.
8. **The README reports the evaluation as measured:**
   - fewer turns (about 0.6× plain text, on successful runs of the same task, including held-out tasks);
   - success-rate gains inconclusive;
   - token and time savings not established.

## Review of the stacked PRs (#1–#4) and R5

| area | finding | action |
|---|---|---|
| correctness | `session.create` clamped size only from below; a huge grid could exhaust memory (resize was already clamped to 1000) | clamped at create; regression check in `integration.py` |
| correctness | Windows: the autostarted daemon inherited the caller's pipes, so `subprocess.run([... "ls"], capture_output=True)` hung until the daemon exited | standard handles marked non-inheritable before spawn; `tests/windows.py` would hang otherwise |
| correctness | malformed or hostile parameters (inverted or huge regions, huge history, bad or huge regex, unknown keys, NUL in argv, out-of-range clicks, unknown refs, huge wait timeout) | probed on Windows: each is refused with an error or bounded; none crashed a session or the daemon |
| security | MCP transcript created with default permissions | created 0600 |
| security | share token visible in the process list when passed as `--url` | `$ATERMON_URL` |
| security | scopes, control, delivery reporting, untrusted output | reviewed in source and covered by tests; summary in `docs/security.md` |
| architecture | one `serve()` for every transport; trust decided by the transport, scope by `hello` | the Windows listener reuses it with a third trust level, not a parallel path |
| architecture | structure is computed only in `view.rs`; adapters stay thin | unchanged; the MCP adapter carries wording and hints only |
| licensing | SPDX headers on every shipped source file; protocol crate, SDK and MCP adapter Apache-2.0, runtime AGPL-3.0-only | `about.toml` gained the Windows target; release licences cover both engines |
| docs | README described R2 (Windows client-only, no agent story) | rewritten; guide, platforms, spec transports, SDK and MCP READMEs updated; `docs/security.md` and `CHANGELOG.md` added |
| complexity | nothing removed: no dead paths found in the request handlers | the Windows port reuses existing auth; no named-pipe, signal-emulation or second-engine code was added |

## Open

- The `not_controller` error names a client id, not whether a person or a program holds control.
- Loopback connections on Windows that never authenticate are not capped.
- Mouse modes and the kitty keyboard protocol through ConPTY are not yet characterised.
- Share links without `--ttl` last until revoked or until the daemon stops. That is the default; a default TTL could be considered.
- macOS: CI only, not yet run on a Mac by the maintainers.
