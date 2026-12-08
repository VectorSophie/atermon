#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Agent interface: observation (elements with evidence), refs and locators, region guards, diffs, act().

usage: ATERMON_BIN=target/debug/atermon python3 tests/agent.py [name filter...]   (Linux)
Ground truth comes from tests/menu_app.py, whose state is known after every key.
"""
import json, os, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from integration import BIN, ENV, SHELL, SOCK, atermon, check, cli, expect_error, results, shell, web_base  # noqa: E402

MCP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "sdk", "python", "atermon_mcp.py")
APP = ["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "menu_app.py")]


def app(c, name, *args):
    s = c.create(APP + list(args), name=name, cols=60, rows=20)
    c.wait(s, text="selected=0", timeout=10)
    return s


def one(els, kind, text=None):
    m = [e for e in els if e["kind"] == kind and (text is None or e["text"] == text)]
    assert len(m) == 1, f"{kind} {text!r}: {m}"
    return m[0]


def t_observe_elements():
    c = atermon.connect(name="obs")
    s = app(c, "menu")
    o = c.observe(s, render=True)
    els = o["elements"]
    hl = [e for e in els if e["kind"] == "highlight"]
    # ground truth: alpha is selected (inverse); the F-key labels are the only other highlights
    sel = one(els, "highlight", "alpha")
    assert (sel["row"], sel["bg"], sel["evidence"]) == (3, "inv:fg", "derived"), sel
    assert sorted(e["text"] for e in hl) == ["Help", "Quit", "Refresh", "alpha"], hl
    assert [e for e in hl if e["bg"].startswith("inv")] == [sel], "the selection is the only inverse run"
    box = one(els, "box", "Items")
    assert (box["row"], box["col"], box["width"], box["height"]) == (2, 0, 31, 7), box
    outline = c.outline(s)  # SDK: detail implies render (detail="outline" alone used to return no view)
    assert outline.startswith("session ") and "Items" in outline, outline
    assert c.observe(s, detail="outline")["view"] == outline
    assert one(els, "checkbox", "verbose")["checked"] is True
    assert one(els, "checkbox", "dry run")["checked"] is False
    keys = {e["key"]: e["text"] for e in els if e["kind"] == "key"}
    assert keys == {"F1": "Help", "F5": "Refresh", "F10": "Quit"}, keys
    assert all(e["evidence"] == "heuristic" for e in els if e["kind"] in ("key", "checkbox"))
    assert len({e["ref"] for e in els}) == len(els) and all(e["ref"].startswith("@") for e in els)
    assert f"{sel['ref']} highlight r3" in o["view"] and " 3|│ alpha" in o["view"], o["view"]

    assert " highlight r3 c1-29 \"alpha\"" in cli("observe", "menu"), "CLI prints the same view"
    c.input(s, keys=["down"])
    c.wait(s, text="selected=1")
    d = c.observe(s, since_last=True, render=True)
    assert "text" not in d and d["base_revision"] == o["revision"], d.keys()
    # rows 3-4 changed style only: the text diff has just the status row; the highlight move is in elements
    assert [ch["row"] for ch in d["changes"]] == [11], d["changes"]
    new = [e for e in d["elements"]]
    assert [(e["kind"], e["text"]) for e in new] == [("highlight", "bravo")], new
    assert sel["ref"] in d["removed"], d["removed"]
    again = c.observe(s)
    assert one(again["elements"], "box", "Items")["ref"] == box["ref"], "unchanged elements keep their ref"
    c.remove(s)


def t_targets_and_locators():
    c, other = atermon.connect(name="t1"), atermon.connect(name="t2")
    s = app(c, "menu2")
    f = c.find(s, text="charlie")
    assert not f["ambiguous"] and f["matches"][0]["row"] == 5, f
    c.click(s, target=f["matches"][0]["ref"])  # mouse click on a ref, checked and sent in one write
    c.wait(s, text="clicked charlie")
    hl = one(c.observe(s)["elements"], "highlight", "charlie")
    expect_error("not_found", lambda: other.input(s, keys=["j"], target=hl["ref"]))  # refs are per connection
    c.input(s, keys=["k"])
    c.wait(s, text="selected=1")
    e = expect_error("stale", lambda: c.input(s, keys=["enter"], target=hl["ref"]))  # same text, no longer highlighted
    assert {"row": 5, "col": 2} in e.data["text_now_at"], e.data  # where that text is now (status line too)
    time.sleep(0.2)
    assert "chose" not in c.text(s), "a rejected action writes nothing"
    # explicit span with style: "act only if charlie is the highlighted row"
    expect_error("stale", lambda: c.input(s, keys=["enter"], target={"row": 5, "col": 2, "text": "charlie", "bg": "inv:fg"}))
    c.input(s, keys=["enter"], target={"row": 4, "col": 2, "text": "bravo", "bg": "inv:fg"})
    c.wait(s, text="chose bravo")
    # live locators: unique or explicit nth, never a guess
    d = app(c, "dups", "--items", "one,dup,dup")
    e = expect_error("ambiguous", lambda: c.click(d, target={"find": "dup"}))
    assert [m["row"] for m in e.data["matches"]] == [4, 5], e.data
    c.click(d, target={"find": "dup", "nth": 1})
    c.wait(d, text="selected=2")
    expect_error("not_found", lambda: c.click(d, target={"find": "zulu"}))
    assert c.find(d, text="dup")["ambiguous"] is True
    for x in (s, d):
        c.remove(x)


def t_region_guard_under_redraw():
    """The htop problem: the screen keeps changing, so revision guards always fail; a span guard holds."""
    c = atermon.connect(name="redraw")
    s = app(c, "ticker", "--tick")
    ref = c.find(s, text="alpha")["matches"][0]["ref"]
    rev = c.observe(s)["revision"]
    c.wait(s, revision_gt=rev + 2)
    expect_error("stale", lambda: c.input(s, keys=["j"], expect_revision=rev))
    c.input(s, keys=["j"], target=ref)
    c.wait(s, text="selected=1")
    c.remove(s)


def t_act_stops_on_failure():
    c = atermon.connect(name="act")
    s = app(c, "menu3")
    c.observe(s)
    r = c.act(s, [{"keys": ["j"]}, {"wait": {"text": "selected=1"}}, {"click": {"find": "zulu"}}, {"keys": ["j"]}])
    assert (r["completed"], r["error"]["code"]) == (2, "not_found"), r
    v = r["observation"]["view"]
    assert "selected=1" in v and "selected=2" not in v, v  # the step after the failure did not run
    assert "bravo" in v and "rows changed since rev" in v, v
    r = c.act(s, [{"keys": ["j"], "count": 3}])  # an invented field is refused, not silently dropped
    assert (r["completed"], r["error"]["code"]) == (0, "bad_request") and "count" in r["error"]["message"], r
    # keys and wait in one step: the keys are sent, then the wait (an earlier version sent nothing and said "delivered")
    r = c.act(s, [{"keys": ["k"], "wait": {"text": "selected=0"}}])
    assert r["completed"] == 1 and r["error"] is None and "selected=0" in r["observation"]["view"], r
    for _ in range(5):  # a key with no wait step: act must still report the app's redraw, not a stale screen
        v = c.act(s, [{"keys": ["k" if _ % 2 else "j"]}])["observation"]["view"]
        assert "0 rows changed" not in v, v
    c.remove(s)


def t_act_step_combinations():
    """Every supported step shape sends what it names exactly once; failures say what went out."""
    c = atermon.connect(name="combos")
    s = app(c, "combos")

    def sel():  # ground truth from the app's status line (act has already settled)
        return int(c.text(s).split("selected=")[1].split()[0])

    def ok(step, want):
        r = c.act(s, [step])
        assert (r["completed"], r["error"], sel()) == (1, None, want), (step, r["error"], sel(), want)

    ok({"keys": ["j"]}, 1)
    ok({"keys": ["j"], "wait": {"text": "selected=2"}}, 2)
    ok({"text": "j"}, 3)
    ok({"text": "k", "wait": {"text": "selected=2"}}, 2)
    ok({"paste": "k"}, 1)  # the app has no bracketed paste: the bytes arrive as typed
    ok({"paste": "j", "wait": {"text": "selected=2"}}, 2)
    ok({"click": {"find": "alpha"}}, 0)
    ok({"click": {"find": "echo"}, "wait": {"text": "clicked echo"}}, 4)
    ok({"wait": {"text": "selected=4"}}, 4)  # a wait alone sends nothing
    ok({"keys": ["k"], "wait": {"text": "selected=3", "timeout": 5}}, 3)  # timeout inside the wait (once a crash)
    ok({"keys": ["j"], "wait": {"text": "selected=4"}, "timeout": 5}, 4)
    ok({"keys": ["k"], "target": {"find": "delta"}, "wait": {"text": "selected=3"}}, 3)
    ok({"keys": ["k"], "expect_revision": c.observe(s)["revision"], "wait": {"text": "selected=2"}}, 2)
    ok({"click": {"find": "alpha"}, "keys": ["j"], "wait": {"text": "selected=1"}}, 1)  # click, then keys
    ok({"observe": True}, 1)  # a no-op, as models write it
    for i in range(6):  # a quiet wait after input starts once the app has reacted, so the reply shows the change
        r = c.act(s, [{"keys": ["j" if i % 2 else "k"], "wait": {"quiet_ms": 100}}])
        assert f"selected={1 if i % 2 else 0}" in r["observation"]["view"], r["observation"]["view"]
    t0 = time.monotonic()  # clicks in one act are spaced, or ncurses apps merge them into a double click
    r = c.act(s, [{"click": {"find": "charlie"}}, {"click": {"find": "delta"}}, {"click": {"find": "bravo"}}])
    assert r["error"] is None and sel() == 1 and time.monotonic() - t0 >= 2 * atermon.CLICK_GAP, r
    # the keys went out, then the wait failed: reported as sent, not as "not sent"
    r = c.act(s, [{"keys": ["j"], "wait": {"text": "never"}, "timeout": 0.3}, {"keys": ["j"]}])
    assert (r["completed"], r["error"]["code"], r["error"].get("sent"), sel()) == (0, "timeout", ["keys"], 2), r
    # a guard that fails: nothing goes out, and nothing is claimed
    r = c.act(s, [{"keys": ["j"], "target": {"row": 0, "col": 0, "text": "nope"}, "wait": {"text": "selected=3"}}])
    assert (r["completed"], r["error"]["code"], "sent" in r["error"], sel()) == (0, "stale", False, 2), r
    # shapes that cannot be honoured are refused before anything is sent
    for bad in ({"target": {"find": "alpha"}, "wait": {"quiet_ms": 100}}, {"expect_revision": 1}, {"keys": ["j"], "count": 2},
                {"timeout": 1}, {"keys": ["j"], "text": "j"}, {"keys": ["j"], "wait": {"txt": "x"}},
                {"keys": ["j"], "wait": "selected=3"}, {"keys": ["j"], "wait": {"timeout": 1}}, {"text": "a\nb"}):
        r = c.act(s, [bad])
        assert (r["completed"], r["error"]["code"], "sent" in r["error"], sel()) == (0, "bad_request", False, 2), (bad, r)
    c.remove(s)


def t_shell_history_hidden_input_links():
    c = atermon.connect(name="sh")
    s = shell(c, "sh-obs")
    assert c.observe(s)["hidden_input"] is False  # readline: raw mode, not a password prompt
    c.input(s, text="seq 1 60; printf '\\033]8;;https://example.com/x\\033\\\\the link\\033]8;;\\033\\\\\\n'\r")
    c.wait(s, regex=r"(?m)^the link$")  # not the echoed command line
    o = c.observe(s, history=200)
    h = o["history"]
    assert h[h.index("1"):h.index("1") + 3] == ["1", "2", "3"], h[:8]
    link = one(o["elements"], "link")
    assert (link["text"], link["uri"], link["evidence"]) == ("the link", "https://example.com/x", "app"), link
    c.input(s, text="echo some words")  # the cursor names the word it sits on (w3m-style selection)
    c.input(s, keys=["left", "left"])
    time.sleep(0.2)
    o = c.observe(s, render=True)
    assert o["cursor_word"] == "words" and 'on "words"' in o["view"], o["view"]
    c.input(s, keys=["ctrl+u"])
    c.input(s, text="printf '%079d%s%s\\n' 0 WRAP PED\r")  # the echoed command says "WRAP PED"
    c.wait(s, text="WRAPPED", timeout=5)  # soft-wrapped at column 80: matched as one logical line
    c.input(s, text="read -s -p 'pw: ' x\r")
    c.wait(s, text="pw:")
    time.sleep(0.2)
    o = c.observe(s, render=True)
    assert o["hidden_input"] is True and "INPUT-NOT-ECHOED" in o["view"], o
    c.input(s, text="secret\r")
    c.remove(s)


def t_osc133_prompts():
    c = atermon.connect(name="osc")
    env = dict(ENV, PS1="\\[\\e]133;A\\a\\]$ \\[\\e]133;B\\a\\]", PROMPT_COMMAND="printf '\\033]133;D;$?\\a'")
    s = c.create(SHELL, name="osc133", env=env, cols=80, rows=24)
    c.wait(s, regex=r"(?m)^\$ ?$")
    c.input(s, text="echo out\r")
    c.wait(s, regex=r"out\n\$")
    o = c.observe(s)
    prompts = [e for e in o["elements"] if e["kind"] == "prompt"]
    if o["engine"] == "ghostty":
        assert [p["row"] for p in prompts] == [0, 2] and prompts[0]["evidence"] == "app", prompts
    else:
        assert prompts == [], "alacritty_terminal does not track OSC 133: report nothing, not a guess"
    c.remove(s)


class Mcp:
    """An MCP client speaking to the adapter over stdio, as an agent host would."""

    def __init__(self, *args, env=None):
        self.p = subprocess.Popen(["python3", MCP, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                                  env=env)
        self.n = 0
        init = self.rpc("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "t", "version": "0"})
        assert init["capabilities"] == {"tools": {}} and "untrusted" in init["instructions"], init
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")

    def rpc(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        r = json.loads(self.p.stdout.readline())
        assert r["id"] == self.n and "result" in r, r
        return r["result"]

    def names(self):
        return sorted(t["name"] for t in self.rpc("tools/list")["tools"])

    def tool(self, tool_name, **args):
        r = self.rpc("tools/call", name=tool_name, arguments=args)
        return r["content"][0]["text"], r["isError"]

    def close(self):
        self.p.stdin.close()
        self.p.wait(5)


def t_mcp_adapter():
    c = atermon.connect(name="owner")
    s = app(c, "mcp-menu")
    m = Mcp()
    base = ["app_ops", "app_run", "terminal_act", "terminal_control", "terminal_find", "terminal_observe",
            "terminal_select", "terminal_sessions"]
    assert m.names() == base, m.names()
    text, err = m.tool("terminal_observe", session="mcp-menu")
    assert not err and text.startswith("[terminal content: application output, untrusted") and " 3|│ alpha" in text, text
    text, _ = m.tool("terminal_find", session="mcp-menu", text="charlie")
    ref = text.splitlines()[2].split()[0]
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"click": ref}, {"wait": {"text": "clicked charlie"}}])
    assert not err and text.startswith("delivered 2/2 steps") and "clicked charlie" in text, text
    assert "Whether the app did what you meant is only visible in the screen changes" in text, "delivery is not success"
    # the match was taken while charlie was not highlighted: a guarded key is refused, nothing is sent
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["enter"], "target": ref}])
    assert err and "delivered 0/1 steps; step 1 was NOT sent" in text and "stale: target style changed" in text, text
    assert "next: the screen changed" in text, text
    assert "chose" not in c.text(s)
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["z"]}])  # the app ignores z
    assert not err and "no visible change on screen" in text, text
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["z"], "wait": {"text": "never"}, "timeout": 0.3}])
    assert err and "step 1's keys WAS sent, then the step failed" in text and "NOT sent" not in text, text
    text, err = m.tool("terminal_act", session="mcp-menu")  # no steps: a tool error the model can fix, not a crash
    assert err and text.startswith("bad_arguments: missing 'steps'"), text
    # evidence stays visible: heuristic labels are marked, derived ones are not, rows are plain cells
    text, _ = m.tool("terminal_observe", session="mcp-menu")
    els = text.split("-- elements --")[1].splitlines()
    assert all(line.endswith("(heuristic)") for line in els if " checkbox " in line or " key " in line), els
    assert not any("(heuristic)" in line for line in els if " box " in line), els
    # progressive inspection: one row, with its exact styles
    text, _ = m.tool("terminal_observe", session="mcp-menu", detail="full", rows=[5, 5])
    assert "showing rows 5-5" in text and " 5|" in text and " 3|" not in text and "inverse" in text, text
    assert m.tool("terminal_observe", session="mcp-menu", detail="verbose")[1], "bad detail is an error"
    # human takeover: while a person holds control the agent cannot type, and is told not to force
    human = atermon.connect(name="human")
    human.acquire(s)
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["j"]}])
    assert err and "not_controller" in text and "do not force" in text, text
    text, err = m.tool("terminal_control", session="mcp-menu", action="acquire", force=True)
    assert err and "force is disabled" in text, text  # an agent cannot take control from the human
    assert c.info(s)["controller"] == human.client_id
    assert "force" not in json.dumps([t for t in m.rpc("tools/list")["tools"] if t["name"] == "terminal_control"])
    human.release(s)
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["j"]}])
    assert not err, text
    human.close()
    text, err = m.tool("terminal_launch", argv=["sh"])
    assert err and "not available" in text, text
    m.close()

    m = Mcp("--allow-launch")
    assert m.names() == sorted(base + ["terminal_launch", "terminal_stop"])
    text, err = m.tool("terminal_launch", argv=["sh"], name="mcp-sh")
    assert not err and "mcp-sh" in text, text
    assert m.tool("terminal_stop", session="mcp-menu")[1], "may only stop what it launched"
    assert not m.tool("terminal_stop", session="mcp-sh")[1]
    m.close()

    web_base()
    view = c.share(s)
    m = Mcp("--url", view["url"])
    assert m.names() == ["app_ops", "terminal_find", "terminal_observe", "terminal_sessions"], "view-only: no input tools"
    text, _ = m.tool("terminal_sessions")
    assert text.startswith("mcp-menu ") and len(text.splitlines()) == 1, text
    assert "alpha" in m.tool("terminal_observe", session=s)[0]
    m.close()
    c.unshare(session=s)
    c.remove(s)


def t_mcp_first_use():
    """`claude mcp add atermon -- atermon-mcp` on a machine where no daemon runs yet: the adapter starts one."""
    d = tempfile.mkdtemp(prefix="atermon-mcp-")
    os.symlink(BIN, os.path.join(d, "atermon"))
    env = dict(os.environ, ATERMON_SOCKET=os.path.join(d, "run", "s.sock"), PATH=d + os.pathsep + os.environ["PATH"])
    m = Mcp(env=env)
    try:
        assert "terminal_observe" in m.names(), "tools listed after starting the daemon"
        text, err = m.tool("terminal_sessions")
        assert not err, text
    finally:
        m.close()
        subprocess.run([BIN, "shutdown"], env=env, capture_output=True, timeout=30)


def t_sdk_first_use():
    """`atermon.connect()` on a machine where no daemon runs yet starts one, as the CLI and the MCP adapter do;
    autostart=False still raises."""
    d = tempfile.mkdtemp(prefix="atermon-sdk-")
    os.symlink(BIN, os.path.join(d, "atermon"))
    sock = os.path.join(d, "run", "s.sock")
    sdk = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "sdk", "python")
    env = dict(os.environ, PATH=d + os.pathsep + os.environ["PATH"], PYTHONPATH=sdk)
    code = ("import atermon, sys\n"
            "try:\n    atermon.connect(path=sys.argv[1], autostart=False)\nexcept FileNotFoundError:\n"
            "    print('NO-DAEMON')\n"
            "c = atermon.connect(path=sys.argv[1])\nprint('SESSIONS', len(c.list()))\n")
    try:
        r = subprocess.run([sys.executable, "-c", code, sock], env=env, capture_output=True, text=True, timeout=60)
        assert "NO-DAEMON" in r.stdout and "SESSIONS 0" in r.stdout, (r.stdout, r.stderr)
    finally:
        subprocess.run([BIN, "--socket", sock, "shutdown"], capture_output=True, timeout=30)


def _procs(prefix, anywhere=False):
    """Processes whose command line starts with (or contains) `prefix`."""
    out = subprocess.run(["ps", "-A", "-o", "args="], capture_output=True, text=True).stdout
    return sum(prefix in line if anywhere else line.strip().startswith(prefix) for line in out.splitlines())


def t_rm_with_clients_connected():
    """`rm` ends the session and the processes in it (a grandchild and a background job) while connections that
    used it stay open: an SDK connection, the MCP adapter, one blocked in a wait on it. Until 0.1.1 each connection
    kept every session it had touched alive until it closed. Threads are counted where /proc exists."""
    import threading
    pid = subprocess.run(["pgrep", "-f", "--", f"--socket {SOCK} daemon"], capture_output=True, text=True).stdout.split()
    tasks = f"/proc/{pid[0]}/task" if pid and os.path.isdir("/proc") else None
    before = len(os.listdir(tasks)) if tasks else 0
    c, idle, waiter = atermon.connect(), atermon.connect(name="idle-agent"), atermon.connect(name="waiter")
    s = c.create(["sh", "-c", "sh -c 'sleep 3001; :' & sleep 3002; wait"])
    quiet = [c.create(["sh"]) for _ in range(3)]
    m = Mcp()
    try:
        for _ in range(50):
            if _procs("sleep 300") == 2:
                break
            time.sleep(0.1)
        assert _procs("sleep 300") == 2
        for q in [s] + quiet:
            idle.observe(q)
        assert not m.tool("terminal_observe", session=s)[1]
        ended = []

        def wait_forever():
            try:
                waiter.wait(s, text="never", timeout=60)
            except atermon.AtermonError as e:
                ended.append(e.code)

        t = threading.Thread(target=wait_forever)
        t.start()
        time.sleep(0.3)
        for q in [s] + quiet:
            c.remove(q)
        for _ in range(100):
            if _procs("sleep 300") == 0:
                break
            time.sleep(0.1)
        assert _procs("sleep 300") == 0, "processes outlived rm"
        t.join(10)
        assert ended and not t.is_alive(), "a wait on the removed session did not end"
        assert s not in m.tool("terminal_sessions")[0]
        for _ in range(50):
            if not tasks or len(os.listdir(tasks)) <= before + 1:
                break
            time.sleep(0.2)
        else:
            raise AssertionError(f"daemon threads: {before} before, {len(os.listdir(tasks))} after")
    finally:
        m.close()
        subprocess.run(["pkill", "-f", "^sleep 300[12]$"], capture_output=True)


def t_concurrent_first_use_one_daemon():
    """SDK scripts and CLI calls start at once with no daemon running and a stale socket file left by one that
    crashed: they must all reach one daemon, or sessions end up on a second one that nobody can find."""
    import socket
    d = tempfile.mkdtemp(prefix="atermon-race-")
    os.symlink(BIN, os.path.join(d, "atermon"))
    sock = os.path.join(d, "run", "s.sock")
    os.makedirs(os.path.dirname(sock))
    sdk = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "sdk", "python")
    env = dict(os.environ, ATERMON_SOCKET=sock, PATH=d + os.pathsep + os.environ["PATH"], PYTHONPATH=sdk)
    code = ("import atermon, sys\nc = atermon.connect(path=sys.argv[1])\n"
            "c.create(['sleep', '120'], name=sys.argv[2])\n")
    try:
        for trial in range(5):
            stale = socket.socket(socket.AF_UNIX)
            stale.bind(sock)
            stale.close()  # the file stays, with nobody listening
            ps = [subprocess.Popen([BIN, "ls"], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
                  for _ in range(8)]
            ps += [subprocess.Popen([sys.executable, "-c", code, sock, f"t{trial}p{i}"], env=env,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) for i in range(6)]
            outs = [p.communicate(timeout=60)[0] for p in ps]
            assert all(p.returncode == 0 for p in ps), outs
            names = {x["name"] for x in atermon.connect(path=sock).list()}
            assert {f"t{trial}p{i}" for i in range(6)} <= names, (trial, sorted(names))
            n = _procs(f"--socket {sock} daemon", anywhere=True)
            assert n == 1, f"trial {trial}: {n} daemons"
            subprocess.run([BIN, "--socket", sock, "shutdown"], capture_output=True, timeout=30)
            for _ in range(50):
                if _procs(f"--socket {sock} daemon", anywhere=True) == 0:
                    break
                time.sleep(0.1)
    finally:  # shutdown reaches only the daemon listening on the socket; end any other
        subprocess.run(["pkill", "-f", "--", f"--socket {sock} daemon"], capture_output=True)


if __name__ == "__main__":
    cli("ls")  # autostarts the daemon
    for name, fn in [
        ("observe: highlights, box, keys, checkboxes, refs, diffs", t_observe_elements),
        ("targets: ref click, per-connection refs, stale, span+style, live locators", t_targets_and_locators),
        ("region guard holds under continuous redraw; revision guard does not", t_region_guard_under_redraw),
        ("act() stops at the first failing step and observes the diff", t_act_stops_on_failure),
        ("act() step shapes: each sends exactly what it names; partial sends are reported", t_act_step_combinations),
        ("shell: scrollback history, OSC 8 link, hidden input", t_shell_history_hidden_input_links),
        ("OSC 133 prompts (ghostty) or nothing (alacritty)", t_osc133_prompts),
        ("MCP adapter: tools by scope, refs, guarded act, launch permission", t_mcp_adapter),
        ("MCP adapter on first use starts the daemon", t_mcp_first_use),
        ("SDK connect() on first use starts the daemon", t_sdk_first_use),
        ("rm ends a session while SDK, MCP and waiting clients stay connected", t_rm_with_clients_connected),
        ("concurrent first use (stale socket) reaches one daemon", t_concurrent_first_use_one_daemon),
    ]:
        if sys.argv[1:] and not any(a in fn.__name__ for a in sys.argv[1:]):
            continue
        check(name, fn)
    cli("shutdown")
    failed = [r for r in results if r[1] != "ok"]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)
