#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Four short demonstrations of Atermon on an unmodified vim. Linux, macOS and Windows; needs `atermon` and `vim`.

    python3 examples/demo.py [devices|together|agent|takeover|all] [--show-links]

The "agent" here is a scripted client using the same calls an MCP agent makes (observe, find, act), so the run is
reproducible without a model. To put a real agent in its place, see examples/README.md.
Links contain access tokens; they are shortened unless you pass --show-links."""
import os, shutil, subprocess, sys, tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = shutil.which("atermon") or os.environ.get("ATERMON_BIN") or "atermon"
VIM = shutil.which("vim.basic") or shutil.which("vim")
SHOW = "--show-links" in sys.argv
DIR = tempfile.mkdtemp(prefix="atermon-demo-")


def say(who, what):
    print(f"[{who:>6}] {what}", flush=True)


def link(u):
    return u if SHOW else u.split("#")[0] + "#token=..."


def screen(c, s, top=0, n=8):
    rows = c.text(s).splitlines()[top:top + n]
    print("         | " + "\n         | ".join(rows), flush=True)


def start(c, name, lines):
    path = os.path.join(DIR, f"{name}.txt")
    with open(path, "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    subprocess.run([BIN, "rm", name], capture_output=True)
    s = c.create([VIM, "-u", "NONE", "-N", "-i", "NONE", path], name=name, cols=80, rows=12, cwd=DIR)
    c.wait(s, text=lines[0])
    return s, path


def devices():
    """1. One unmodified app, reachable from a terminal, a browser and a phone at the same time."""
    you = atermon.connect(name="laptop")
    s, _ = start(you, "notes", ["shopping list", "- milk"])
    web = subprocess.run([BIN, "web", "--addr", "127.0.0.1:0"], capture_output=True, text=True).stdout.split()[-1]
    share = you.share(s, write=False)
    say("you", f"vim runs in session {s}. Full-access browser link (loopback only): {link(web)}")
    say("you", f"view-only link for one session, e.g. for a phone: {link(share['url'])}")
    say("you", "from any terminal: `atermon attach notes`; from another machine: "
               "`atermon --remote ssh://you@this-host attach notes`")
    phone = atermon.connect(url=share["url"])  # the same WebSocket transport the browser uses
    you.input(s, text="Go- eggs\x1b")  # a new line, typed in vim
    you.wait(s, text="- eggs")
    a, b = you.snapshot(s), phone.snapshot(s)
    say("phone", f"sees revision {b['revision']} (laptop: {a['revision']}); same text: {a['text'] == b['text']}")
    try:
        phone.input(s, text="x")
    except atermon.AtermonError as e:
        say("phone", f"typing refused, the link is view-only: {e.code}")
    say("phone", f"other sessions are invisible to this link: {[x['name'] for x in phone.list()]}")
    screen(you, s, n=4)


def together():
    """2. A person and an agent in the same app; each sees what the other did."""
    human, agent = atermon.connect(name="human"), atermon.connect(name="agent")
    s, path = start(human, "plan", ["release plan", "- write the README"])
    agent.observe(s, render=True)  # the agent's baseline
    human.input(s, text="Go- record the demos\x1b")
    human.wait(s, text="record the demos")
    human.wait(s, gone="-- INSERT --")
    v = agent.observe(s, since_last=True, render=True)["view"]
    say("agent", "observe since_last shows only what changed:")
    print("         | " + "\n         | ".join(v.splitlines()[1:5]), flush=True)
    r = agent.act(s, [{"keys": ["G", "o"]}, {"text": "- check the links (added by the agent)"}, {"keys": ["esc"]},
                      {"text": ":w\r", "wait": {"text": "written"}}])
    say("agent", f"act: delivered {r['completed']}/{r['steps']} steps")
    say("human", f"sees the agent's line on screen and in the file: {'agent' in open(path).read()}")
    screen(human, s, n=5)


def agent_demo():
    """3. Compact observations, locating visible text, and an input guarded by what is on screen."""
    c = atermon.connect(name="agent")
    s, _ = start(c, "config", ["[server]", "timeout = 30", "retries = 3", "# TODO: lower the timeout"])
    sizes = {d: len(c.observe(s, render=True, detail=d)["view"]) for d in ("brief", "normal", "full")}
    region = len(c.observe(s, render=True, detail="full", rows=[1, 2])["view"])
    say("agent", f"view size in characters: brief {sizes['brief']}, normal {sizes['normal']}, "
                 f"full {sizes['full']}, full detail of rows 1-2 only {region}")
    m = c.find(s, text="timeout = 30")["matches"]
    say("agent", f"find 'timeout = 30': row {m[0]['row']}, ref {m[0]['ref']}, ambiguous: {len(m) > 1}")
    # guarded: the keys go only if 'timeout = 30' is still on screen where the agent saw it
    r = c.act(s, [{"keys": ["2", "G", "$", "x", "x", "A"], "target": {"find": "timeout = 30"}},
                  {"text": "10", "wait": {"text": "timeout = 10"}}, {"keys": ["esc"]}])
    say("agent", f"guarded edit: delivered {r['completed']}/{r['steps']}" + (f" ({r['error']['code']})" if r["error"] else ""))
    r = c.act(s, [{"keys": ["d", "d"], "target": {"find": "timeout = 30"}}])
    e = r["error"]
    say("agent", f"same guard again, now that the text is gone: refused ({e['code']}); "
                 f"anything sent: {e.get('sent', 'nothing')}")
    screen(c, s, n=4)


def takeover():
    """4. A person takes over from an agent mid-task, without restarting or modifying the app."""
    human, agent = atermon.connect(name="human"), atermon.connect(name="agent")
    s, path = start(human, "log", ["work log"])
    pid = human.info(s)["pid"]
    for i in (1, 2):
        agent.act(s, [{"keys": ["G", "o"]}, {"text": f"agent: step {i}"}, {"keys": ["esc"]}])
    say("agent", "wrote steps 1 and 2")
    human.acquire(s)
    say("human", "takes control (in the browser this is the Take control button)")
    r = agent.act(s, [{"keys": ["G", "o"]}, {"text": "agent: step 3"}, {"keys": ["esc"]}])
    e = r["error"]
    say("agent", f"step 3 refused: {e['code']}; sent: {e.get('sent', 'nothing')}. It waits instead of forcing.")
    human.input(s, text="Go>> human: fixed step 2 by hand\x1b")
    human.wait(s, text="fixed step 2")
    human.release(s)
    say("human", "releases control")
    r = agent.act(s, [{"keys": ["G", "o"]}, {"text": "agent: step 3"}, {"keys": ["esc"]},
                      {"text": ":w\r", "wait": {"text": "written"}}])
    say("agent", f"resumes: delivered {r['completed']}/{r['steps']}")
    say("you", f"same process throughout: pid {pid} -> {human.info(s)['pid']}; file now:")
    print("         | " + open(path).read().rstrip().replace("\n", "\n         | "), flush=True)


DEMOS = {"devices": devices, "together": together, "agent": agent_demo, "takeover": takeover}

if __name__ == "__main__":
    if not VIM:
        sys.exit("demo needs vim on PATH")
    subprocess.run([BIN, "ls"], capture_output=True, check=True)  # starts the daemon if needed
    picks = [a for a in sys.argv[1:] if not a.startswith("--")] or ["all"]
    for name, fn in DEMOS.items():
        if "all" in picks or name in picks:
            print(f"\n== {fn.__doc__.strip()}", flush=True)
            fn()
    for name in ("notes", "plan", "config", "log"):
        subprocess.run([BIN, "rm", name], capture_output=True)
