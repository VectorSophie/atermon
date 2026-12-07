#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Runs that hit a runtime defect of the frozen (round 2) code, replayed from transcripts.

Frozen act() semantics, per step: click if 'click'; else wait if 'wait' (keys/text/paste in that step dropped);
else input. Defects:
- dropped_input: a step with keys/text/paste and wait sent nothing but was reported delivered;
- fused_clicks: two clicks with no wait between them, within ncurses' 166 ms double-click interval;
- adapter_crash: a JSON-RPC internal error (wait with its own timeout, terminal_act without steps) ended the run;
- quiet_race_possible: input, then a quiet_ms wait, and the reply said "no visible change on screen". The wait can
  pass before the app reacts, so the reply may have missed a change (possible, not proven: some inputs change nothing).
usage: affected.py DIR... > affected.json (one line per affected run; summary on stderr)
"""
import json, os, sys


def defects(transcript):
    found = set()
    for i, m in enumerate(transcript):
        for c in m.get("tool_calls") or []:
            if c["function"]["name"] != "terminal_act":
                continue
            try:
                steps = json.loads(c["function"]["arguments"]).get("steps") or []
            except (ValueError, AttributeError):
                continue
            reply = next((str(x.get("content")) for x in transcript[i + 1:] if x.get("role") == "tool"), "")
            last = None
            for s in steps:
                if not isinstance(s, dict):
                    continue
                if "click" in s:
                    if last == "click":
                        found.add("fused_clicks")
                    last = "click"
                elif "wait" in s:
                    if {"keys", "text", "paste"} & set(s):
                        found.add("dropped_input")
                    quiet = isinstance(s["wait"], dict) and "quiet_ms" in s["wait"]
                    if last in ("click", "input") and quiet and "no visible change on screen" in reply:
                        found.add("quiet_race_possible")
                    last = "wait"
                elif {"keys", "text", "paste"} & set(s):
                    last = "input"
    return found


for d in sys.argv[1:]:
    runs = [json.loads(line) for line in open(os.path.join(d, "runs.jsonl"))]
    n = 0
    for r in runs:
        f = set()
        if r["cond"] == "full" and r.get("transcript") and os.path.exists(os.path.join(d, r["transcript"])):
            f = defects(json.load(open(os.path.join(d, r["transcript"]))))
        if "KeyError('result')" in str(r.get("crash")):
            f.add("adapter_crash")
        if f:
            n += 1
            print(json.dumps({"dir": d, "model": r["model"], "task": r["task"], "cond": r["cond"], "rep": r["rep"],
                              "heldout": r.get("heldout", False), "success": r["success"], "defects": sorted(f)}))
    print(f"{d}: {n} runs affected", file=sys.stderr)
