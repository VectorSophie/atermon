#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""E10 experiment D: one demonstration compiled into an operation vs the literal macro (the same keys replayed).

Pickers that print the choice give an independent check. One demonstration per app picks ITEM with plain arrow
keys and Enter, naming the value (params item=ITEM). Variants: same item; another item; the list shuffled; a
long list with the item offscreen. A macro cannot take a different item, so for "other" it replays as recorded
(the honest literal baseline).
usage (atermon-dev): ATERMON_BIN=... python3 demo_bench.py OUT.json
"""
import json, os, random, shlex, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "..", "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
T = tempfile.mkdtemp(prefix="e10d-")
os.environ.update(ATERMON_SOCKET=f"{T}/s", ATERMON_APPS=f"{T}/apps", HOME=f"{T}/h")
os.makedirs(f"{T}/h")
OUT = f"{T}/chosen"
BASE = ["apple", "banana", "cherry", "damson", "elder", "fig", "grape", "hazel"]
ITEM, OTHER = "elder", "banana"


def pickers(items):
    q = " ".join(shlex.quote(i) for i in items)
    menu = " ".join(f"{n} {shlex.quote(i)}" for n, i in enumerate(items))  # tags are numbers (printed)
    return {
        "gum": f"gum choose --height 10 {q} > {OUT}",
        "fzf": f"printf '%s\\n' {q} | fzf --reverse --no-sort --height 12 > {OUT}",
        "whiptail": f"whiptail --menu Pick 16 40 8 {menu} 2> {OUT}",
        "dialog": f"dialog --menu Pick 16 40 8 {menu} 2> {OUT}",
    }


def start(c, app, items):
    if os.path.exists(OUT):
        os.remove(OUT)
    s = c.create(["sh", "-c", pickers(items)[app]], cols=80, rows=24, env={"TERM": "xterm-256color"})
    c.wait(s, text=items[0], timeout=10)
    time.sleep(0.4)
    return s


def chosen(c, s, items):
    try:
        c.wait(s, exit=True, timeout=5)
    except atermon.AtermonError:
        return None
    got = open(OUT).read().strip() if os.path.exists(OUT) else ""
    return items[int(got)] if got.isdigit() else got  # whiptail/dialog print the tag


def main():
    random.seed(10)
    shuffled = BASE[:]
    while shuffled.index(ITEM) == BASE.index(ITEM):
        random.shuffle(shuffled)
    long = [f"item{i:02}" for i in range(40)]
    long.insert(25, ITEM)
    variants = [("same", BASE, ITEM), ("other item", BASE, OTHER), ("shuffled", shuffled, ITEM),
                ("long, offscreen", long, ITEM)]
    subprocess.run([BIN, "ls"], capture_output=True)
    res = []
    with atermon.connect() as c:
        for app in ["gum", "fzf", "whiptail", "dialog"]:
            # one demonstration: arrows down to ITEM, Enter (the way a person would do it)
            s = start(c, app, BASE)
            keys = ["down"] * BASE.index(ITEM) + ["enter"]
            c.record_start(s)
            for k in keys:
                c.input(s, keys=[k])
                time.sleep(0.15)
            got = chosen(c, s, BASE)
            r = c.record_stop(s, app=app, op="pick", params={"item": ITEM}, effect="change")
            c.remove(s)
            demo = {"app": app, "demonstration_ok": got == ITEM, "op_toml": r.get("op_toml"), "notes": r.get("notes")}
            print(json.dumps(demo), flush=True)
            for name, items, want in variants:
                row = {"app": app, "variant": name, "want": want}
                s = start(c, app, items)  # literal macro
                for k in keys:
                    c.input(s, keys=[k])
                    time.sleep(0.15)
                row["macro"] = chosen(c, s, items) == want
                c.remove(s)
                s = start(c, app, items)  # compiled operation
                try:
                    o = c.run_op(s, app, "pick", {"item": want}, candidate=True)
                    row["op_reported_ok"] = o["ok"]
                    row["op_error"] = (o.get("error") or {}).get("code")
                except atermon.AtermonError as e:
                    row["op_reported_ok"], row["op_error"] = False, e.code
                row["op"] = chosen(c, s, items) == want
                row["op_false_success"] = row["op_reported_ok"] and not row["op"]
                c.remove(s)
                print(json.dumps(row), flush=True)
                res.append(row)
            res.append(demo)
    subprocess.run([BIN, "shutdown"], capture_output=True)
    json.dump(res, open(sys.argv[1], "w"), indent=1)


if __name__ == "__main__":
    main()
