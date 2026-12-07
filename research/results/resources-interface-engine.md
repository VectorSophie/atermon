# Resource log: interface engine, reliability and restructure (2026-12-06 to 2026-12-07)

| item | used |
|---|---|
| hosted model APIs, paid services | none (USD 0.00) |
| GPU | cross-agent demonstration only: the lab's shared Qwen4 server (use only; 3 teaching runs, about 3.6 min) and our `atermon-vllm` on GPU 0 (started 12:22, stopped 12:33; 2 reuse runs, about 24 s of agent time). Tokens per run in `research/results/cross-agent/*.jsonl` |
| lab host (Docker only, CPU) | operations tests on both engines; the full suite twice (one with a deliberately induced failure); the demonstration benchmark re-run; the representation comparison (2 runs); `examples/teach.sh` (3 runs). All in `atermon-dev:r1` containers, removed on exit (`--rm`) |
| GitHub Actions | 18 workflow runs (Linux CI; macOS and Windows via the `platforms` label on #6 and #7, approved for this validation). macOS jobs ran 2–4 minutes each |
| local (Windows 11) | builds, unit tests, `tests/apps.py`, `tests/windows.py`, real Vim 9.1 |

No repository content, transcript or credential was sent to an external service other than GitHub. Not
touched: `atermon-demo`, the shared Qwen4 server (used, not changed), the host's other workloads and their configuration. `atermon-vllm` was started for the cross-agent run and stopped afterwards.
Leftover local test daemons were stopped by process id, only those started from this checkout.
