# Contributing

Thanks for looking. Build, tests and rules: [docs/development.md](docs/development.md).

- **Changes:** a branch and a pull request against `main`; small, reviewable commits. Keep file moves apart
  from behaviour changes.
- **Tests:** a behaviour change comes with a test that fails without it. Run `tests/apps.py` for anything
  touching operations, `tests/integration.py` for the protocol, and the full suite for engine or session work.
- **Protocol:** additions only within `atermon/0`, in `spec/protocol.md`, `crates/atermon-protocol` and the
  Python SDK together.
- **Profiles:** `atermon profile check FILE` must pass; say which program versions you checked in `tested_with`
  and where the knowledge came from in `provenance`. Prefer checks that read real state (a file, `git`).
- **Claims:** documentation and results state what was measured, with its sample size and limits.

Licensing: contributions to `crates/atermon` are AGPL-3.0-only; to `spec/`, `crates/atermon-protocol`,
`sdk/` and `profiles/`, Apache-2.0.
