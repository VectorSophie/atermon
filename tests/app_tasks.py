#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tasks in real applications outside the compatibility corpus (debuggers, wizards, Git workflows, Windows
administrative tools, multilingual text). Each task is checked independently of the screen where possible (the
file on disk, `git`, package.json), and each declares the outcome it expects:

  completed  the task was done, and the check confirms it
  refused    Atermon stopped instead of guessing (ambiguous, no_progress, ...), and nothing was damaged
  defect     anything else: a wrong result, a false success, an unexpected error or a different outcome
  skipped    the application is not installed (or not on this platform)

usage: ATERMON_BIN=target/release/atermon[.exe] python tests/app_tasks.py [name filter...] [--json OUT]
Runs a private daemon with its own socket and profile directory, in temporary directories; the applications
only touch files there. Exit status 1 if any task is a defect. Each defect keeps a diagnostics directory (the
traceback, every session's state and screen with scrollback, the daemon log), named in the summary and the JSON."""
import json, os, shutil, subprocess, sys, tempfile, time, traceback

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "sdk", "python"))
import atermon  # noqa: E402

WIN = os.name == "nt"
EXE = ".exe" if WIN else ""
BIN = os.path.abspath(os.environ.get("ATERMON_BIN", os.path.join(ROOT, "target", "release", "atermon" + EXE)))
TMP = tempfile.mkdtemp(prefix="atermon-tasks-")
os.environ["ATERMON_SOCKET"] = os.path.join(TMP, "run", "endpoint" if WIN else "s.sock")
os.environ["ATERMON_APPS"] = os.path.join(TMP, "apps")  # taught profiles stay here
PY = sys.executable
TASKS = []


class Skip(Exception):
    pass


def task(expect, needs=(), windows=False):
    def deco(fn):
        TASKS.append((fn.__name__, expect, needs, windows, fn))
        return fn
    return deco


def fresh_dir():
    return tempfile.mkdtemp(dir=TMP)


def rows(c, s):
    return [r for r in c.observe(s)["text"] if r.strip()]


def send(c, s, text=None, keys=None):
    """Input, then wait until the app reacted (a new revision): a later wait cannot pass on the old screen."""
    rev = c.observe(s)["revision"]
    if text is not None:
        c.input(s, text=text)
    if keys:
        c.input(s, keys=keys)
    c.wait(s, revision_gt=rev, timeout=10)


def git(repo, *args):
    r = subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    return r.stdout


def repo(commits=1):
    d = fresh_dir()
    git(d, "init", "-q")
    for k, v in (("user.email", "t@example.invalid"), ("user.name", "t"), ("core.autocrlf", "false")):
        git(d, "config", k, v)
    for i in range(commits):
        with open(os.path.join(d, f"f{i}.txt"), "w") as f:
            f.write(f"{i}\n")
        git(d, "add", ".")
        git(d, "commit", "-qm", f"c{i}")
    return d


PS = ["powershell.exe", "-NoLogo", "-NoProfile", "-NoExit", "-Command", "function prompt { 'PS> ' }"]
PS_READY = r"(?m)^PS> ?$"


# ---------- editors and Unicode ----------

@task("completed", needs=["edit"], windows=True)
def msedit_save_korean(c):
    """Microsoft Edit: type Korean and ASCII, Ctrl+S; the bytes on disk are exact UTF-8."""
    d = fresh_dir()
    s = c.create(["edit", "memo.txt"], cwd=d)
    c.wait(s, text="memo.txt", timeout=15)
    send(c, s, text="안녕하세요 atermon 한글")
    c.input(s, keys=["ctrl+s"])
    p = os.path.join(d, "memo.txt")
    for _ in range(100):
        if os.path.exists(p) and os.path.getsize(p):
            break
        time.sleep(0.05)
    assert open(p, "rb").read().decode("utf-8") == "안녕하세요 atermon 한글"
    return "file on disk matches"


