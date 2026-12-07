#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Throughput probe: time `seq 1 N` through a session, optionally with an attached client that never reads.
usage: ATERMON_BIN=... python3 tests/flood.py N [lazy]"""
import os, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/debug/atermon"))
os.environ["ATERMON_SOCKET"] = os.path.join(tempfile.mkdtemp(prefix="atermon-flood-"), "atermon.sock")
n = int(sys.argv[1]) if len(sys.argv) > 1 else 100000
daemon = subprocess.Popen([BIN, "daemon"])
for _ in range(100):
    try:
        c = atermon.connect()
        break
    except OSError:
        time.sleep(0.05)
s = c.create(["bash", "--norc", "--noprofile", "-i"], env={"PS1": "$ "})
c.wait(s, regex=r"(?m)^\$ ?$")
if "lazy" in sys.argv:
    lazy = atermon.connect(name="lazy")
    lazy.attach(s, output=True)
t = time.monotonic()
c.input(s, text=f"seq 1 {n}; echo flood-done\r")
try:
    c.wait(s, regex=r"(?m)^flood-done$", timeout=120)
    dt = time.monotonic() - t
    nbytes = len("".join(f"{i}\n" for i in range(1, n + 1)))
    print(f"seq {n}: {dt:.2f} s, {nbytes / dt / 1e6:.1f} MB/s, revision {c.snapshot(s)['revision']}")
finally:
    c.call("daemon.shutdown")
    daemon.wait(timeout=10)
