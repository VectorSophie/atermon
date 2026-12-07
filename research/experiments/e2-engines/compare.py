#!/usr/bin/env python3
"""Summarize E2: agreement of each engine with the cross-engine majority, per trace and checkpoint;
throughput; VT-serialization round-trip; snapshot sizes. Usage: compare.py RESULTS_DIR BIN_DIR > summary.md"""
import collections, glob, json, os, sys

res_dir, bin_dir = sys.argv[1], sys.argv[2]
index = json.load(open(os.path.join(bin_dir, "index.json")))
runs = collections.defaultdict(dict)  # trace -> engine -> result
for f in glob.glob(os.path.join(res_dir, "*.json")):
    trace, eng = os.path.basename(f)[:-5].rsplit(".", 1)
    try:
        runs[trace][eng] = json.load(open(f))
    except json.JSONDecodeError:
        runs[trace][eng] = None
ENGINES = ["ghostty", "alacritty", "wezterm", "xterm", "xterm11", "vterm", "avt", "vt100", "pyte"]
VOTERS = ["ghostty", "alacritty", "wezterm", "xterm11", "vterm", "avt", "vt100"]  # pyte and Unicode-6 xterm excluded from consensus

agree = collections.defaultdict(lambda: [0, 0])  # engine -> [screen matches, checkpoints]
cur_agree = collections.defaultdict(lambda: [0, 0])
rt = collections.defaultdict(lambda: [0, 0])
thr = collections.defaultdict(lambda: [0, 0])  # engine -> [bytes, ns]
diffs = []
sizes = []
for trace in sorted(runs):
    r = runs[trace]
    nb = index[trace]["output_bytes"]
    for e in ENGINES:
        if r.get(e):
            thr[e][0] += nb
            thr[e][1] += r[e]["feed_ns"]
    ncp = len(r["ghostty"]["checkpoints"]) if r.get("ghostty") else 0
    for i in range(ncp):
        screens = {e: r[e]["checkpoints"][i] for e in ENGINES if r.get(e) and i < len(r[e]["checkpoints"])}
        votes = collections.Counter(json.dumps(screens[e]["rows"], ensure_ascii=False) for e in VOTERS if e in screens)
        cvotes = collections.Counter(tuple(screens[e]["cursor"]) for e in VOTERS if e in screens)
        if not votes:
            continue
        major, n = votes.most_common(1)[0]
        cmajor = cvotes.most_common(1)[0][0]
        unanimous = n == sum(votes.values())
        for e, s in screens.items():
            ok = json.dumps(s["rows"], ensure_ascii=False) == major
            agree[e][0] += ok
            agree[e][1] += 1
            cur_agree[e][0] += tuple(s["cursor"]) == cmajor
            cur_agree[e][1] += 1
            if s.get("rt_ok") is not None:
                rt[e][0] += bool(s["rt_ok"])
                rt[e][1] += 1
            if not ok and e in VOTERS:
                mrows = json.loads(major)
                bad = [(k, mrows[k], s["rows"][k]) for k in range(min(len(mrows), len(s["rows"]))) if mrows[k] != s["rows"][k]]
                diffs.append((trace, s["mark"], e, len(bad), bad[:2]))
        g = screens.get("ghostty", {})
        sizes.append((trace, g.get("mark"), sum(len(x.encode()) for x in json.loads(major)), g.get("ser_len"), g.get("native_snapshot_len"),
                      screens.get("xterm", {}).get("ser_len"), screens.get("avt", {}).get("ser_len"), screens.get("vt100", {}).get("ser_len")))

print("## Screen agreement with cross-engine majority (visible rows, right-trimmed)\n")
print("| engine | rows match | cursor match | VT round-trip ok | throughput MB/s (all traces) |")
print("|---|---|---|---|---|")
for e in ENGINES:
    a, c, t = agree[e], cur_agree[e], rt[e]
    mbs = thr[e][0] / (thr[e][1] / 1e9) / 1e6 if thr[e][1] else 0
    print(f"| {e} | {a[0]}/{a[1]} | {c[0]}/{c[1]} | {f'{t[0]}/{t[1]}' if t[1] else 'n/a'} | {mbs:.1f} |")
print("\n## Divergences from majority (voters only)\n")
for trace, mark, e, nbad, bad in diffs:
    print(f"- **{trace}/{mark}** `{e}`: {nbad} rows differ; e.g. row {bad[0][0]}: majority `{bad[0][1][:70]!r}` vs `{bad[0][2][:70]!r}`" if bad else f"- {trace}/{mark} {e}: row count differs")
print("\n## Snapshot sizes per checkpoint (bytes)\n")
print("| trace/mark | plain text | ghostty VT | ghostty native | xterm.js serialize | avt dump | vt100 formatted |")
print("|---|---|---|---|---|---|---|")
for s in sizes:
    print("| " + f"{s[0]}/{s[1]} | " + " | ".join(str(x) for x in s[2:]) + " |")