@task("completed", needs=["edit"], windows=True)
def msedit_menu_select(c):
    """Microsoft Edit: open the File menu with a click on its label, then `select` an item with no profile."""
    s = c.create(["edit", "x.txt"], cwd=fresh_dir())
    c.wait(s, text="x.txt", timeout=15)
    label = c.find(s, regex=r"\(F\)")["matches"][0]
    rev = c.observe(s)["revision"]
    c.click(s, target=label["ref"])
    c.wait(s, revision_gt=rev, timeout=5)
    c.wait(s, regex=r"Ctrl\+Q", timeout=5)  # the menu's last item shows its shortcut
    assert "panel" in c.outline(s), c.outline(s)
    items = [r for r in rows(c, s)[1:] if "Ctrl+" in r or "…" in r]
    target = items[-2].strip(" │").split("  ")[0].strip()  # one above the last item
    r = c.select(s, target)
    assert r["ok"] and target in r["focus"]["text"], r
    return f"select({target!r}) in {r['keys_sent']} keys"


@task("completed", needs=["edit"], windows=True)
def msedit_teach_and_reuse(c):
    """Teach "type text and save" by two demonstrations with other values, reuse it on another file."""
    d = fresh_dir()
    for f, v in (("one.txt", "first value"), ("two.txt", "zz")):
        s = c.create(["edit", f], cwd=d)
        c.wait(s, text=f, timeout=15)
        c.record_start(s)
        send(c, s, text=v)
        send(c, s, keys=["ctrl+s"])
        c.record_stop(s, app="edit", op="write", params={"text": v}, description="type text and save")
        c.remove(s)
    s = c.create(["edit", "reuse.txt"], cwd=d)
    c.wait(s, text="reuse.txt", timeout=15)
    r = c.run_op(s, "edit", "write", {"text": "second 값"}, candidate=True)
    assert r["ok"], r
    p = os.path.join(d, "reuse.txt")
    for _ in range(60):
        if os.path.exists(p) and open(p, encoding="utf-8").read() == "second 값":
            return f"verification {r['verification']}; file on disk matches"
        time.sleep(0.05)
    raise AssertionError("the file was not written")


@task("completed", needs=["nvim", "git"])
def git_rebase_squash_in_nvim(c):
    """`git rebase -i` with Neovim as the editor: squash the last commit; git confirms two commits remain."""
    d = repo(3)
    env = {"GIT_EDITOR": "nvim --clean", "GIT_SEQUENCE_EDITOR": "nvim --clean"}
    s = c.create(["git", "rebase", "-i", "HEAD~2"], cwd=d, env=env)
    c.wait(s, regex=r"(?m)^pick [0-9a-f]+ c2", timeout=20)
    c.input(s, keys=["esc", "j"])
    c.input(s, text="cwsquash")
    c.input(s, keys=["esc"])
    send(c, s, text=":wq\r")
    c.wait(s, text="This is a combination of 2 commits", timeout=15)
    c.input(s, text=":wq\r")
    c.wait(s, exit=True, timeout=15)
    assert git(d, "rev-list", "--count", "HEAD").strip() == "2"
    assert git(d, "log", "-1", "--format=%B").split() == ["c1", "c2"], git(d, "log", "-1", "--format=%B")
    return "git: 2 commits, the last holds c1 and c2"


# ---------- Git prompts ----------

@task("completed", needs=["git"])
def git_add_patch_one_hunk(c):
    """`git add -p`: stage the first hunk, skip the second; `git diff --cached` confirms."""
    d = repo(1)
    lines = [f"line {i}\n" for i in range(40)]
    with open(os.path.join(d, "f.txt"), "w") as f:
        f.writelines(lines)
    git(d, "add", ".")
    git(d, "commit", "-qm", "base")
    lines[2], lines[35] = "CHANGED A\n", "CHANGED B\n"
    with open(os.path.join(d, "f.txt"), "w") as f:
        f.writelines(lines)
    s = c.create(["git", "add", "-p"], cwd=d, env={"GIT_PAGER": "cat"})
    c.wait(s, text="(1/2) Stage this hunk", timeout=15)
    send(c, s, text="y\r")
    c.wait(s, text="(2/2) Stage this hunk", timeout=10)
    c.input(s, text="n\r")
    c.wait(s, exit=True, timeout=10)
    staged = git(d, "diff", "--cached")
    assert "CHANGED A" in staged and "CHANGED B" not in staged, staged
    return "git: exactly the first hunk staged"


