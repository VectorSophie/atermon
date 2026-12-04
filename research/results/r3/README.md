# R3 results

- `e8-ghostty.json`, `e8-alacritty.json`: experiment E8 (observation representations), 17 scenarios per
  engine. Produced by `research/experiments/e8-agent-observation/eval.py` in `atermon-dev:r2` with
  tiktoken 0.8.0. Fields: `size` (bytes and tokens per representation), `elements`, `gt` (ground-truth
  selection), `after_key` (diff sizes and highlight movement), `latency_ms`, `view_sample`.
- `e8-summary.md`: tables from `summarize.py`. Discussion: `docs/research/observation-representations.md`.
- `suite/`: `dev/full-suite.sh` on the R3 branch, both engines: integration 13/13, agent 7/7, compat
  44/44 interaction + 40/40 reconnect + 40/40 VT, browser 8/8, flood 300k lines. fmt/clippy were fixed after
  this run (one `needless_range_loop`) and re-checked separately.

Representation measurements only: no language model was prompted.
