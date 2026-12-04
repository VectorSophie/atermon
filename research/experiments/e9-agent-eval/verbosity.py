#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""View size per detail level on the E9 apps' first screens (o200k tokens), and how much of the element
section repeats text the rows already show. usage: verbosity.py OUT.md (daemon socket in ATERMON_SOCKET)"""
import re, sys, time
import harness as h

tok = lambda s: len(h.ENC.encode(s))  # noqa: E731
c = h.atermon.connect(name="verbosity")
out = ["| app | text | brief | normal (auto) | full | full, 3-row region | element section | quoted element text |",
       "|---|---|---|---|---|---|---|---|"]
for name, t in h.TASKS.items():
    d = h.tempfile.mkdtemp()
    t["setup"](d)
    s = c.create(t["argv"], name=f"v-{name}", cwd=d, cols=100, rows=30, env={"HOME": d, "TERM": "xterm-256color"})
    c.wait(s, regex=t["ready"], timeout=20)
    if name == "shell-count":
        c.input(s, text="ls -la; head -5 app.log\r")
    time.sleep(1.5)
    o = c.observe(s, render=True)
    auto = o["view"]
    sizes = {lvl: tok(c.observe(s, render=True, detail=lvl)["view"]) for lvl in ("brief", "normal", "full")}
    sel = [e for e in o["elements"] if e["kind"] == "highlight"] or o["elements"] or [{"row": 0}]
    r0 = sel[0]["row"]
    region = tok(c.observe(s, render=True, detail="full", rows=[max(0, r0 - 1), r0 + 1])["view"])
    els = auto.partition("-- elements --\n")[2]
    quoted = "".join(re.findall(r'"((?:[^"\\]|\\.)*)"', els))
    text = "\n".join(c.snapshot(s)["text"]).rstrip("\n")
    out.append(f"| {name} | {tok(text)} | {sizes['brief']} | {tok(auto)} | {sizes['full']} | {region} | "
               f"{tok(els)} | {tok(quoted)} |")
    c.remove(s)
open(sys.argv[1], "w").write("\n".join(out) + "\n")
print("\n".join(out))