@task("completed", needs=["git"])
def git_add_interactive_menu(c):
    """`git add -i`: add untracked, choose item 2 of 3; only that file is staged."""
    d = repo(1)
    for i in range(3):
        with open(os.path.join(d, f"new{i}.txt"), "w") as f:
            f.write("x\n")
    s = c.create(["git", "add", "-i"], cwd=d, env={"GIT_PAGER": "cat"})
    c.wait(s, text="What now>", timeout=15)
    send(c, s, text="4\r")
    c.wait(s, text="Add untracked>>", timeout=10)
    send(c, s, text="2\r")
    send(c, s, text="\r")
    c.wait(s, regex=r"(?s)added 1 path.*What now>", timeout=10)
    c.input(s, text="7\r")
    c.wait(s, exit=True, timeout=10)
    assert git(d, "diff", "--cached", "--name-only").split() == ["new1.txt"]
    return "git: new1.txt staged, nothing else"


# ---------- wizards and debuggers ----------

@task("completed", needs=["npm"])
def npm_init_wizard(c):
    """`npm init`: answer each prompt as it appears; package.json holds every answer."""
    d = fresh_dir()
    s = c.create((["cmd.exe", "/c", "npm", "init"] if WIN else ["npm", "init"]), cwd=d,
                 env={"npm_config_update_notifier": "false"})
    answers = {"package name:": "atermon-probe", "version:": "0.0.7", "description:": "driven by atermon",
               "keywords:": "tui", "author:": "probe", "license:": "MIT"}
    seen = set()
    deadline = time.time() + 90
    while time.time() < deadline:  # npm versions differ in which prompts they ask; answer what is asked
        # a cold npm start took 28 s here, without Atermon
        c.wait(s, regex=r"(?m)(: \(.*\) ?|: ?|Is this OK\? \(yes\) ?)$", timeout=15 if seen else 60)
        last = rows(c, s)[-1]
        if last.startswith("Is this OK?"):
            send(c, s, text="\r")
            break
        prompt = next((q for q in answers if last.startswith(q)), last.split(":")[0] + ":")
        if prompt in seen:  # still on the same prompt: npm has not redrawn yet
            time.sleep(0.05)
            continue
        seen.add(prompt)
        send(c, s, text=answers.get(prompt, "") + "\r")
    c.wait(s, exit=True, timeout=15)
    pj = json.load(open(os.path.join(d, "package.json"), encoding="utf-8"))
    got = (pj["name"], pj["version"], pj["description"], pj["keywords"], pj["author"], pj["license"])
    assert got == ("atermon-probe", "0.0.7", "driven by atermon", ["tui"], "probe", "MIT"), pj
    return f"package.json matches ({len(seen)} prompts)"


@task("completed")
def pdb_breakpoint(c):
    """Python's pdb: break, continue, print a local."""
    d = fresh_dir()
    prog = os.path.join(d, "prog.py")
    with open(prog, "w") as f:
        f.write("def f(n):\n    total = sum(range(n))\n    return total\n\nprint(f(1000))\n")
    s = c.create([PY, "-m", "pdb", prog], cwd=d)
    c.wait(s, text="(Pdb)", timeout=15)
    for cmd, want in (("b 3", "Breakpoint 1"), ("c", r"-> return total"), ("p total", r"(?m)^499500$")):
        send(c, s, text=cmd + "\r")
        c.wait(s, regex=want, timeout=10)
    c.input(s, text="q\r")
    c.wait(s, exit=True, timeout=10)
    return "stopped at line 3, total == 499500"


