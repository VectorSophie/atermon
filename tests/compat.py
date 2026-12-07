#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""R1 compatibility run: real, unmodified apps driven through the atermon protocol.

For each app:
  1. launch it in a session and interact through `input`/`wait` only, exactly as any client would;
  2. reconnect check: take the attach snapshot's VT, replay it into a fresh session of the same size,
     and compare text rows, cursor and alt-screen with the original (the R0 E6 property, end to end).

usage: ATERMON_BIN=target/release/atermon python3 tests/compat.py [out.json] [app ...]
Coding agents run to their first screen only: no login, no API calls.
"""
import json, os, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/release/atermon"))
TMP = tempfile.mkdtemp(prefix="atermon-compat-")
os.environ["ATERMON_SOCKET"] = os.path.join(TMP, "run", "atermon.sock")
REPO = os.path.join(TMP, "repo")
PROMPT = r"(?m)^\$ ?$"

# (name, category, argv, extra env, steps). Steps:
#   ("wait", cond-dict[, timeout s])  ("text", s)  ("keys", [..])  ("paste", s)  ("check",)  ("exit",)
#   ("mode", name, bool)  ("click", label)  ("click_at", row, col)  ("resize", cols, rows)  ("bottom", text)
S = [
    ("bash", "shell", ["bash", "--norc", "--noprofile", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("text", "echo $((6*7))\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("zsh", "shell", ["zsh", "-f"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("text", "echo $((6*7))\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", "exit\r"), ("exit",)]),
    ("fish", "shell", ["fish", "--no-config"], {},
     [("wait", {"regex": r"> ?$|(?m)>\s*$"}, 15), ("text", "math 6 \\* 7\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", "exit\r"), ("exit",)]),
    ("dash", "shell", ["dash", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("text", "echo $((6*7))\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", "exit\r"), ("exit",)]),
    ("python3", "repl", ["python3", "-q"], {},
     [("wait", {"text": ">>>"}), ("text", "6*7\r"), ("wait", {"regex": r"(?m)^42$"}), ("keys", ["up"]), ("wait", {"regex": r"(?m)^>>> 6\*7$"}), ("keys", ["enter"]), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("node", "repl", ["node"], {},
     [("wait", {"regex": r"(?m)^> ?$"}), ("text", "6*7\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", ".exit\r"), ("exit",)]),
    ("sqlite3", "repl", ["sqlite3"], {},
     [("wait", {"text": "sqlite>"}), ("text", "select 6*7;\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", ".quit\r"), ("exit",)]),
    ("vim", "editor", ["vim.basic", "-u", "NONE", "-N", "f.txt"], {},
     [("wait", {"text": "f.txt"}), ("text", "ihello vim"), ("keys", ["esc"]), ("wait", {"text": "hello vim"}), ("check",), ("text", ":wq\r"), ("exit",), ("file", "f.txt", "hello vim")]),
    ("nvim", "editor", ["nvim", "--clean", "g.txt"], {},
     [("wait", {"text": "g.txt"}), ("text", "ihello nvim"), ("keys", ["esc"]), ("wait", {"text": "hello nvim"}), ("check",), ("text", ":wq\r"), ("exit",), ("file", "g.txt", "hello nvim")]),
    ("nano", "editor", ["nano", "h.txt"], {},
     [("wait", {"text": "GNU nano"}), ("text", "hello nano"), ("wait", {"text": "hello nano"}), ("check",), ("keys", ["ctrl+o"]), ("wait", {"text": "File Name to Write"}), ("keys", ["enter"]), ("wait", {"text": "Wrote"}), ("keys", ["ctrl+x"]), ("exit",), ("file", "h.txt", "hello nano")]),
    ("helix", "editor", ["hx", "k.txt"], {"HELIX_RUNTIME": "/opt/helix-24.07-x86_64-linux/runtime"},
     [("wait", {"text": "k.txt"}), ("text", "ihello helix"), ("keys", ["esc"]), ("wait", {"text": "hello helix"}), ("check",), ("text", ":wq\r"), ("exit",), ("file", "k.txt", "hello helix")]),
    ("emacs", "editor", ["emacs", "-nw", "-Q", "m.txt"], {},
     [("wait", {"text": "m.txt"}), ("text", "hello emacs"), ("wait", {"text": "hello emacs"}), ("check",), ("keys", ["ctrl+x", "ctrl+s"]), ("wait", {"text": "Wrote"}), ("keys", ["ctrl+x", "ctrl+c"]), ("exit",), ("file", "m.txt", "hello emacs")]),
    ("htop", "monitor", ["htop"], {},
     [("wait", {"text": "Quit"}), ("mode", "mouse_tracking", True), ("wait", {"revision_gt": "$rev"}, 5), ("check",), ("keys", ["f10"]), ("exit",)]),
    ("top", "monitor", ["top", "-d", "0.5"], {},
     [("wait", {"text": "load average"}), ("check",), ("text", "q"), ("exit",)]),
    ("btop", "monitor", ["btop"], {"LANG": "C.UTF-8"},
     [("wait", {"regex": "(?i)cpu"}, 15), ("wait", {"quiet_ms": 300}), ("check",), ("text", "q"), ("exit",)]),
    ("watch", "monitor", ["watch", "-n", "0.2", "date +%s%N"], {},
     [("wait", {"text": "Every"}), ("wait", {"revision_gt": "$rev"}, 3), ("check",), ("keys", ["ctrl+c"]), ("exit",)]),
    ("mc", "file manager", ["mc", "-u"], {},
     [("wait", {"text": "Quit"}, 15), ("wait", {"quiet_ms": 300}), ("check",), ("keys", ["f10"]), ("exit",)]),
    ("ranger", "file manager", ["ranger"], {},
     [("wait", {"text": "f.txt"}, 15), ("wait", {"quiet_ms": 300}), ("check",), ("text", "q"), ("exit",)]),
    ("nnn", "file manager", ["nnn"], {},
     [("wait", {"text": "f.txt"}), ("check",), ("text", "q"), ("exit",)]),
    ("less", "cli", ["less", "/etc/os-release"], {},
     [("wait", {"text": "NAME="}), ("check",), ("text", "q"), ("exit",)]),
    ("batcat", "cli", ["batcat", "--paging=always", "--color=always", "/etc/os-release"], {},
     [("wait", {"text": "NAME="}), ("check",), ("text", "q"), ("exit",)]),
    ("fzf", "cli", ["sh", "-c", "seq 100 | fzf; echo picked=$?; sleep 30"], {},
     [("wait", {"text": "100/100"}), ("text", "42"), ("wait", {"text": "1/100"}), ("check",), ("keys", ["enter"]), ("wait", {"text": "picked=0"})]),
    ("dialog", "cli", ["sh", "-c", "dialog --yesno 'Proceed?' 7 30; echo answered=$?; sleep 30"], {},
     [("wait", {"text": "Proceed?"}), ("check",), ("keys", ["enter"]), ("wait", {"text": "answered=0"})]),
    ("whiptail", "cli", ["sh", "-c", "whiptail --msgbox 'Hello whiptail' 8 30; echo ok=$?; sleep 30"], {},
     [("wait", {"text": "Hello whiptail"}), ("check",), ("keys", ["enter"]), ("wait", {"text": "ok=0"})]),
    ("tig", "cli", ["tig"], {"cwd": REPO},
     [("wait", {"text": "initial"}), ("check",), ("text", "q"), ("exit",)]),
    ("lazygit", "cli", ["lazygit"], {"cwd": REPO},
     [("wait", {"regex": "(?i)status|commits"}, 15), ("wait", {"quiet_ms": 500}), ("check",), ("text", "q"), ("exit", 5, ["esc", "q"])]),
    ("tmux", "multiplexer", ["tmux", "-L", "atermon-compat", "-f", "/dev/null", "new-session"], {"PS1": "$ ", "SHELL": "/bin/sh"},
     [("wait", {"text": "[0]"}), ("wait", {"regex": PROMPT}), ("text", "echo $((6*7))\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", "exit\r"), ("exit",)]),
    ("screen", "multiplexer", ["sh", "-c", "mkdir -m 700 -p $HOME/s && SCREENDIR=$HOME/s exec screen -q"], {"PS1": "$ ", "SHELL": "/bin/sh"},
     [("wait", {"regex": PROMPT}), ("text", "echo $((6*7))\r"), ("wait", {"regex": r"(?m)^42$"}), ("check",), ("text", "exit\r"), ("exit",)]),
    ("w3m", "cli", ["w3m", "page.html"], {},
     [("wait", {"text": "Atermon test page"}), ("check",), ("text", "q"), ("wait", {"text": "exit w3m"}), ("text", "y"), ("exit",)]),
    ("ncdu", "cli", ["ncdu", "."], {},
     [("wait", {"regex": "(?i)disk usage"}), ("check",), ("text", "q"), ("exit",)]),
    # R2 interaction cases: mouse, resize, Unicode, bracketed paste
    ("mc-click", "mouse", ["mc", "-u"], {},
     [("wait", {"text": "Quit"}, 15), ("wait", {"quiet_ms": 300}), ("click", "Quit"), ("exit",)]),
    ("htop-click", "mouse", ["htop"], {},
     [("wait", {"text": "Quit"}), ("click", "Quit"), ("exit",)]),
    ("nvim-click", "mouse", ["nvim", "--clean", "lines.txt"], {},
     [("wait", {"text": "line5"}), ("mode", "mouse_tracking", True), ("click_at", 2, 3),
      ("text", ":echo line('.')\r"), ("wait", {"regex": r"(?m)^3\s*$"}), ("text", ":q!\r"), ("exit",)]),
    ("vim-resize", "resize", ["vim.basic", "-u", "NONE", "-N", "lines.txt"], {},
     [("wait", {"text": "line5"}), ("resize", 60, 20), ("text", ":echo &columns &lines\r"), ("wait", {"text": "60 20"}),
      ("check",), ("text", ":q!\r"), ("exit",)]),
    ("htop-resize", "resize", ["htop"], {},
     [("wait", {"text": "Quit"}), ("resize", 72, 18), ("wait", {"quiet_ms": 300}), ("bottom", "F1Help"), ("check",), ("keys", ["f10"]), ("exit",)]),
    ("bash-resize", "resize", ["bash", "--norc", "--noprofile", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("resize", 132, 43), ("text", "stty size\r"), ("wait", {"regex": r"(?m)^43 132$"}), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("unicode", "unicode", ["bash", "--norc", "--noprofile", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("text", "cat u.txt\r"), ("wait", {"text": "end"}), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("colors", "colour", ["bash", "--norc", "--noprofile", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("text", "cat colors.vt\r"), ("wait", {"text": "truecolor"}), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("bash-paste", "modes", ["bash", "--norc", "--noprofile", "-i"], {"PS1": "$ "},
     [("wait", {"regex": PROMPT}), ("mode", "bracketed_paste", True), ("paste", "echo pasted-$((1+1))"),
      ("wait", {"text": "echo pasted-"}), ("keys", ["enter"]), ("wait", {"regex": r"(?m)^pasted-2$"}), ("check",), ("keys", ["ctrl+d"]), ("exit",)]),
    ("vim-paste", "modes", ["vim.basic", "-u", "NONE", "-N", "p.txt"], {},
     [("wait", {"text": "p.txt"}), ("mode", "bracketed_paste", True), ("text", "i"), ("paste", "if x:\n    y\n"), ("keys", ["esc"]), ("text", ":wq\r"), ("exit",),
      ("file", "p.txt", "if x:\n    y\n")]),
    ("codex", "coding agent", ["codex"], {},
     [("wait", {"quiet_ms": 1500}, 30), ("check",), ("first_screen",)]),
    ("opencode", "coding agent", ["opencode"], {},
     [("wait", {"quiet_ms": 2000}, 40), ("check",), ("first_screen",)]),
    ("gemini", "coding agent", ["gemini"], {},
     [("wait", {"quiet_ms": 2000}, 40), ("check",), ("first_screen",)]),
    ("claude", "coding agent", ["claude"], {},
     [("wait", {"quiet_ms": 2000}, 40), ("check",), ("first_screen",)]),
]


def setup_repo():
    os.makedirs(REPO, exist_ok=True)
    g = lambda *a: subprocess.run(["git", "-C", REPO, *a], check=True, capture_output=True)
    g("init", "-q")
    g("-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "initial")


def replay_matches(c, snap, cols, rows):
    """Replay snapshot VT into a fresh session (raw tty, no translation) and compare."""
    f = os.path.join(TMP, "replay.vt")
    with open(f, "w", encoding="utf-8") as fh:
        fh.write(snap["vt"])
    r = c.create(["sh", "-c", f"stty raw -echo; cat {f}; exec sleep 30"], cols=cols, rows=rows)
    try:
        c.wait(r, quiet_ms=300, timeout=5)
        again = c.snapshot(r, format="both")
        diffs = [i for i, (a, b) in enumerate(zip(snap["text"], again["text"])) if a != b]
        problems = []
        if diffs:
            i = diffs[0]
            problems.append(f"{len(diffs)} rows differ, first row {i}: {snap['text'][i]!r} vs {again['text'][i]!r}")
        if (snap["cursor"]["row"], snap["cursor"]["col"]) != (again["cursor"]["row"], again["cursor"]["col"]):
            problems.append(f"cursor {snap['cursor']} vs {again['cursor']}")
        if snap["modes"]["alt_screen"] != again["modes"]["alt_screen"]:
            problems.append("alt_screen differs")
        return problems, again["vt"] == snap["vt"]
    finally:
        c.remove(r)


def run_one(c, name, cat, argv, env, steps):
    env = dict(env)
    cwd = env.pop("cwd", TMP)
    home = os.path.join(TMP, "home-" + name)
    os.makedirs(home, exist_ok=True)
    env = {"HOME": home, "LANG": "C.UTF-8", **env}
    rec = {"app": name, "category": cat, "argv": argv, "result": "ok", "notes": []}
    t0 = time.monotonic()
    s = c.create(argv, cwd=cwd, env=env, cols=100, rows=30)
    try:
        for step in steps:
            kind = step[0]
            rec["step"] = repr(step)
            if kind == "wait":
                cond = {k: (c.info(s)["revision"] if v == "$rev" else v) for k, v in step[1].items()}
                c.wait(s, timeout=step[2] if len(step) > 2 else 10, **cond)
            elif kind == "text":
                c.input(s, text=step[1])
            elif kind == "keys":
                c.input(s, keys=step[1])
            elif kind == "paste":
                c.input(s, paste=step[1])
            elif kind == "mode":
                got = c.snapshot(s)["modes"][step[1]]
                assert got == step[2], f"mode {step[1]} is {got}"
            elif kind in ("click", "click_at"):
                if kind == "click":  # click the label's second cell, searching from the bottom row up
                    rows = c.snapshot(s)["text"]
                    row = next(i for i in range(len(rows) - 1, -1, -1) if step[1] in rows[i])
                    col = rows[row].index(step[1]) + 1  # ponytail: char index == cell index only for narrow text
                else:
                    row, col = step[1], step[2]
                c.click(s, row, col)
            elif kind == "resize":
                c.resize(s, step[1], step[2])
            elif kind == "bottom":
                last = c.snapshot(s)["text"][-1]
                assert step[1] in last, f"last row is {last!r}"
            elif kind == "check":
                snap = c.attach(s, output=False)  # what a reconnecting client receives
                rec["alt_screen"] = snap["modes"]["alt_screen"]
                rec["mouse"] = snap["modes"]["mouse_tracking"]
                rec["vt_bytes"] = len(snap["vt"].encode())
                problems = replay_matches(c, snap, snap["cols"], snap["rows"])
                rec["reconnect"] = "exact" if not problems[0] else "; ".join(problems[0])
                rec["vt_equal"] = problems[1]  # colours/attributes too, not just text: informational
                c.call("session.detach", session=s)
            elif kind == "exit":
                timeout = step[1] if len(step) > 1 else 5
                try:
                    c.wait(s, exit=True, timeout=timeout)
                except atermon.AtermonError:
                    if len(step) > 2:  # fallback keys (first-run popups etc.)
                        c.input(s, keys=step[2])
                        c.wait(s, exit=True, timeout=timeout)
                        rec["notes"].append(f"needed fallback keys {step[2]}")
                    else:
                        raise
                rec["exit_code"] = c.info(s)["exit_code"]
            elif kind == "file":
                with open(os.path.join(cwd, step[1])) as fh:
                    got = fh.read()
                assert step[2] in got, f"{step[1]} contains {got!r}"
            elif kind == "first_screen":
                rows = [r.strip() for r in c.snapshot(s)["text"] if r.strip()]
                rec["first_screen"] = rows[:6]
        rec.pop("step", None)
    except Exception as e:
        rec["result"] = "FAIL"
        rec["error"] = str(e)
        rec["screen"] = [r for r in c.snapshot(s)["text"] if r.strip()][:12]
    finally:
        rec["revision"] = c.info(s)["revision"]
        rec["ms"] = int((time.monotonic() - t0) * 1000)
        c.remove(s)
    return rec


def main():
    out = sys.argv[1] if len(sys.argv) > 1 and sys.argv[1].endswith(".json") else None
    only = [a for a in sys.argv[1:] if not a.endswith(".json")]
    setup_repo()
    files = {
        "f.txt": "",
        "lines.txt": "".join(f"line{i}\n" for i in range(1, 6)),
        "u.txt": "한글 wide ✓ café e\u0301 😀 👍🏽 tab\tend\n",
        "page.html": "<title>t</title><h1>Atermon test page</h1><p><a href='page.html'>a link</a>",
        "colors.vt": "".join(f"\x1b[{30 + i}m{i}\x1b[0m \x1b[{100 + i}mbg\x1b[0m " for i in range(8))
        + "\x1b[1mbold\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munder\x1b[0m \x1b[7mreverse\x1b[0m "
        + "\x1b[38;5;208m256\x1b[0m \x1b[38;2;10;200;120;48;2;40;0;80mtruecolor\x1b[0m\n",
    }
    for f, body in files.items():
        with open(os.path.join(TMP, f), "w", encoding="utf-8") as fh:
            fh.write(body)
    daemon = subprocess.Popen([BIN, "daemon"], stderr=open(os.path.join(TMP, "daemon.log"), "w"))
    for _ in range(100):
        try:
            c = atermon.connect(name="compat")
            break
        except OSError:
            time.sleep(0.05)
    engine = os.environ.get("ATERMON_ENGINE", "ghostty")
    results = []
    for name, cat, argv, env, steps in S:
        if only and name not in only:
            continue
        if shutil.which(argv[0]) is None:
            results.append({"app": name, "category": cat, "result": "skipped", "notes": [f"{argv[0]} not installed"]})
            continue
        r = run_one(c, name, cat, argv, env, steps)
        results.append(r)
        extra = r.get("error") or ""
        print(f"{r['result']:5} {name:11} {cat:13} reconnect={r.get('reconnect', '-'):6} vt={'=' if r.get('vt_equal') else '≠' if 'vt_equal' in r else '-'} rev={r['revision']:<5} {r['ms']:>6} ms {extra}", flush=True)
        if r["result"] != "ok":
            for row in r.get("screen", []):
                print(f"        | {row}")
        if r.get("first_screen"):
            print(f"        first screen: {r['first_screen'][:3]}")
    c.call("daemon.shutdown")
    daemon.wait(timeout=10)
    ok = sum(r["result"] == "ok" for r in results)
    checked = [r for r in results if "reconnect" in r]
    exact = sum(r["reconnect"] == "exact" for r in checked)
    vt = sum(r["vt_equal"] for r in checked)
    ran = sum(r["result"] != "skipped" for r in results)
    print(f"\n{engine}: {ok}/{ran} interaction ok, {exact}/{len(checked)} exact reconnect (text, cursor, modes), "
          f"{vt}/{len(checked)} identical VT incl. colours")
    if out:
        with open(out, "w") as fh:
            json.dump({"engine": engine, "atermon": subprocess.run([BIN, "--version"], capture_output=True, text=True).stdout.strip(), "results": results}, fh, indent=1)
    return 0 if ok == ran else 1


if __name__ == "__main__":
    sys.exit(main())
