#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Interface representations compared on real applications: plain rows (`brief`), rows plus elements
(`normal`), and the interface outline (`outline`).

Same applications, lists and targets as the `select` benchmark (e10-operations/select_bench.py). For each app
the three views are captured before and after `select` reaches the target. After select, the target is the
ground truth for the focus. Measured per view: size (characters, and cl100k tokens when tiktoken is
importable), and whether the view identifies the focus unambiguously: exactly one line or element marked as
the focus/highlight, and it holds the target. Views are saved for inspection.
usage (atermon-dev): ATERMON_BIN=... python3 compare.py OUT_DIR
"""
import json, os, re, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "e10-operations"))
import select_bench as sb  # noqa: E402  (scenarios, files and environment; importing creates its temp dirs)

atermon = sb.atermon
try:
    import tiktoken
    ENC = tiktoken.get_encoding("cl100k_base")
    tokens = lambda t: len(ENC.encode(t))  # noqa: E731
except Exception:  # noqa: BLE001
    tokens = lambda t: None  # noqa: E731

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)


def views(c, s):
    v = {}
    for d in ("brief", "normal", "outline"):
        v[d] = c.observe(s, render=True, detail=d)["view"]
    return v


def judge(detail, view, target):
    """Is the focus identified unambiguously, and is it the target?"""
    if detail == "outline":
        marked = [l for l in view.splitlines() if any(k in l for k in ("← focus", "← highlighted", "← in the focus style"))]
        focus = [l for l in view.splitlines() if "← focus" in l]
        pick = focus if focus else marked
    elif detail == "normal":
        els = view.split("-- elements --")[-1].splitlines() if "-- elements --" in view else []
        pick = [l for l in els if re.search(r"\bhighlight\b", l)]
        marked = pick
    else:  # plain rows carry no focus information
        return {"candidates": 0, "unambiguous": False, "correct": False}
    return {"candidates": len(marked), "unambiguous": len(pick) == 1,
            "correct": len(pick) == 1 and target.split(".")[0] in pick[0]}


def main():
    out = []
    sb.subprocess.run([sb.BIN, "ls"], capture_output=True)  # the CLI starts the daemon
    with atermon.connect() as c:
        for name, argv, ready, target, _prints, extra in sb.CASES:
            rec = {"app": name, "target": target}
            try:
                s = c.create(argv, cwd=sb.D, env=sb.ENV, cols=100, rows=30)
                c.wait(s, text=ready, timeout=15)
                time.sleep(0.5)
                if name in sb.PREP:
                    c.input(s, keys=sb.PREP[name])
                    time.sleep(0.5)
                before = views(c, s)
                r = c.select(s, target, max_keys=60, **extra)
                rec["select"] = "ok" if r["ok"] else (r.get("error") or {}).get("code")
                time.sleep(0.3)
                after = views(c, s)
                for when, vs in (("before", before), ("after", after)):
                    for d, text in vs.items():
                        safe = re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
                        with open(os.path.join(OUT, f"{safe}.{when}.{d}.txt"), "w", encoding="utf-8") as f:
                            f.write(text)
                        rec[f"{when}_{d}"] = {"chars": len(text), "tokens": tokens(text),
                                              **(judge(d, text, target) if when == "after" and r["ok"] else {})}
                c.remove(s)
            except Exception as e:  # noqa: BLE001  report, keep going
                rec["exception"] = repr(e)
            print(json.dumps(rec), flush=True)
            out.append(rec)
    sb.subprocess.run([sb.BIN, "shutdown"], capture_output=True)
    json.dump(out, open(os.path.join(OUT, "results.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