@task("completed", needs=["node"])
def node_inspect(c):
    """Node's built-in debugger: set a breakpoint, continue, evaluate."""
    d = fresh_dir()
    prog = os.path.join(d, "p.js")
    with open(prog, "w") as f:
        f.write("function f(n) {\n  let total = 0;\n  for (let i = 0; i < n; i++) total += i;\n  return total;\n}\n"
                "console.log(f(1000));\n")
    s = c.create(["node", "inspect", prog], cwd=d)
    c.wait(s, regex=r"(?m)^debug> ?$", timeout=30)
    for cmd, want in (("sb(4)", r"(?m)^debug> ?$"), ("cont", r"> 4 "), ("exec total", r"(?m)^499500$")):
        send(c, s, text=cmd + "\r")
        c.wait(s, regex=want, timeout=15)
    c.input(s, text=".exit\r")
    c.wait(s, exit=True, timeout=15)
    return "stopped at line 4, total == 499500"


# ---------- Windows shells and administrative tools ----------

@task("completed", windows=True)
def ps_tab_completion(c):
    s = c.create(PS)
    c.wait(s, regex=PS_READY, timeout=20)
    c.input(s, text="Get-ChildIt")
    c.input(s, keys=["tab"])
    c.wait(s, text="Get-ChildItem", timeout=10)
    return "completed to Get-ChildItem"


@task("refused", windows=True)
def ps_menu_complete_select(c):
    """PSReadLine's completion grid also puts the item on the command line: `select` reports `ambiguous`
    instead of guessing which one moves."""
    s = c.create(PS)
    c.wait(s, regex=PS_READY, timeout=20)
    c.input(s, text="Get-Proc")
    c.input(s, keys=["ctrl+space"])
    c.wait(s, text="Get-ProcessMitigation", timeout=10)
    r = c.select(s, "Get-ProcessMitigation")
    if r["ok"]:
        return "completed", f"select reached it: {r['focus']['text']!r}"
    assert r["error"]["code"] == "ambiguous", r
    return f"select: ambiguous after {r['keys_sent']} key(s)"


@task("completed", windows=True)
def ps_confirm_prompt(c):
    """Remove-Item -Confirm, answered no, yes, no: exactly the middle file is gone."""
    d = fresh_dir()
    for i in range(3):
        open(os.path.join(d, f"t{i}.tmp"), "w").close()
    s = c.create(PS, cwd=d)
    c.wait(s, regex=PS_READY, timeout=20)
    send(c, s, text="Remove-Item *.tmp -Confirm\r")
    for answer, target in (("n", "t0.tmp"), ("y", "t1.tmp"), ("n", "t2.tmp")):
        c.wait(s, regex=rf"(?s){target}.*\[Y\][^\n]*\n[^\n]*:\s*\z", timeout=10)
        send(c, s, text=answer + "\r")
    c.wait(s, regex=r"(?m)^PS>\s*\z", timeout=10)
    assert sorted(os.listdir(d)) == ["t0.tmp", "t2.tmp"], os.listdir(d)
    return "disk: t1.tmp removed, t0 and t2 kept"


@task("completed", windows=True)
def cmd_choice_set_p_pause(c):
    """cmd's `choice`, `set /p` (Korean prompt and answer) and `pause`."""
    s = c.create(["cmd.exe", "/q", "/k", "prompt $G"], cwd=fresh_dir())
    c.wait(s, regex=r"(?m)^>", timeout=10)
    send(c, s, text="choice /c ync /m Proceed\r")
    c.wait(s, text="[Y,N,C]?", timeout=10)
    send(c, s, text="c")
    send(c, s, text="echo LEVEL=%errorlevel%\r")  # a separate line: cmd expands %vars% when it reads a line
    c.wait(s, regex=r"(?m)^LEVEL=3$", timeout=10)
    send(c, s, text="set /p NAME=이름? \r")
    c.wait(s, text="이름?", timeout=10)
    send(c, s, text="세종\r")
    send(c, s, text="echo HELLO-[%NAME%]\r")
    c.wait(s, regex=r"(?m)^HELLO-\[세종\]$", timeout=10)
    send(c, s, text="pause\r")
    c.wait(s, regex=r"\. \. \.", timeout=10)
    send(c, s, keys=["space"])
    c.wait(s, regex=r"(?m)^>\s*\z", timeout=10)
    return "choice -> 3, set /p -> 세종, pause released"


