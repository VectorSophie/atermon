#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Native Windows host: the parts of integration.py and agent.py that do not depend on a POSIX shell.
usage: ATERMON_BIN=target\\debug\\atermon.exe python tests/windows.py      (Windows; a fresh daemon in a temp dir)"""
import json, os, select, socket, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", os.path.join(ROOT, "target", "debug", "atermon.exe")))
EP = os.path.join(tempfile.mkdtemp(prefix="atermon-win-"), "endpoint")
os.environ["ATERMON_SOCKET"] = EP
CMD = ["cmd.exe", "/q", "/k", "prompt $G"]  # prompt is ">"
results = []


def cli(*args):
    return subprocess.run([BIN, *args], capture_output=True, text=True, timeout=30)


def check(name, fn):
    try:
        fn()
        results.append((name, "ok", ""))
    except Exception as e:  # noqa: BLE001
        results.append((name, "FAIL", repr(e)))


def expect_error(code, fn):
    try:
        fn()
    except atermon.AtermonError as e:
        assert e.code == code, (e.code, e.message)
        return e
    raise AssertionError(f"expected {code}")


def t_autostart_and_endpoint():
    r = cli("ls")
    assert r.returncode == 0, r.stderr
    addr, token = open(EP, encoding="utf-8").read().split()
    assert addr.startswith("127.0.0.1:") and len(token) == 48, addr


def t_token_required():
    addr = open(EP, encoding="utf-8").read().split()[0]
    host, port = addr.rsplit(":", 1)
    for hello in ({}, {"token": "0" * 48}):
        s = socket.create_connection((host, int(port)))
        f = s.makefile("rwb")
        f.write((json.dumps({"id": 1, "method": "hello", "params": hello}) + "\n").encode())
        f.flush()
        r = json.loads(f.readline())
        assert r["error"]["code"] == "unauthorized", r
        assert f.readline() == b"", "a failed hello closes the connection"
        s.close()
    # unauthenticated connections: bounded (64), and closed if silent for 5 s
    # (which of the 65 is over the bound depends on task scheduling, so watch them all)
    socks = [socket.create_connection((host, int(port))) for _ in range(65)]
    closed, t0 = {}, time.monotonic()
    while len(closed) < 65 and time.monotonic() - t0 < 12:
        ready, _, _ = select.select([s for s in socks if s not in closed], [], [], 0.2)
        for s in ready:
            if s.recv(1) == b"":
                closed[s] = time.monotonic() - t0
    early = sorted(t for t in closed.values() if t < 2)
    assert len(early) == 1, f"over the bound: one closed at once, got {len(early)}"
    assert len(closed) == 65 and max(closed.values()) >= 4, "silent ones closed after the authentication timeout"
    for s in socks:
        s.close()
    assert cli("ls").returncode == 0, "the owner still connects"


def t_shell_io():
    c = atermon.connect(name="win")
    s = c.create(CMD, name="cmd1", cols=80, rows=24)
    c.wait(s, text=">", timeout=10)
    c.input(s, text="echo one-%COMPUTERNAME:~0,0%two\r")
    c.wait(s, text="one-two", timeout=10)
    assert "one-two" in c.text(s)
    r = cli("show", "cmd1")
    assert "one-two" in r.stdout, r


def t_observe_find_act():
    c = atermon.connect(name="agent")
    s = "cmd1"
    v = c.observe(s, render=True)
    assert "one-two" in v["view"], v["view"][:300]
    hits = c.find(s, text="one-two")["matches"]
    assert len(hits) >= 1
    r = c.act(s, [{"text": "echo guarded\r", "target": {"find": "one-two", "nth": 0}, "wait": {"regex": "(?m)^guarded", "timeout": 5}}])
    assert r["completed"] == r["steps"] == 1, r
    r = c.act(s, [{"keys": ["enter"], "target": {"find": "no-such-text"}}])
    assert r["completed"] == 0 and r["error"]["code"] in ("not_found", "stale"), r
    assert "sent" not in r["error"], r


def t_control_and_takeover():
    human, agent = atermon.connect(name="human"), atermon.connect(name="agent")
    human.acquire("cmd1")
    try:
        expect_error("not_controller", lambda: agent.input("cmd1", text="x"))
        e = expect_error("controlled", lambda: agent.acquire("cmd1"))
        assert "force" not in e.message, e.message
    finally:
        human.release("cmd1")
    agent.input("cmd1", text="rem ok\r")


def t_web():
    owner = atermon.connect(name="owner")
    owner.create(CMD, name="cmd2")  # kill_rm uses it too
    if "share" not in owner.capabilities:
        print("     (web feature not built: skipped)")
        return
    r = cli("web", "--addr", "127.0.0.1:0")
    assert r.returncode == 0, r.stderr
    url = r.stdout.strip().split()[-1]
    assert url.startswith("http://127.0.0.1:"), url
    c = atermon.connect(url=url)
    assert any(x["name"] == "cmd1" for x in c.list())
    sh = atermon.connect(name="o").share("cmd1", write=False)
    v = atermon.connect(url=sh["url"])
    assert [x["name"] for x in v.list()] == ["cmd1"]
    expect_error("unauthorized", lambda: v.input("cmd1", text="x"))
    expect_error("not_found", lambda: v.text("cmd2"))


def t_mcp():
    mcp = os.path.join(ROOT, "sdk", "python", "atermon_mcp.py")
    p = subprocess.Popen([sys.executable, mcp], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def rpc(i, method, params):
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        p.stdin.flush()
        return json.loads(p.stdout.readline())

    rpc(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t"}})
    tools = [t["name"] for t in rpc(2, "tools/list", {})["result"]["tools"]]
    assert "terminal_act" in tools and "terminal_launch" not in tools, tools
    r = rpc(3, "tools/call", {"name": "terminal_act", "arguments": {"session": "cmd1", "steps": [{"text": "echo via-mcp\r", "wait": {"regex": "(?m)^via-mcp"}}]}})
    text = r["result"]["content"][0]["text"]
    assert not r["result"].get("isError"), text
    assert "delivered 1/1" in text and "untrusted" in text, text
    p.stdin.close()
    p.wait(timeout=10)


def t_attach_console():
    """`atermon attach` inside a session: a real ConPTY console, so raw mode and VT input are exercised."""
    c = atermon.connect(name="t")
    c.create([BIN, "attach", "cmd1"], name="viewer", cols=80, rows=24, env={"ATERMON_SOCKET": EP})
    c.wait("viewer", text="via-mcp", timeout=15)  # cmd1's snapshot arrived
    c.input("viewer", text="echo through-attach\r")
    c.wait("cmd1", regex="(?m)^through-attach", timeout=10)
    c.input("viewer", data=b"\x1d")  # Ctrl-] detaches
    c.wait("viewer", exit=True, timeout=10)
    assert "detached from cmd1" in c.text("viewer"), c.text("viewer")
    assert c.info("cmd1")["controller"] is None  # control went back when the viewer left
    c.remove("viewer")


def t_kill_rm():
    assert "does not exist on Windows" in cli("kill", "cmd2", "--signal", "INT").stderr
    assert cli("kill", "cmd2").returncode == 0
    atermon.connect().wait("cmd2", exit=True, timeout=10)
    assert cli("rm", "cmd2").returncode == 0


for name, fn in list(globals().items()):
    if name.startswith("t_") and (len(sys.argv) < 2 or any(a in name for a in sys.argv[1:])):
        check(name[2:], fn)
cli("shutdown")
for name, st, why in results:
    print(f"{st:4} {name} {why}")
print(f"{sum(st == 'ok' for _, st, _ in results)}/{len(results)} passed")
sys.exit(any(st != "ok" for _, st, _ in results))
