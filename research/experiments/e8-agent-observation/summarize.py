#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Markdown tables from E8 result files. usage: summarize.py e8-ghostty.json e8-alacritty.json > summary.md"""
import json, statistics, sys

runs = [json.load(open(p)) for p in sys.argv[1:]]
REPS = ["text", "view", "observe_json", "styled_text", "spans_json", "vt"]
print("# E8 summary\n")
for d in runs:
    print(f"tokenizers: {', '.join(d['tokenizers'])} (tiktoken {d['tiktoken']}); engine {d['engine']}\n")
    break

for d in runs:
    res = [r for r in d["results"] if r.get("ok")]
    failed = [r["scenario"] for r in d["results"] if not r.get("ok")]
    print(f"## {d['engine']}: {len(res)}/{len(d['results'])} scenarios ran" + (f" (failed: {failed})" if failed else ""))
    print("\n### Size of one observation, o200k_base tokens (bytes in parentheses for text and vt)\n")
    print("| scenario | " + " | ".join(REPS) + " | elements | view/text |")
    print("|---|" + "---|" * (len(REPS) + 2))
    ratios = {k: [] for k in REPS}
    for r in res:
        sz = r["size"]
        for k in REPS:
            ratios[k].append(sz[k]["o200k_base"] / max(1, sz["text"]["o200k_base"]))
        cells = [f"{sz[k]['o200k_base']}" + (f" ({sz[k]['bytes']})" if k in ("text", "vt") else "") for k in REPS]
        els = ", ".join(f"{k} {v}" for k, v in r["elements"].items())
        print(f"| {r['scenario']} | " + " | ".join(cells) + f" | {els} | {ratios['view'][-1]:.2f} |")
    print("\nmedian ratio to plain text (o200k): " +
          ", ".join(f"{k} {statistics.median(v):.2f}" for k, v in ratios.items()))
    cl = [r["size"]["view"]["cl100k_base"] / max(1, r["size"]["view"]["o200k_base"]) for r in res]
    print(f"\ncl100k_base / o200k_base for the view: median {statistics.median(cl):.2f}\n")

    gt = [r for r in res if r.get("gt")]
    print("### Ground truth: the known selected item\n")
    print("| scenario | label | in a highlight | rarest-bg rule picks it | highlights | after key: moved to expected"
          " | old ref reported gone | plain text shows selection |")
    print("|---|---|---|---|---|---|---|---|")
    for r in gt:
        g, a = r["gt"], r.get("after_key", {})
        yn = lambda v: "yes" if v else "no"  # noqa: E731
        print(f"| {r['scenario']} | {g['label']} | {yn(g['in_highlight'])} | {yn(g['rule_picks_it'])} | "
              f"{g['highlights']} | {yn(a.get('highlight_moved_to_expected'))} | "
              f"{'kept (selection extends)' if a.get('selection_extends') else yn(a.get('old_ref_reported_gone'))}"
              f" | {yn(a.get('text_shows_selection'))} |")
    n = len(gt)
    tot = lambda f: sum(1 for r in gt if f(r))  # noqa: E731
    print(f"\nin a highlight {tot(lambda r: r['gt']['in_highlight'])}/{n}; rule picks it "
          f"{tot(lambda r: r['gt']['rule_picks_it'])}/{n}; highlight moved (or extended) as expected after the key "
          f"{tot(lambda r: r.get('after_key', {}).get('highlight_moved_to_expected'))}/{n}; plain text shows the "
          f"selection {tot(lambda r: r.get('after_key', {}).get('text_shows_selection'))}/{n}\n")

    ak = [r for r in res if r.get("after_key")]
    print("### After one key: what the agent reads (o200k tokens)\n")
    print("| scenario | key | full text again | text-row diff | view since_last | raw PTY bytes (tokens) |")
    print("|---|---|---|---|---|---|")
    for r in ak:
        a = r["after_key"]
        print(f"| {r['scenario']} | {a['key']} | {a['full_text']['o200k_base']} | {a['text_row_diff']['o200k_base']} | "
              f"{a['view_since_last']['o200k_base']} | {a['raw_pty_bytes']} ({a['raw_pty_tokens']}) |")
    lat = [r["latency_ms"] for r in res]
    print(f"\n### Latency (median per scenario, then median over scenarios)\n\nobserve+render "
          f"{statistics.median(x['observe_render'] for x in lat):.2f} ms (max {max(x['observe_render'] for x in lat):.2f}),"
          f" screen.get text {statistics.median(x['text'] for x in lat):.2f} ms\n")
