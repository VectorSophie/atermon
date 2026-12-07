#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""E9 report tables: dev vs held-out, paired per-task comparisons with uncertainty, effort on successful runs,
where the effort goes (observation vs action calls, utilities used), failure categories.

usage: analyze.py --affected affected.jsonl RUN_DIR... > analysis.md
Stdlib only. Bootstrap: 10,000 resamples over tasks (tasks are the unit; reps within a task are not independent
evidence about other tasks), seed 9.
"""
import argparse, collections, json, math, os, random, statistics as st

CONDS = ["text", "rich", "full"]
PAIRS = [("rich", "text"), ("full", "text"), ("full", "rich")]
OBS_TOOLS = {"read_screen", "observe", "terminal_observe", "terminal_find", "terminal_sessions"}
ACT_TOOLS = {"send_keys", "terminal_act", "terminal_control"}
# The focused item is shown only by colour/inverse or by the cursor, neither of which plain text carries.
FOCUS_BY_STYLE = {"dialog-checklist", "whiptail-radio", "htop-sort", "mc-copy", "ncdu-largest", "tig-history",
                  "w3m-link", "lazygit-stage"}
DEFINITE = {"dropped_input", "fused_clicks", "adapter_crash"}
EXITS_BY_DESIGN = {"dialog-checklist", "whiptail-radio"}  # confirming the dialog ends the app
rng = random.Random(9)


def wilson(k, n, z=1.96):
    if not n:
        return (0.0, 0.0)
    p, d = k / n, 1 + z * z / n
    c, h = (p + z * z / (2 * n)) / d, z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def pct(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, max(0, int(round(q * (len(xs) - 1)))))] if xs else float("nan")


def boot(tasks, stat, n=10000):
    """95% interval of stat(sample of tasks), resampling tasks with replacement."""
    vals = sorted(v for v in (stat([rng.choice(tasks) for _ in tasks]) for _ in range(n)) if v is not None)
    return (pct(vals, 0.025), pct(vals, 0.975)) if vals else (float("nan"),) * 2


def sign_p(better, worse):
    """Two-sided exact sign test (ties dropped)."""
    n, k = better + worse, min(better, worse)
    if not n:
        return 1.0
    return min(1.0, 2 * sum(math.comb(n, i) for i in range(k + 1)) / 2 ** n)


def calls(r, root):
    """Per-run tool usage, from the transcript."""
    u = collections.Counter()
    try:
        t = json.load(open(os.path.join(root, r["transcript"])))
    except (OSError, ValueError, KeyError, TypeError):
        return u
    for m in t:
        for c in m.get("tool_calls") or []:
            name = c["function"]["name"]
            try:
                a = json.loads(c["function"]["arguments"] or "{}")
            except ValueError:
                a = {}
            if not isinstance(a, dict):  # models send odd shapes; count the call, not its contents
                a = {}
            u["obs" if name in OBS_TOOLS else "act" if name in ACT_TOOLS else "other"] += 1
            if name == "terminal_find":
                u["find"] += 1
            if name in ("observe", "terminal_observe"):
                u["detail=full"] += a.get("detail") == "full"
                u["rows region"] += "rows" in a
            if name == "terminal_act" and isinstance(a.get("steps"), list):
                steps = [s for s in a["steps"] if isinstance(s, dict)]
                u["act steps"] += len(steps)
                u["multi-step acts"] += len(steps) > 1
                u["targets"] += sum(1 for s in steps if "target" in s)
                u["clicks"] += sum(1 for s in steps if "click" in s)
                u["waits"] += sum(1 for s in steps if "wait" in s)
                u["refs"] += sum(1 for s in steps for v in (s.get("target"), s.get("click"))
                                 if isinstance(v, str) and v.startswith("@"))
            if name == "send_keys":
                k = a.get("keys")
                u["keys sent"] += (len(k) if isinstance(k, list) else 1 if k else 0) + (1 if a.get("text") else 0)
    return u


def category(r, aff):
    """Root cause of a failed run. Rules in order; documented in research/notes/agent-evaluation.md."""
    crash = str(r.get("crash") or "")
    d = set(aff.get((r["model"], r["task"], r["cond"], r["rep"]), []))
    if "HTTPError" in crash:
        # both E9 cases, per llama.cpp's log: the model looped on "down" until max_tokens, the tool call's JSON was
        # cut off, and the server answered 500. Model output, not a server fault; check the log if this recurs.
        return "model output malformed (server 500)"
    if d & DEFINITE:
        return "runtime bug"
    if "quiet_race_possible" in d:
        return "runtime bug (possible)"
    errs = r.get("errors") or {}
    if errs.get("exited") and r["task"] not in EXITS_BY_DESIGN:
        return "model reasoning"  # it quit the app it was asked to use (tig: pressed q first)
    if r["cond"] == "text" and r["task"] in FOCUS_BY_STYLE:
        return "observation limitation (text: focus not visible)"
    if errs.get("unsupported") and not r.get("finished") and r["turns"] >= 30:
        return "unsupported app capability"
    return "model reasoning"


def subtype(r):
    if r.get("finished"):
        return "claimed done, wrong"
    if (r.get("errors") or {}).get("exited"):
        return "left the app, then stuck"
    if r["turns"] >= 30:
        return "out of turns"
    return "other"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--affected")
    ap.add_argument("dirs", nargs="+")
    a = ap.parse_args()
    aff = {}
    if a.affected:
        for line in open(a.affected):
            x = json.loads(line)
            aff[(x["model"], x["task"], x["cond"], x["rep"])] = x["defects"]
    runs = []
    for d in a.dirs:
        for line in open(os.path.join(d, "runs.jsonl")):
            r = json.loads(line)
            r["_u"] = calls(r, d)
            runs.append(r)

    for model in sorted({r["model"] for r in runs}):
        rs = [r for r in runs if r["model"] == model]
        print(f"## {model}\n")
        # 1. success, dev vs held-out
        print("### Success (95% Wilson interval)\n")
        print("| tasks | " + " | ".join(CONDS) + " |\n|---|" + "---|" * len(CONDS))
        for label, sel in (("**development** (8 tasks)", False), ("**held-out** (5 tasks)", True), ("all", None)):
            cells = []
            for c in CONDS:
                x = [r for r in rs if r["cond"] == c and (sel is None or r.get("heldout", False) == sel)]
                k = sum(r["success"] for r in x)
                lo, hi = wilson(k, len(x))
                cells.append(f"{k}/{len(x)} ({lo:.0%}–{hi:.0%})")
            print(f"| {label} | " + " | ".join(cells) + " |")
        print()
        # 2. paired per-task comparison
        for label, sel in (("development", False), ("held-out", True)):
            tasks = sorted({r["task"] for r in rs if r.get("heldout", False) == sel})
            if not tasks:
                continue
            rate = {(t, c): [r["success"] for r in rs if r["task"] == t and r["cond"] == c] for t in tasks for c in CONDS}
            print(f"### Paired by task, {label} ({len(tasks)} tasks)\n")
            print("| comparison | tasks better / worse / tied | sign test p | success difference (95% CI, tasks resampled) |")
            print("|---|---|---|---|")
            for x, y in PAIRS:
                diff = {t: st.mean(rate[t, x]) - st.mean(rate[t, y]) for t in tasks if rate[t, x] and rate[t, y]}
                b, w = sum(v > 0 for v in diff.values()), sum(v < 0 for v in diff.values())
                lo, hi = boot(list(diff), lambda s: st.mean(diff[t] for t in s))
                print(f"| {x} vs {y} | {b} / {w} / {len(diff) - b - w} | {sign_p(b, w):.2f} | "
                      f"{st.mean(diff.values()):+.0%} ({lo:+.0%} to {hi:+.0%}) |")
            print()
        # 3. effort distributions
        print("### Effort per run: median [IQR] (p90)\n")
        print("| tasks | condition | runs | turns | tool calls | prompt tokens | completion tokens | wall s |")
        print("|---|---|---|---|---|---|---|---|")
        for label, sel in (("development", False), ("held-out", True)):
            for c in CONDS:
                x = [r for r in rs if r["cond"] == c and r.get("heldout", False) == sel]
                if not x:
                    continue
                f = lambda k: (f"{st.median([r[k] for r in x]):.0f} [{pct([r[k] for r in x], .25):.0f}–"  # noqa: E731
                               f"{pct([r[k] for r in x], .75):.0f}] ({pct([r[k] for r in x], .9):.0f})")
                print(f"| {label} | {c} | {len(x)} | {f('turns')} | {f('tool_calls')} | {f('prompt_tokens')} | "
                      f"{f('completion_tokens')} | {f('wall_s')} |")
        print()
        # 4. effort on successful runs of the same task (removes "failures run to the turn limit")
        print("### Effort on successful runs of the same task\n")
        print("Per task: median over its successful runs in each condition; then the geometric mean of the "
              "per-task ratios (x / y). Below 1: x needed less. Only tasks with successes in both conditions.\n")
        print("| tasks | comparison | tasks | turns ratio (95% CI) | prompt-token ratio (95% CI) | wall-time ratio (95% CI) |")
        print("|---|---|---|---|---|---|")
        for label, sel in (("development", False), ("held-out", True), ("all", None)):
            for x, y in PAIRS:
                ok = {}
                for t in {r["task"] for r in rs if sel is None or r.get("heldout", False) == sel}:
                    sx = [r for r in rs if r["task"] == t and r["cond"] == x and r["success"]]
                    sy = [r for r in rs if r["task"] == t and r["cond"] == y and r["success"]]
                    if sx and sy:
                        ok[t] = (sx, sy)
                if not ok:
                    continue

                def gm(k, ts):
                    v = [math.log(max(st.median(r[k] for r in ok[t][0]), 1e-9) / max(st.median(r[k] for r in ok[t][1]), 1e-9))
                         for t in ts]
                    return math.exp(st.mean(v)) if v else None
                cells = []
                for k in ("turns", "prompt_tokens", "wall_s"):
                    lo, hi = boot(list(ok), lambda s, k=k: gm(k, s))
                    cells.append(f"{gm(k, list(ok)):.2f} ({lo:.2f}–{hi:.2f})")
                print(f"| {label} | {x} vs {y} | {len(ok)} | " + " | ".join(cells) + " |")
        print()
        # 5. where the calls go, and which utilities the full condition used
        print("### Where the calls go (median per run; successful runs)\n")
        print("| condition | observation calls | action calls | keys or steps per action call |")
        print("|---|---|---|---|")
        for c in CONDS:
            x = [r for r in rs if r["cond"] == c and r["success"]]
            per = [((r["_u"]["act steps"] or r["_u"]["keys sent"]) / r["_u"]["act"]) for r in x if r["_u"]["act"]]
            print(f"| {c} | {st.median([r['_u']['obs'] for r in x]) if x else '-'} | "
                  f"{st.median([r['_u']['act'] for r in x]) if x else '-'} | {st.median(per) if per else 0:.1f} |")
        x = [r for r in rs if r["cond"] == "full"]
        keys = ["multi-step acts", "targets", "refs", "clicks", "waits", "find", "detail=full", "rows region"]
        print("\nUtilities in the full condition: share of runs that used each, and median turns of successful runs "
              "with and without it (observational: tasks differ, so this is not a causal estimate).\n")
        print("| utility | runs using it | median turns, successful runs using it | not using it |")
        print("|---|---|---|---|")
        for k in keys:
            use = [r for r in x if r["_u"][k]]
            su, sn = [r["turns"] for r in use if r["success"]], [r["turns"] for r in x if not r["_u"][k] and r["success"]]
            print(f"| {k} | {len(use)}/{len(x)} | {st.median(su) if su else '-'} | {st.median(sn) if sn else '-'} |")
        print()
        # 6. failure categories
        print("### Failures by root cause\n")
        fails = [r for r in rs if not r["success"]]
        cats = collections.Counter((category(r, aff), r["cond"], r.get("heldout", False)) for r in fails)
        names = sorted({k[0] for k in cats})
        print("| root cause | " + " | ".join(f"{c} dev" for c in CONDS) + " | " + " | ".join(f"{c} held-out" for c in CONDS)
              + " | total |\n|---|" + "---|" * 7)
        for n in names:
            v = [cats[n, c, False] for c in CONDS] + [cats[n, c, True] for c in CONDS]
            print(f"| {n} | " + " | ".join(str(i) for i in v) + f" | {sum(v)} |")
        sub = collections.Counter((subtype(r), r["cond"]) for r in fails if category(r, aff) == "model reasoning")
        print("\nModel-reasoning failures by kind: " + "; ".join(
            f"{s}: " + ", ".join(f"{c} {sub[s, c]}" for c in CONDS) for s in sorted({k[0] for k in sub})))
        print("\nEach failed run:\n")
        for r in sorted(fails, key=lambda r: (r.get("heldout", False), r["task"], r["cond"], r["rep"])):
            d = aff.get((r["model"], r["task"], r["cond"], r["rep"]), [])
            print(f"- {'held-out' if r.get('heldout') else 'dev'} {r['task']} {r['cond']} rep{r['rep']}: "
                  f"{category(r, aff)}" + (f" ({subtype(r)})" if category(r, aff) == "model reasoning" else "")
                  + (f"; flags {','.join(d)}" if d else ""))
        print()


if __name__ == "__main__":
    main()
