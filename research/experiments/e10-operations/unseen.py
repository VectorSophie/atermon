#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""E10 experiment G: applications not used to design the mechanism, and a changed application.

Fixed before the first run (no tuning against it): tig, ncdu, yazi; for each, ONE demonstration (arrow keys to a
named value, then the app's own key), compiled with no hand edits, then run for three other values on changed
content. Plus the vim profile, unmodified, against nvim. Independent checks read the screen or the file system,
never the operation's own report. Results are reported as they come, failures included.
usage (atermon-dev): ATERMON_BIN=... python3 unseen.py OUT.json
"""
import json, os, random, subprocess, sys, tempfile, time

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")
sys.path.insert(0, os.path.join(ROOT, "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
T = tempfile.mkdtemp(prefix="e10g-")
os.environ.update(ATERMON_SOCKET=f"{T}/s", ATERMON_APPS=f"{T}/apps", HOME=f"{T}/h")
os.makedirs(f"{T}/h")
ENV = {"TERM": "xterm-256color", "HOME": f"{T}/h", "XDG_CONFIG_HOME": f"{T}/cfg", "XDG_STATE_HOME": f"{T}/st",
       "XDG_CACHE_HOME": f"{T}/cache", "EDITOR": "true"}
WORDS = ["amber", "basil", "cedar", "delta", "ember", "fjord", "grove", "heron", "iris", "juniper"]
res = []


def out(d):
    print(json.dumps(d), flush=True)
    res.append(d)


def repo(path, subjects):
    os.makedirs(path)
    g = lambda *a: subprocess.run(["git", "-C", path, *a], capture_output=True, check=True)  # noqa: E731
    g("init", "-q")
    g("config", "user.email", "g@example.invalid")
    g("config", "user.name", "g")
    for s in subjects:
        open(f"{path}/f.txt", "a").write(s + "\n")
        g("add", ".")
        g("commit", "-q", "-m", s)


def dirs(path, sizes):
    os.makedirs(path)
    for name, kb in sizes.items():
        os.makedirs(f"{path}/{name}")
        open(f"{path}/{name}/data", "wb").write(b"x" * kb * 1024)


def files(path, names):
    os.makedirs(path)
    for n in names:
        open(f"{path}/{n}.txt", "w").write(f"contents of {n}\n")


# app, argv(dir), ready text, demo keys builder, final key(s), make(dir, variant), independent check(screen, value)
def tig_make(d, v):
    subs = WORDS[:8] if v == 0 else random.sample(WORDS, 9)
    repo(d, [f"commit {s}" for s in subs])
    return subs


def ncdu_make(d, v):
    names = WORDS[:6] if v == 0 else random.sample(WORDS, 7)
    dirs(d, {n: random.randint(4, 64) for n in names})
    return names


def yazi_make(d, v):
    names = WORDS[:6] if v == 0 else random.sample(WORDS, 8)
    files(d, names)
    return names


CASES = [
    # tig: Enter on a commit opens it; the commit message (indented subject) shows in the lower view
    ("tig", lambda d: ["tig"], "commit ", tig_make, ["enter"], "commit {v}",
     lambda scr, v: "Author:" in scr and scr.count(f"commit {v}") >= 2),
    # ncdu: Enter on a directory opens it; the header shows its path
    ("ncdu", lambda d: ["ncdu", "-x", d], "Total disk usage", ncdu_make, ["enter"], "/{v}",
     lambda scr, v: f"--- {T}" in scr and f"/{v} ---" in scr),
    # yazi: hovering a file shows its preview
    ("yazi", lambda d: ["yazi", d], "amber", yazi_make, [], "{v}.txt",
     lambda scr, v: f"contents of {v}" in scr),
]



def main():
    random.seed(7)
    subprocess.run([BIN, "ls"], capture_output=True)
    with atermon.connect() as c:
        for app, argv, ready, make, final, label, check in CASES:
            try:
                d = f"{T}/{app}-0"
                make(d, 0)
                s = c.create(argv(d), cwd=d, env=ENV, cols=100, rows=30)
                c.wait(s, text=ready, timeout=15)
                time.sleep(1)
                demo_v = WORDS[3]  # delta
                target = label.format(v=demo_v)
                # the demonstrator presses down until the item is focused: watch the screen like a person would
                c.record_start(s)
                for _ in range(20):
                    hl =[e for e in c.observe(s, detail="full").get("elements", []) if e.get("kind") == "highlight"]
                    if any(target in e.get("text", "") for e in hl):
                        break
                    c.input(s, keys=["down"])
                    time.sleep(0.25)
                for k in final:
                    c.input(s, keys=[k])
                    time.sleep(0.3)
                time.sleep(1)
                demo_ok = check(c.text(s), demo_v)
                r = c.record_stop(s, app=app, op="open", params={"name": demo_v}, effect="navigate")
                c.remove(s)
                out({"app": app, "demonstration": demo_v, "demo_ok": demo_ok, "op_toml": r.get("op_toml"),
                     "notes": r.get("notes")})
                for v in (1, 2, 3):
                    d = f"{T}/{app}-{v}"
                    want = random.choice([w for w in make(d, v) if w != demo_v])
                    s = c.create(argv(d), cwd=d, env=ENV, cols=100, rows=30)
                    c.wait(s, text=ready if app != "yazi" else want, timeout=15)
                    time.sleep(1)
                    try:
                        o = c.run_op(s, app, "open", {"name": want}, candidate=True)
                        ok, err = o["ok"], (o.get("error") or {}).get("code")
                    except atermon.AtermonError as e:
                        ok, err = False, e.code
                    time.sleep(0.8)
                    ind = check(c.text(s), want)
                    out({"app": app, "value": want, "op_reported_ok": ok, "error": err, "independent": ind,
                         "false_success": ok and not ind})
                    c.remove(s)
            except Exception as e:
                out({"app": app, "exception": repr(e)})
        # a changed application: the vim profile (written against vim.basic), unmodified, on nvim
        try:
            subprocess.run([BIN, "profile", "install", os.path.join(ROOT, "profiles", "vim.toml")], capture_output=True, check=True)
            subprocess.run([BIN, "profile", "trust", "vim", "--yes"], capture_output=True, check=True)
            f = f"{T}/n.txt"
            open(f, "w").write("one\n")
            s = c.create(["nvim", "--clean", f], env=ENV, cols=100, rows=30)
            c.wait(s, text="one", timeout=10)
            steps = [("append_line", {"text": "two from atermon"}), ("goto", {"line": 1}), ("insert", {"text": "> "}),
                     ("save", {})]
            for op, a in steps:
                try:
                    r = c.run_op(s, "vim", op, a)
                    out({"app": "nvim (vim profile)", "op": op, "ok": r["ok"], "verification": r["verification"],
                         "error": (r.get("error") or {}).get("code"), "detail": (r.get("error") or {}).get("message")})
                except atermon.AtermonError as e:
                    out({"app": "nvim (vim profile)", "op": op, "ok": False, "error": e.code})
            out({"app": "nvim (vim profile)", "op": "file check", "independent": open(f).read() == "> one\ntwo from atermon\n",
                 "file": open(f).read()})
            c.remove(s)
        except Exception as e:
            out({"app": "nvim", "exception": repr(e)})
    subprocess.run([BIN, "shutdown"], capture_output=True)
    json.dump(res, open(sys.argv[1], "w"), indent=1)


if __name__ == "__main__":
    main()