@task("completed", windows=True)
def netsh_context(c):
    """netsh (read-only): enter the interface context, list interfaces, leave."""
    s = c.create(["netsh.exe"])
    c.wait(s, regex=r"(?m)^netsh>", timeout=15)
    send(c, s, text="interface\r")
    c.wait(s, regex=r"(?m)^netsh interface>", timeout=10)
    send(c, s, text="show interface\r")
    c.wait(s, regex=r"(?s)-{20,}.*\nnetsh interface>\s*\z", timeout=15)
    n = sum(1 for r in rows(c, s) if r.split() and r.split()[0] not in ("netsh", "netsh>") and "  " in r.strip())
    send(c, s, text="bye\r")
    c.wait(s, exit=True, timeout=10)
    return f"{n} table rows; exit observed"


@task("completed", needs=["ftp"], windows=True)
def ftp_offline(c):
    """ftp.exe without a connection: its help and exit."""
    s = c.create(["ftp.exe"])
    c.wait(s, regex=r"(?m)^ftp> ?$", timeout=15)
    send(c, s, text="help\r")
    c.wait(s, text="ascii", timeout=10)
    c.input(s, text="bye\r")
    c.wait(s, exit=True, timeout=10)
    return "help listed, exit observed"


# ---------- multilingual text and volume ----------

@task("completed")
def unicode_rendering(c):
    """Wide, combining, emoji and fullwidth text as printed: the rows read back exactly."""
    samples = ["한국어 텍스트", "日本語テキスト", "中文文本", "ok 🙂 👍🏽 🇰🇷", "é ä ñ", "ＡＢＣ１２３"]
    code = ("import sys, time\nsys.stdout.reconfigure(encoding='utf-8')\nfor s in sys.argv[1:]: print('<' + s + '>')\n"
            "print('END')\ntime.sleep(30)")
    s = c.create([PY, "-c", code, *samples], cols=60, rows=12, env={"PYTHONIOENCODING": "utf-8"})
    c.wait(s, regex=r"(?m)^END$", timeout=15)
    got = rows(c, s)[: len(samples)]
    assert got == [f"<{x}>" for x in samples], got
    return f"{len(samples)} rows exact"


@task("completed", windows=True)
def psreadline_cjk_cursor(c):
    """Korean and Japanese typed into PSReadLine: the cursor lands after the wide characters, the echo is exact."""
    s = c.create(PS, cols=60)
    c.wait(s, regex=PS_READY, timeout=20)
    send(c, s, text="'한글日本'")
    c.wait(s, text="'한글日本'", timeout=10)
    c.wait(s, quiet_ms=200, timeout=5)  # PSReadLine hides the cursor while it redraws the line
    cur = c.observe(s)["cursor"]
    assert cur["col"] == len("PS> ") + 1 + 8 + 1, cur  # four wide characters are eight cells
    send(c, s, text="\r")
    c.wait(s, regex=r"(?m)^한글日本$", timeout=10)
    return f"cursor column {cur['col']}"


@task("completed")
def flood_200k_lines(c):
    """200,000 lines of output: the final screen is exact."""
    s = c.create([PY, "-c", "import sys\nfor i in range(200000): sys.stdout.write(f'{i}\\n')"])
    t = time.time()
    c.wait(s, exit=True, timeout=120)
    took = time.time() - t
    last = rows(c, s)[-1]
    assert last == "199999", last
    return f"exited after {took:.1f} s; last row exact"


