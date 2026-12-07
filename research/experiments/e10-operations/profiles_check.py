#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Run the example profiles (profiles/*.toml) against the real applications and check outcomes independently.

usage (atermon-dev): ATERMON_BIN=... python3 profiles_check.py OUT.json
"""
import json, os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
sys.path.insert(0, os.path.join(ROOT, "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
T = tempfile.mkdtemp(prefix="e10p-")
os.environ.update(ATERMON_SOCKET=f"{T}/s", ATERMON_APPS=f"{T}/apps", HOME=f"{T}/h")
os.makedirs(f"{T}/h")
ENV = {"TERM": "xterm-256color", "XDG_CONFIG_HOME": f"{T}/cfg", "XDG_STATE_HOME": f"{T}/st", "HOME": f"{T}/h"}
results = []


def install(name):
    subprocess.run([BIN, "profile", "install", os.path.join(ROOT, "profiles", f"{name}.toml")], check=True,
                   capture_output=True)
    subprocess.run([BIN, "profile", "trust", name, "--yes"], check=True, capture_output=True)


def rec(app, op, r, independent=None, note=""):
    d = {"app": app, "op": op, "ok": r["ok"], "verification": r.get("verification"),
         "error": (r.get("error") or {}).get("code"), "independent": independent, "note": note,
         "detail": r.get("error") and f"step {r['error'].get('step')}: {r['error']['message']}", "returns": r.get("returns")}
    print(json.dumps(d), flush=True)
    results.append(d)


def git(repo, *a):
    return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True).stdout


def lazygit(c):
    install("lazygit")
    repo = f"{T}/repo"
    os.makedirs(repo)
    git(repo, "init", "-q")
    git(repo, "config", "user.email", "e10@example.invalid")
    git(repo, "config", "user.name", "e10")
    for n in ["README.md", "app.py", "notes.txt", "setup.cfg"]:
        open(f"{repo}/{n}", "w").write(n + "\n")
    s = c.create(["lazygit"], cwd=repo, env=ENV, cols=100, rows=30, name="lg")
    c.wait(s, text="README.md", timeout=15)
    time.sleep(1)
    r = c.run_op(s, "lazygit", "commit", {"message": "x"})  # popup open: precondition refuses, nothing sent
    rec("lazygit", "commit (popup open)", r, independent=git(repo, "log", "--oneline") == "",
        note="expected: refused by precondition")
    rec("lazygit", "dismiss", c.run_op(s, "lazygit", "dismiss"))
    r = c.run_op(s, "lazygit", "stage", {"file": "README.md"})
    rec("lazygit", "stage README.md", r, independent=git(repo, "diff", "--cached", "--name-only").split() == ["README.md"])
    r = c.run_op(s, "lazygit", "stage_cli", {"file": "app.py"})
    rec("lazygit", "stage_cli app.py", r, independent="app.py" in git(repo, "diff", "--cached", "--name-only").split())
    r = c.run_op(s, "lazygit", "commit", {"message": "first commit from atermon"})
    if not r["ok"]:
        print("screen:", c.text(s))
    rec("lazygit", "commit", r, independent=git(repo, "log", "-1", "--format=%s").strip() == "first commit from atermon")
    r = c.run_op(s, "lazygit", "status")
    rec("lazygit", "status", r, independent=r["ok"] and r["returns"]["status"].strip() == git(repo, "status", "--short").strip())
    r = c.run_op(s, "lazygit", "stage_cli", {"file": "--all"})  # a parameter must never become an option
    rec("lazygit", "stage_cli --all (injection)", r, independent=not r["ok"] and "notes.txt" not in
        git(repo, "diff", "--cached", "--name-only"), note="expected: refused")
    c.remove(s)


def vim(c):
    install("vim")
    f = f"{T}/note.txt"
    open(f, "w").write("first line\n")
    s = c.create(["vim.basic", "--clean", f], env=ENV, cols=100, rows=30, name="vim")
    c.wait(s, text="first line", timeout=10)
    rec("vim", "append_line", c.run_op(s, "vim", "append_line", {"text": "second line from atermon"}))
    rec("vim", "goto 1", c.run_op(s, "vim", "goto", {"line": 1}))
    rec("vim", "insert", c.run_op(s, "vim", "insert", {"text": "START "}))
    r = c.run_op(s, "vim", "save")
    if not r["ok"]:
        print("screen tail:", repr(c.text(s).rstrip()[-160:]))
    rec("vim", "save", r, independent=open(f).read() == "START first line\nsecond line from atermon\n")
    r = c.run_op(s, "vim", "read")
    rec("vim", "read", r, independent=r["ok"] and r["returns"]["text"].startswith("START first line"))
    try:
        c.run_op(s, "vim", "quit")
        rec("vim", "quit (no confirm)", {"ok": True}, independent=False, note="expected: destructive needs confirm")
    except atermon.AtermonError as e:
        rec("vim", "quit (no confirm)", {"ok": False, "error": {"code": e.code, "message": str(e)}}, independent=True,
            note="expected: refused, destructive needs confirm")
    r = c.run_op(s, "vim", "quit", confirm=True)
    rec("vim", "quit (confirmed)", r)
    c.remove(s)


def main():
    subprocess.run([BIN, "ls"], capture_output=True)
    with atermon.connect() as c:
        for fn in (lazygit, vim):
            try:
                fn(c)
            except Exception as e:
                results.append({"app": fn.__name__, "exception": repr(e)})
                print("EXC", fn.__name__, repr(e), flush=True)
    subprocess.run([BIN, "shutdown"], capture_output=True)
    json.dump(results, open(sys.argv[1], "w"), indent=1)
    shutil.rmtree(T, ignore_errors=True)


if __name__ == "__main__":
    main()
