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
    o = c.outline(s)  # detail="outline" alone used to return rows only, with no view
    assert o.startswith("session ") and "one-two" in o and "operations:" in o, o
    assert c.observe(s, detail="outline")["view"] == o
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


PY = [sys.executable, "-u", "-c"]
PS_ARGV = ["powershell.exe", "-NoLogo", "-NoProfile", "-NoExit", "-Command", "function prompt { 'PS> ' }"]


def _interrupt(c, s, ready, then, timeout=5):
    c.wait(s, regex=ready, timeout=10)
    time.sleep(0.5)  # the command is running, not just echoed
    c.input(s, keys=["ctrl+c"])
    c.wait(s, regex=then, timeout=timeout)


def t_ctrl_c_interrupts():
    """Ctrl+C reaches console apps. The daemon starts in a new process group, which ignores Ctrl+C; its
    sessions inherited that until 0.1.1, so nothing could be interrupted."""
    c = atermon.connect(name="t")
    daemon_before = c.list()
    endpoint_before = open(EP, encoding="utf-8").read()  # a restarted daemon writes a new token
    other =c.create(PY + ["import time\nprint('OTHER-UP')\ntime.sleep(120)"], name="bystander")
    c.wait(other, text="OTHER-UP", timeout=10)
    s = c.create(PY + ["import time\nprint('UP')\ntry:\n time.sleep(60)\nexcept KeyboardInterrupt:\n print('KBI')"])
    _interrupt(c, s, "UP", "KBI")
    c.wait(s, exit=True, timeout=5)
    s = c.create(CMD)
    c.wait(s, text=">", timeout=10)
    c.input(s, text="ping -n 60 127.0.0.1\r")
    _interrupt(c, s, r"127\.0\.0\.1", r"(?m)^>\s*\z")  # ping stopped, cmd itself survived
    s = c.create(PS_ARGV)
    c.wait(s, regex=r"(?m)^PS>", timeout=15)
    c.input(s, text="Start-Sleep 60\r")
    _interrupt(c, s, r"Start-Sleep 60", r"(?m)^PS>\s*\z")
    c.input(s, text="'still-' + 'alive'\r")
    c.wait(s, regex=r"(?m)^still-alive", timeout=5)
    # the bystander and the daemon are untouched
    assert not c.info(other)["exited"], c.info(other)
    assert "OTHER-UP" in c.text(other)
    assert {x["id"] for x in daemon_before} <= {x["id"] for x in atermon.connect(name="t2").list()}
    assert open(EP, encoding="utf-8").read() == endpoint_before, "same daemon"
    c.remove(other)


def t_ctrl_c_app_behaviour():
    """Apps keep their own Ctrl+C behaviour: handled, ignored on purpose, or read as a key in raw mode."""
    c = atermon.connect(name="t")
    # the REPL: Ctrl+C stops the running statement, the REPL stays. (Not a half-typed line: Python 3.13's
    # new REPL on Windows keeps the typed text after Ctrl+C, the basic REPL clears it; app behaviour either way.)
    s = c.create([sys.executable, "-q", "-i"])
    c.wait(s, text=">>>", timeout=10)
    c.input(s, text="import time; time.sleep(60)\r")
    _interrupt(c, s, "sleep", "KeyboardInterrupt")
    c.input(s, text="6*7\r")
    c.wait(s, regex=r"(?m)^42$", timeout=5)
    c.remove(s)
    s = c.create(PY + ["import signal, time\nsignal.signal(signal.SIGINT, lambda *a: print('HANDLED'))\n"
                       "print('UP')\nfor _ in range(100): time.sleep(0.1)\nprint('FINISHED')"])
    _interrupt(c, s, "UP", "HANDLED")
    assert not c.info(s)["exited"], "a handler keeps the program running"
    c.remove(s)
    s = c.create(PY + ["import ctypes, time\nctypes.windll.kernel32.SetConsoleCtrlHandler(None, True)\n"
                       "print('UP')\ntime.sleep(2)\nprint('IGNORED-ON-PURPOSE')"])
    c.wait(s, text="UP", timeout=10)
    c.input(s, keys=["ctrl+c"])
    c.wait(s, text="IGNORED-ON-PURPOSE", timeout=10)  # an app that opts out still does
    c.remove(s)
    # raw mode (editors, TUIs): Ctrl+C is a key, 0x03, not a signal
    raw = ("import ctypes, msvcrt\nk = ctypes.windll.kernel32\nh = k.GetStdHandle(-10)\nm = ctypes.c_uint()\n"
           "k.GetConsoleMode(h, ctypes.byref(m))\nk.SetConsoleMode(h, m.value & ~0x1 & ~0x2 & ~0x4)\n"
           "print('RAW')\nch = msvcrt.getwch()\nprint('KEY', ord(ch))")
    s = c.create(PY + [raw])
    c.wait(s, text="RAW", timeout=10)
    c.input(s, keys=["ctrl+c"])
    c.wait(s, text="KEY 3", timeout=5)
    c.remove(s)


