#!/usr/bin/env python3
"""pyte 0.8.2 adapter. pyte has no alternate screen, so alt is always false."""
import json, struct, sys, time
import pyte
trace, cols, rows = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
repeat = int(sys.argv[4]) if len(sys.argv) > 4 else 1
b = open(trace, "rb").read()
evs, i = [], 0
while i + 5 <= len(b):
    n = struct.unpack("<I", b[i + 1:i + 5])[0]; evs.append((b[i:i + 1], b[i + 5:i + 5 + n])); i += 5 + n
def mk():
    s = pyte.Screen(cols, rows); st = pyte.ByteStream(s); s.write_process_input = lambda d: None; return s, st
errors = 0
def feed(st, d):
    global errors
    try: st.feed(d)
    except Exception: errors += 1
t0 = time.perf_counter_ns()
for _ in range(repeat):
    s, st = mk()
    for k, d in evs:
        if k == b"o": feed(st, d)
feed_ns = (time.perf_counter_ns() - t0) // repeat
s, st, cps = *mk(), []
for k, d in evs:
    if k == b"o": feed(st, d)
    else: cps.append({"mark": d.decode(), "rows": [r.rstrip() for r in s.display], "cursor": [s.cursor.y, s.cursor.x], "alt": False, "ser_len": None, "rt_ok": None})
print(json.dumps({"engine": "pyte-0.8.2", "feed_ns": feed_ns, "exceptions": errors // (repeat + 1), "checkpoints": cps}))
