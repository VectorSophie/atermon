#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""E10 experiment C: generic `select` (feedback-driven navigation) on real applications, no app knowledge.

For pickers that print their choice (fzf, gum, dialog, whiptail) Enter is pressed after select and the printed
choice is the independent check. Elsewhere the check is the screen (the learned focus is on the target).
usage (atermon-dev): ATERMON_BIN=... python3 select_bench.py OUT.json
"""
import json, os, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "..", "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
TMP = tempfile.mkdtemp(prefix="e10c-")
os.environ["ATERMON_SOCKET"] = os.path.join(TMP, "s")
os.environ["ATERMON_APPS"] = os.path.join(TMP, "apps")
os.environ["HOME"] = os.path.join(TMP, "home")
os.makedirs(os.environ["HOME"])
D = os.path.join(TMP, "files")
os.makedirs(D)
NAMES = ["alpha.txt", "bravo.md", "charlie.py", "delta.log", "echo.json", "foxtrot.csv", "golf.ini", "hotel.sh",
         "india.toml", "juliet.yaml", "kilo.c", "lima.rs"]
for n in NAMES:
    open(os.path.join(D, n), "w").write(n + "\n")
LIST = "\n".join(n.split(".")[0] for n in NAMES)
OUTF = os.path.join(TMP, "chosen")
subprocess.run(["git", "init", "-q", D])
ENV = {"TERM": "xterm-256color", "XDG_CONFIG_HOME": os.path.join(TMP, "cfg"), "XDG_DATA_HOME": os.path.join(TMP, "data")}


def sh(cmd):
    return ["sh", "-c", cmd]


# name, argv, ready text, target, prints-choice?, extra select args
CASES = [
    ("fzf", sh(f"printf '{LIST}\\n' | fzf --reverse > {OUTF}"), "12/12", "hotel", True, {}),
    ("fzf-offscreen", sh(f"seq 1 200 | sed 's/^/item-/' | fzf --reverse --height 15 > {OUTF}"), "200/200", "item-30", True, {}),
    ("gum choose", sh(f"gum choose {' '.join(n.split('.')[0] for n in NAMES)} > {OUTF}"), "alpha", "india", True, {}),
    ("dialog menu", sh(f"dialog --menu Pick 20 40 12 {' '.join(f'{i} {n.split(chr(46))[0]}' for i, n in enumerate(NAMES))} 2> {OUTF}"),
     "Pick", "golf", True, {}),
    ("whiptail menu", sh(f"whiptail --menu Pick 20 40 12 {' '.join(f'{i} {n.split(chr(46))[0]}' for i, n in enumerate(NAMES))} 2> {OUTF}"),
     "Pick", "kilo", True, {}),
    ("mc", ["mc", "--nosubshell", D, D], "alpha.txt", "india.toml", False, {}),
    ("mc, left panel (nth=0)", ["mc", "--nosubshell", D, D], "alpha.txt", "india.toml", False, {"nth": 0}),
    ("ranger", ["ranger", D], "alpha.txt", "golf.ini", False, {}),
    ("nnn", ["nnn", D], "alpha.txt", "foxtrot.csv", False, {}),
    ("htop (live list)", ["htop"], "PID", "htop", False, {}),
    # first run shows a popup that "down" scrolls: select must report no progress, not claim the file
    ("lazygit, first-run popup open", ["lazygit"], "alpha.txt", "echo.json", False, {}),
    ("lazygit files", ["lazygit"], "alpha.txt", "echo.json", False, {}),
]
PREP = {"lazygit files": ["esc"]}  # close the first-run popup (by hand, before select)


def main():
    subprocess.run([BIN, "ls"], capture_output=True, env={**os.environ})
    out = []
    with atermon.connect() as c:
        for name, argv, ready, target, prints, extra in CASES:
            rec = {"app": name, "target": target}
            if os.path.exists(OUTF):
                os.remove(OUTF)
            try:
                s = c.create(argv, cwd=D, env=ENV, cols=100, rows=30)
                c.wait(s, text=ready, timeout=15)
                time.sleep(0.5)
                if name in PREP:
                    c.input(s, keys=PREP[name])
                    time.sleep(0.5)
                t = time.monotonic()
                r = c.select(s, target, max_keys=60, **extra)
                rec.update(ok=r["ok"], keys=r["keys_sent"], evidence=r["evidence"], observed=r["observed"],
                           error=(r.get("error") or {}).get("code"), ms=round((time.monotonic() - t) * 1000))
                if prints and r["ok"]:
                    c.input(s, keys=["enter"])
                    c.wait(s, exit=True, timeout=5)
                    got = open(OUTF).read().strip() if os.path.exists(OUTF) else ""
                    rec["printed"] = got
                    rec["independent"] = got.endswith(target) or got == str([n.split(".")[0] for n in NAMES].index(target)) if got else False
                c.remove(s)
            except Exception as e:  # report, keep going
                rec["exception"] = repr(e)
            print(json.dumps(rec), flush=True)
            out.append(rec)
    subprocess.run([BIN, "shutdown"], capture_output=True)
    json.dump(out, open(sys.argv[1], "w"), indent=1)


if __name__ == "__main__":
    main()
