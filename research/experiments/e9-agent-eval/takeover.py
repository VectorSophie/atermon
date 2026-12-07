#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Simulated human takeover for the demo: when the agent first acts on SESSION (seen in the adapter transcript),
take input control (as a person would in the browser), hold it HOLD seconds, then give it back.
usage: takeover.py TRANSCRIPT SESSION [HOLD]"""
import json, os, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sdk", "python"))
import atermon  # noqa: E402

path, session, hold = sys.argv[1], sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 30
human = atermon.connect(name="human (takeover demo)")
names = {session, human.info(session)["id"]}  # agents address sessions by name or by id
seen = 0
while True:
    lines = open(path).read().splitlines() if os.path.exists(path) else []
    if any((json.loads(x).get("arguments") or {}).get("session") in names and json.loads(x)["tool"] == "terminal_act"
           for x in lines[seen:]):
        break
    seen = len(lines)
    time.sleep(0.2)
human.acquire(session)
print(f"{time.strftime('%H:%M:%S')} human took control of {session}", flush=True)
time.sleep(hold)
human.release(session)
print(f"{time.strftime('%H:%M:%S')} human released {session}", flush=True)
