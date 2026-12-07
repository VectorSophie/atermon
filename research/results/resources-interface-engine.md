# Resource log: interface engine, reliability and restructure (2026-12-06 to 2026-12-07)

| item | used |
|---|---|
| hosted model APIs, paid services | none (USD 0.00) |
| GPU | none: no model was run in this round |
| lab host (LAB, Docker only, CPU) | operations tests on both engines; the full suite twice (one with a deliberately induced failure); the demonstration benchmark re-run; the representation comparison (2 runs); `examples/teach.sh` (3 runs). All in `atermon-dev:r1` containers, removed on exit (`--rm`) |
| GitHub Actions | 18 workflow runs (Linux CI; macOS and Windows via the `platforms` label on #6 and #7, approved for this validation). macOS jobs ran 2–4 minutes each |
| local (Windows 11) | builds, unit tests, `tests/apps.py`, `tests/windows.py`, real Vim 9.1 |

No repository content, transcript or credential was sent to an external service other than GitHub. Not
touched: `atermon-demo`, `shared-qwen4`, `atermon-vllm`, the other-workloads containers, llama-local's configuration.
Leftover local test daemons were stopped by process id, only those started from this checkout.
