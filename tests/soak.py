#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Long-running sessions: daemon memory and input latency while apps stream output for a while.

usage: ATERMON_BIN=target/release/atermon python3 tests/soak.py [seconds=600] [out.json]
Sessions: a fast output loop, htop, `top -d 0.2`, and an idle bash used to measure input->screen latency
every second. A lazy attached client (never reads) is kept around to exercise resync under load.
"""
import json, os, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
DUR = int(sys.argv[1]) if len(sys.argv) > 1 else 600
TMP = tempfile.mkdtemp(prefix="atermon-soak-")
os.environ["ATERMON_SOCKET"] = os.path.join(TMP, "run", "a.sock")
daemon = subprocess.Popen([BIN, "daemon"])
for _ in range(100):
    try:
        c = atermon.connect(name="soak")
        break
    except OSError:
        time.sleep(0.05)


def rss_kb(pid):
    with open(f"/proc/{pid}/status") as fh:
        return next(int(line.split()[1]) for line in fh if line.startswith("VmRSS"))


env = {"PS1": "$ ", "LANG": "C.UTF-8", "HOME": TMP}
c.create(["sh", "-c", "i=0; while :; do i=$((i+1)); echo \"line $i $(date +%s%N)\"; done"], name="flood", env=env)
c.create(["htop", "-d", "2"], name="htop", env=env)
c.create(["top", "-d", "0.2"], name="top", env=env)
b = c.create(["bash", "--norc", "--noprofile", "-i"], name="probe", env=env)
c.wait(b, regex=r"(?m)^\$ ?$")
lazy = atermon.connect(name="lazy")
lazy.attach("flood")  # never reads its events

samples, t_end, i = [], time.monotonic() + DUR, 0
while time.monotonic() < t_end:
    i += 1
    t = time.monotonic()
    c.input(b, text=f"echo p{i}\r")
    c.wait(b, regex=rf"(?m)^p{i}$", timeout=10)
    lat = (time.monotonic() - t) * 1000
    if i % 50 == 0:
        c.input(b, text="clear\r")
    samples.append({"t": round(DUR - (t_end - t)), "latency_ms": round(lat, 1), "rss_kb": rss_kb(daemon.pid),
                    "flood_rev": c.info("flood")["revision"]})
    time.sleep(max(0, 1 - (time.monotonic() - t)))

lat = sorted(s["latency_ms"] for s in samples)
q = lambda p: lat[min(len(lat) - 1, int(p * len(lat)))]
first, last = samples[min(5, len(samples) - 1)]["rss_kb"], samples[-1]["rss_kb"]
summary = {"engine": os.environ.get("ATERMON_ENGINE", "ghostty"), "seconds": DUR, "probes": len(samples),
           "latency_ms": {"p50": q(0.5), "p95": q(0.95), "p99": q(0.99), "max": lat[-1]},
           "rss_kb": {"after_5s": first, "end": last, "max": max(s["rss_kb"] for s in samples)},
           "flood_revisions": samples[-1]["flood_rev"], "sessions_alive": sum(not s["exited"] for s in c.list())}
print(json.dumps(summary, indent=1))
c.call("daemon.shutdown")
daemon.wait(timeout=10)
if len(sys.argv) > 2:
    with open(sys.argv[2], "w") as fh:
        json.dump({"summary": summary, "samples": samples}, fh)
