#!/usr/bin/env python3
"""Run every engine on fx-*.bin and grade against expected.json. Usage (in container, from e2-engines/): fixtures_check.py BIN_DIR"""
import json, os, subprocess, sys

B = sys.argv[1]
exp = json.load(open(os.path.join(B, "expected.json")))
os.environ["LD_LIBRARY_PATH"] = ""
ENG = {"ghostty": ["c/ghostty-bin"], "alacritty": ["rust/target/release/alacritty"], "wezterm": ["rust/target/release/wezterm"],
       "xterm": ["node", "node/xterm.js"], "xterm11": ["node", "node/xterm.js"], "vterm": ["c/vterm"], "avt": ["rust/target/release/avt"],
       "vt100": ["rust/target/release/vt100"], "pyte": ["python3", "pyte_adapter.py"]}
score = {e: [0, 0] for e in ENG}
uni = {}
lines = []
for name in sorted(exp):
    x = exp[name]
    row = []
    for e, cmd in ENG.items():
        env = dict(os.environ, XTERM_UNICODE="11" if e == "xterm11" else "")
        r = subprocess.run(cmd + [f"{B}/{name}.bin", "10", "4", "1"], capture_output=True, text=True, env=env)
        try:
            cp = json.loads(r.stdout)["checkpoints"][-1]
        except Exception:
            row.append(f"{e}:CRASH")
            continue
        if x["rows"] is None:
            uni.setdefault(name, {})[e] = f"{cp['rows'][0]!r} cursor={cp['cursor']}"
            continue
        ok = cp["rows"] == x["rows"] and (x["cursor"] is None or tuple(cp["cursor"]) == tuple(x["cursor"])) and (x["alt"] is None or cp["alt"] == x["alt"] or e == "pyte" and not x["alt"])
        score[e][0] += ok
        score[e][1] += 1
        if not ok:
            row.append(f"{e}: rows={cp['rows'][:2]} cur={cp['cursor']} alt={cp['alt']}")
    if x["rows"] is not None:
        lines.append(f"- **{name}** expected rows={x['rows'][:2]} cursor={x['cursor']} alt={x['alt']}" + ("".join(f"\n  - ✗ {r}" for r in row) if row else " — all engines pass"))
print("## Spec fixtures: pass counts\n")
print("| engine | pass |\n|---|---|")
for e, (p, n) in score.items():
    print(f"| {e} | {p}/{n} |")
print("\n## Failures\n")
print("\n".join(lines))
print("\n## Unicode clusters (no single correct answer): first row and cursor after `<cluster>X`\n")
for name, d in uni.items():
    print(f"- **{name}**")
    for e, v in d.items():
        print(f"  - {e}: {v}")