def diagnose(c, name, detail, tb):
    """Keep what a defect left behind, before the sessions are removed: intermittent failures happen once."""
    d = os.path.join(TMP, "diagnostics", name)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "report.txt"), "w", encoding="utf-8") as f:
        f.write(f"{name}: {detail}\n{time.strftime('%Y-%m-%d %H:%M:%S')} {sys.platform} "
                f"python {sys.version.split()[0]}\n\n{tb}")
    for s in c.list():
        try:
            o = c.observe(s["id"], history=1000)
            with open(os.path.join(d, f"session-{s['id']}.json"), "w", encoding="utf-8") as f:
                json.dump({"info": c.info(s["id"]), "observe": o}, f, ensure_ascii=False, indent=1)
        except atermon.AtermonError as e:
            open(os.path.join(d, f"session-{s['id']}.error"), "w").write(str(e))
    log = os.path.join(os.path.dirname(os.environ["ATERMON_SOCKET"]), "daemon.log")
    if os.path.exists(log):
        shutil.copy(log, d)
    return d


def run(selected):
    subprocess.run([BIN, "ls"], capture_output=True, timeout=30)  # the private daemon
    c = atermon.connect(name="tasks", autostart=False)
    out = []
    for name, expect, needs, windows, fn in TASKS:
        if selected and not any(a in name for a in selected):
            continue
        t, tb = time.time(), ""
        try:
            if windows and not WIN:
                raise Skip("Windows only")
            missing = [n for n in needs if not shutil.which(n)]
            if missing:
                raise Skip("not installed: " + ", ".join(missing))
            r = fn(c)
            outcome, detail = r if isinstance(r, tuple) else ("completed" if expect == "completed" else "refused", r)
            if outcome != expect:
                outcome, detail = "defect", f"expected {expect}, got {outcome}: {detail}"
                tb = "(no exception: the task returned)\n"
        except Skip as e:
            outcome, detail = "skipped", str(e)
        except Exception as e:  # noqa: BLE001
            outcome, detail = "defect", f"{type(e).__name__}: {e}"
            tb = traceback.format_exc()
            print(tb, file=sys.stderr, flush=True)
        diag = diagnose(c, name, detail, tb) if outcome == "defect" else None
        for s in c.list():  # each task cleans up after itself; leftovers are shown, then removed
            if outcome == "defect" and not s["exited"]:
                detail += "\n      screen: " + " | ".join(rows(c, s["id"])[-6:])
            c.remove(s["id"])
        out.append({"task": name, "expect": expect, "outcome": outcome, "ms": round((time.time() - t) * 1000),
                    "detail": detail, **({"diagnostics": diag} if diag else {})})
        print(f"{outcome:9} {out[-1]['ms']:>7} ms  {name}: {detail}", flush=True)
    subprocess.run([BIN, "shutdown"], capture_output=True, timeout=30)
    return out


if __name__ == "__main__":
    args = sys.argv[1:]
    dest = args[args.index("--json") + 1] if "--json" in args else None
    names = [a for i, a in enumerate(args) if a != "--json" and (i == 0 or args[i - 1] != "--json")]
    res = run(names)
    counts = {k: sum(r["outcome"] == k for r in res) for k in ("completed", "refused", "defect", "skipped")}
    for r in res:
        if r["outcome"] == "defect":
            print(f"DEFECT {r['task']}: {r['detail'].splitlines()[0]}\n       diagnostics: {r['diagnostics']}")
    print(" · ".join(f"{v} {k}" for k, v in counts.items()))
    if dest:
        with open(dest, "w", encoding="utf-8") as f:
            json.dump({"platform": sys.platform, "atermon": subprocess.run([BIN, "--version"], capture_output=True,
                       text=True).stdout.strip(), "tasks": res}, f, ensure_ascii=False, indent=1)
    sys.exit(1 if counts["defect"] else 0)