def t_ctrl_c_through_attach():
    """A human pressing Ctrl+C in `atermon attach` (a real console, raw mode) interrupts the app, not the
    attach client."""
    c = atermon.connect(name="t")
    c.create(PY + ["import time\nprint('TARGET-UP')\ntry:\n time.sleep(60)\nexcept KeyboardInterrupt:\n"
                   " print('TARGET-KBI')\n time.sleep(30)"], name="target")
    c.wait("target", text="TARGET-UP", timeout=10)
    c.create([BIN, "attach", "target"], name="viewer2", cols=80, rows=24, env={"ATERMON_SOCKET": EP})
    c.wait("viewer2", text="TARGET-UP", timeout=15)
    c.input("viewer2", keys=["ctrl+c"])
    c.wait("target", text="TARGET-KBI", timeout=5)
    time.sleep(0.5)
    assert not c.info("viewer2")["exited"], "the attach client survives Ctrl+C"
    c.input("viewer2", data=b"\x1d")
    c.wait("viewer2", exit=True, timeout=10)
    c.remove("viewer2")
    c.remove("target")


def _count(image, like):
    """Processes named `image` whose command line is `-like` the pattern."""
    ps = (f"@(Get-CimInstance Win32_Process -Filter \"Name='{image}'\" | "
          f"Where-Object {{ $_.CommandLine -like '{like}' }}).Count")
    return int(subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True,
                              text=True).stdout.strip() or 0)


def _daemon_load():
    """The daemon's thread count and child processes (apps and their console hosts)."""
    port = open(EP).readline().strip().rsplit(":", 1)[1]
    ps = (f"$d = (Get-NetTCPConnection -LocalPort {port} -State Listen).OwningProcess; (Get-Process -Id $d).Threads.Count; "
          "@(Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $d }).Count")
    out = subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True, text=True).stdout
    return tuple(int(x) for x in out.split())


def t_rm_releases_the_session_while_clients_stay_connected():
    """`rm` ends the session's console, the processes in it (ping under PowerShell under cmd) and its threads,
    while connections that used it stay open: an SDK connection, the MCP adapter, and one blocked in a wait on it.
    Until 0.1.1 each connection kept every session it had touched alive until it closed, and a removed session
    whose app had gone quiet kept its console host and two threads for good (the idle cmd sessions here)."""
    import threading
    cli("ls")  # the daemon, when run alone
    c, idle, waiter = atermon.connect(name="t"), atermon.connect(name="idle-agent"), atermon.connect(name="waiter")
    before = _daemon_load()
    s = c.create(["cmd.exe", "/c", "powershell.exe -NoProfile -Command ping -n 300 127.0.0.77"])
    quiet = [c.create(["cmd.exe"]) for _ in range(3)]
    c.wait(s, text="127.0.0.77", timeout=20)
    for q in [s] + quiet:
        idle.observe(q)
    mcp = subprocess.Popen([sys.executable, os.path.join(ROOT, "sdk", "python", "atermon_mcp.py")],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def rpc(i, method, params):
        mcp.stdin.write(json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}) + "\n")
        mcp.stdin.flush()
        return json.loads(mcp.stdout.readline())["result"]

    rpc(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t"}})
    assert "127.0.0.77" in rpc(2, "tools/call", {"name": "terminal_observe", "arguments": {"session": s}})["content"][0]["text"]
    ended = []

    def wait_forever():
        try:
            waiter.wait(s, text="never", timeout=60)
        except atermon.AtermonError as e:
            ended.append(e.code)

    t = threading.Thread(target=wait_forever)
    t.start()
    time.sleep(0.5)
    assert _count("PING.EXE", "*127.0.0.77*") == 1
    during = _daemon_load()
    for q in [s] + quiet:
        c.remove(q)
    try:
        for _ in range(10):
            time.sleep(1)
            if _count("PING.EXE", "*127.0.0.77*") == 0:
                break
        else:
            raise AssertionError("ping outlived rm")
        t.join(10)
        assert ended and not t.is_alive(), "a wait on the removed session did not end"
        for _ in range(10):
            after = _daemon_load()
            if after[0] <= before[0] + 1 and after[1] <= before[1]:  # earlier tests' apps may exit meanwhile
                break
            time.sleep(1)
        else:
            raise AssertionError(f"(threads, child processes) before {before}, during {during}, after {after}")
        listed = rpc(3, "tools/call", {"name": "terminal_sessions", "arguments": {}})["content"][0]["text"]
        assert s not in listed, listed
    finally:
        subprocess.run(["taskkill", "/F", "/IM", "PING.EXE"], capture_output=True)
        mcp.stdin.close()
        mcp.wait(10)
        for x in (c, idle, waiter):
            x.close()


def t_regex_logical_lines():
    """A regex matches rows (unchanged); `logical` matches a line the terminal soft-wrapped."""
    c = atermon.connect(name="t")
    s = c.create(PY + ["print('Q' * 15 + 'Z' * 15); import time; time.sleep(30)"], cols=20, rows=6)
    c.wait(s, text="Q" * 15 + "Z" * 15, timeout=10)  # text always joined soft-wrapped rows
    expect_error("timeout", lambda: c.wait(s, regex=r"Q{15}Z{15}", timeout=0.5))
    c.wait(s, regex=r"(?m)^Q{15}Z{15}$", logical=True, timeout=2)
    expect_error("bad_request", lambda: c.call("wait", session=s, any=[{"text": "Q", "logical": True}], timeout_ms=500))
    r = cli("wait", s, "--regex", "(?m)^Q{15}Z{15}$", "--logical", "--timeout", "2000")
    assert r.returncode == 0, r.stderr
    c.remove(s)


def t_sdk_first_use():
    """`atermon.connect()` with no daemon running starts one, as the CLI and atermon-mcp do."""
    import shutil
    d = tempfile.mkdtemp(prefix="atermon-sdk-")
    shutil.copy(BIN, os.path.join(d, "atermon.exe"))
    ep = os.path.join(d, "run", "endpoint")
    env = dict(os.environ, PATH=d + os.pathsep + os.environ["PATH"], PYTHONPATH=os.path.join(ROOT, "sdk", "python"))
    code = ("import atermon, sys\n"
            "try:\n    atermon.connect(path=sys.argv[1], autostart=False)\nexcept FileNotFoundError:\n"
            "    print('NO-DAEMON')\n"
            "c = atermon.connect(path=sys.argv[1])\nprint('SESSIONS', len(c.list()))\n")
    try:
        r = subprocess.run([sys.executable, "-c", code, ep], env=env, capture_output=True, text=True, timeout=60)
        assert "NO-DAEMON" in r.stdout and "SESSIONS 0" in r.stdout, (r.stdout, r.stderr)
    finally:
        subprocess.run([BIN, "--socket", ep, "shutdown"], capture_output=True, timeout=30)


def t_concurrent_first_use_one_daemon():
    """Several SDK scripts and CLI calls start at once with no daemon running: they must all reach one daemon, or
    sessions end up on a second one that nobody can find."""
    d = tempfile.mkdtemp(prefix="atermon-race-")
    ep = os.path.join(d, "run", "endpoint")
    env = dict(os.environ, ATERMON_SOCKET=ep, PYTHONPATH=os.path.join(ROOT, "sdk", "python"),
               PATH=os.path.dirname(BIN) + os.pathsep + os.environ["PATH"])
    code = ("import atermon, sys\nc = atermon.connect(path=sys.argv[1])\n"
            "c.create([sys.executable, '-c', 'import time; time.sleep(120)'], name=sys.argv[2])\n")
    try:
        for trial in range(5):
            ps = [subprocess.Popen([BIN, "ls"], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
                  for _ in range(8)]
            ps += [subprocess.Popen([sys.executable, "-c", code, ep, f"t{trial}p{i}"], env=env,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) for i in range(6)]
            outs = [p.communicate(timeout=60)[0] for p in ps]
            assert all(p.returncode == 0 for p in ps), outs
            names = {s["name"] for s in atermon.connect(path=ep).list()}
            assert {f"t{trial}p{i}" for i in range(6)} <= names, (trial, sorted(names))
            n = _count("atermon.exe", f"*{os.path.basename(d)}*daemon*")
            assert n == 1, f"trial {trial}: {n} daemons"
            subprocess.run([BIN, "--socket", ep, "shutdown"], capture_output=True, timeout=30)
            time.sleep(0.5)
    finally:  # shutdown reaches only the daemon named in the endpoint; end any other
        ps = (f"Get-CimInstance Win32_Process -Filter \"Name='atermon.exe'\" | Where-Object {{ $_.CommandLine -like "
              f"'*{os.path.basename(d)}*' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}")
        subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True)


def t_installer_leaves_caller_scope_alone():
    """install.ps1 as documented (`irm URL | iex`) runs in the caller's session: it must install, refuse a bad
    checksum, and leave neither $ErrorActionPreference = 'Stop' nor its variables behind. Loopback mirror."""
    import functools, hashlib, http.server, shutil, threading, zipfile
    mirror = tempfile.mkdtemp(prefix="atermon-mirror-")
    zp = os.path.join(mirror, "atermon-x86_64-pc-windows-msvc.zip")
    with zipfile.ZipFile(zp, "w") as f:
        f.write(BIN, "atermon.exe")
    good = hashlib.sha256(open(zp, "rb").read()).hexdigest()
    shutil.copy(os.path.join(ROOT, "install.ps1"), mirror)
    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *_):
            pass
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=mirror))
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{srv.server_address[1]}"
    try:
        for digest, installs in ((good, True), ("0" * 64, False)):
            open(os.path.join(mirror, "SHA256SUMS"), "w").write(f"{digest}  atermon-x86_64-pc-windows-msvc.zip\n")
            bindir = os.path.join(mirror, f"bin-{installs}")
            ps = (f"$env:ATERMON_BASE_URL = '{base}'; $env:ATERMON_BIN_DIR = '{bindir}'\n"
                  "$before = @(Get-Variable | ForEach-Object Name)\n"
                  f"try {{ irm '{base}/install.ps1' | iex }} catch {{ \"ERROR=$_\" }}\n"
                  "$new = @(Get-Variable | ForEach-Object Name | Where-Object { $before -notcontains $_ })\n"
                  "\"EAP=$ErrorActionPreference\"\n"
                  "\"LEAKED=$(($new | Where-Object { $_ -notin 'before', 'LASTEXITCODE', '_', 'PSItem' }) -join ',')\"\n")
            out = subprocess.run(["powershell.exe", "-NoLogo", "-NoProfile", "-Command", ps],
                                 capture_output=True, text=True, timeout=120).stdout
            assert "EAP=Continue" in out and "LEAKED=\n" in out + "\n", out
            assert os.path.exists(os.path.join(bindir, "atermon.exe")) == installs, out
            assert ("checksum mismatch" in out) == (not installs), out
    finally:
        srv.shutdown()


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
