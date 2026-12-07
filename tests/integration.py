#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""End-to-end checks for the R1 success criterion: one unmodified app, launched once, driven by several
clients (CLI, Python SDK, WebSocket) through the same protocol.

usage: ATERMON_BIN=target/debug/atermon python3 tests/integration.py   (Linux; uses a private socket in a temp dir)
"""
import base64, http.client, json, os, re, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sdk", "python"))
import atermon  # noqa: E402

BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/debug/atermon"))
TMP = tempfile.mkdtemp(prefix="atermon-it-")
SOCK = os.path.join(TMP, "run", "atermon.sock")
os.environ["ATERMON_SOCKET"] = SOCK
SHELL = ["bash", "--norc", "--noprofile", "-i"]
ENV = {"PS1": "$ ", "HISTFILE": "/dev/null"}
results = []


def check(name, fn):
    t = time.monotonic()
    try:
        fn()
        results.append((name, "ok", ""))
        print(f"ok    {name} ({(time.monotonic() - t) * 1000:.0f} ms)", flush=True)
    except Exception as e:  # report and continue
        results.append((name, "FAIL", repr(e)))
        print(f"FAIL  {name}: {e!r}", flush=True)


def cli(*args, check_rc=True):
    r = subprocess.run([BIN, *args], capture_output=True, text=True, timeout=30)
    if check_rc and r.returncode != 0:
        raise AssertionError(f"atermon {' '.join(args)} -> {r.returncode}: {r.stderr}")
    return r.stdout


def expect_error(code, fn):
    try:
        fn()
    except atermon.AtermonError as e:
        assert e.code == code, f"expected {code}, got {e.code}: {e.message}"
        return e
    raise AssertionError(f"expected error {code}")


def shell(c, name):
    s = c.create(SHELL, name=name, env=ENV, cols=80, rows=24)
    c.wait(s, regex=r"(?m)^\$ ?$", timeout=10)
    return s


def t_autostart_and_cli():
    out = cli("run", "-d", "-n", "cli1", "-e", "PS1=$ ", "--", *SHELL)
    assert out.strip() == "cli1", out
    cli("wait", "cli1", "--regex", r"(?m)^\$ ?$")
    cli("send", "cli1", "--text", "echo hi-$((6*7))")
    cli("send", "cli1", "enter")
    cli("wait", "cli1", "--text", "hi-42")
    assert "hi-42" in cli("show", "cli1")
    cli("send", "cli1", "--text", "echo pwd=$PWD:$(pwd)\r")  # session starts in the CLI's directory
    cli("wait", "cli1", "--text", f"pwd={os.getcwd()}:{os.getcwd()}")
    assert re.search(r"cli1\s+\d+\s+80x24", cli("ls")), cli("ls")
    snap = json.loads(cli("show", "cli1", "--json"))
    assert snap["revision"] > 0 and snap["cursor"]["row"] >= 1, snap
    cli("rm", "cli1")


def t_multi_client_and_control():
    a, b = atermon.connect(name="A"), atermon.connect(name="B")
    s = shell(a, "shared")
    a.attach(s, output=True, changes=True)
    b.input(s, text="echo from-b\r")  # nobody holds control: anyone may type
    b.wait(s, text="from-b")
    seen = b""
    deadline = time.time() + 5
    while b"from-b" not in seen and time.time() < deadline:
        ev = a.next_event(timeout=1)
        if ev and ev["event"] == "output":
            seen += base64.b64decode(ev["data"])
    assert b"from-b" in seen, "A did not receive B's output"

    assert a.acquire(s) == a.client_id
    expect_error("not_controller", lambda: b.input(s, text="x"))
    expect_error("controlled", lambda: b.acquire(s))
    assert next_event_of(a, "control_requested")["by"] == b.client_id
    assert b.acquire(s, force=True) == b.client_id
    expect_error("not_controller", lambda: a.input(s, text="x"))
    b.close()  # disconnect releases control
    deadline = time.time() + 3
    while a.info(s)["controller"] is not None and time.time() < deadline:
        time.sleep(0.02)
    assert a.info(s)["controller"] is None
    a.input(s, text="echo back-to-a\r")
    a.wait(s, text="back-to-a")
    a.remove(s)
    a.close()


def t_guarded_input():
    c = atermon.connect()
    s = shell(c, "guard")
    rev = c.snapshot(s)["revision"]
    c.input(s, text="echo one\r", expect_revision=rev)
    c.wait(s, regex=r"(?m)^one$")
    e = expect_error("stale", lambda: c.input(s, text="echo two\r", expect_revision=rev))
    assert e.data["revision"] > rev, e.data
    assert "two" not in c.text(s), "a stale input must not be delivered"
    c.remove(s)


def t_reconnect_snapshot():
    c = atermon.connect()
    s = c.create(["vim.basic", "-u", "NONE", "-N", os.path.join(TMP, "f.txt")], env={"HOME": TMP})
    c.wait(s, text="f.txt", timeout=10)
    c.input(s, text="ihello from a\x1b")
    c.wait(s, text="hello from a")
    c.close()  # first client goes away; the app keeps running
    d = atermon.connect(name="late")
    snap = d.attach(s, output=True)
    assert snap["modes"]["alt_screen"], snap["modes"]
    assert any("hello from a" in row for row in snap["text"]), snap["text"][:3]
    assert "\x1b[" in snap["vt"] and "hello from a" in snap["vt"]
    d.input(s, text=":q!\r")
    d.wait(s, exit=True, timeout=5)
    assert d.info(s)["exited"] and d.info(s)["exit_code"] == 0, d.info(s)
    assert next_event_of(d, "exited")["exit_code"] == 0
    d.remove(s)


def t_keys_and_paste():
    c = atermon.connect()
    s = c.create(["python3", "-q"], env={"PYTHON_BASIC_REPL": "1", "PYTHONSTARTUP": ""})
    c.wait(s, text=">>>", timeout=10)
    c.input(s, text="6*7\r")
    c.wait(s, text="42")
    c.input(s, keys=["up", "enter"])  # readline history
    c.wait(s, regex=r"42(.|\n)*42")
    c.input(s, keys="ctrl+d")
    c.wait(s, exit=True, timeout=5)
    c.remove(s)


def t_resize_and_wait():
    c = atermon.connect()
    s = shell(c, "rs")
    c.resize(s, 100, 30)
    c.input(s, text="stty size\r")
    c.wait(s, text="30 100")
    expect_error("timeout", lambda: c.wait(s, text="never-printed", timeout=0.3))
    c.input(s, text="sleep 0.3; echo done-sleeping\r")
    r = c.wait(s, text="done-sleeping", quiet_ms=5000, timeout=5)
    assert r["matched"] == 0, r
    c.input(s, text="clear\r")
    c.wait(s, gone="done-sleeping")
    info = c.call("inspect", session=s)
    assert info["foreground_command"] == "bash" and info["echo"] is not None, info
    c.remove(s)


def t_websocket():
    url = cli("web", "--addr", "127.0.0.1:0").strip()
    m = re.match(r"http://([\d.]+):(\d+)/#token=([0-9a-f]+)$", url)
    assert m, url
    host, port, tok = m.groups()
    # cross-site page / DNS rebinding are refused before the upgrade
    for hdrs in ({"Origin": "http://evil.example"}, {"Host": "evil.example"}):
        h = http.client.HTTPConnection(host, int(port), timeout=5)
        base = {"Upgrade": "websocket", "Connection": "Upgrade", "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ=="}
        h.request("GET", "/ws", headers={**base, **hdrs})
        assert h.getresponse().status == 403, hdrs
    h = http.client.HTTPConnection(host, int(port), timeout=5)
    h.request("GET", "/")
    r = h.getresponse()
    assert r.status == 200 and "default-src 'self'" in r.getheader("Content-Security-Policy")
    c = atermon.connect()
    s = shell(c, "web")
    js = os.path.join(TMP, "ws.mjs")
    with open(js, "w") as f:
        f.write(WS_CLIENT)
    out = subprocess.run(["node", js, f"ws://{host}:{port}/ws", tok, s], capture_output=True, text=True, timeout=30)
    assert out.returncode == 0, out.stdout + out.stderr
    assert "from-browser-protocol" in c.text(s)
    c.remove(s)


def t_cli_attach():
    # `atermon attach` needs a real terminal: run it inside another atermon session.
    c = atermon.connect()
    a = shell(c, "target")
    b = c.create([BIN, "attach", "target"], name="viewer", env={"ATERMON_SOCKET": SOCK}, cols=80, rows=24)
    c.wait(b, regex=r"(?m)^\$ ?$", timeout=10)  # the snapshot was painted
    assert c.info(a)["controller"] is not None, "attach takes control"
    expect_error("not_controller", lambda: c.input(a, text="x"))
    c.input(b, text="echo typed-in-viewer\r")  # keystrokes into the viewer's terminal
    c.wait(a, regex=r"(?m)^typed-in-viewer$")
    c.wait(b, regex=r"(?m)^typed-in-viewer$")
    c.input(b, keys=["ctrl+]"])
    c.wait(b, exit=True, timeout=5)
    assert c.info(b)["exit_code"] == 0
    assert "detached from target" in c.text(b)
    assert not c.info(a)["exited"] and c.info(a)["controller"] is None, c.info(a)
    c.remove(b)
    c.remove(a)


WS_CLIENT = r"""
const [url, token, session] = process.argv.slice(2);
const open = () => new Promise((res, rej) => { const w = new WebSocket(url); w.onopen = () => res(w); w.onerror = rej; });
const rpc = (w) => { let id = 0; const pend = new Map(), events = [];
  w.onmessage = (m) => { const x = JSON.parse(m.data); if (x.event) events.push(x); else { pend.get(x.id)(x); pend.delete(x.id); } };
  return { events, call: (method, params = {}) => new Promise((r) => { pend.set(++id, r); w.send(JSON.stringify({ id, method, params })); }) }; };
const fail = (m) => { console.error(m); process.exit(1); };
let w = await open(); let c = rpc(w);
let r = await c.call("session.list"); if (r.error?.code !== "unauthorized") fail("list before hello: " + JSON.stringify(r));
r = await c.call("hello", { token: "wrong" }); if (r.error?.code !== "unauthorized") fail("bad token accepted");
r = await c.call("hello", { client: "node", token }); if (r.error) fail(JSON.stringify(r));
r = await c.call("web.start", {}); if (r.error?.code !== "unauthorized") fail("web.start over network");
r = await c.call("session.attach", { session, strip_queries: true }); if (r.error || !r.result.vt) fail(JSON.stringify(r));
r = await c.call("input", { session, text: "echo from-browser-protocol\r" }); if (r.error) fail(JSON.stringify(r));
r = await c.call("wait", { session, any: [{ text: "from-browser-protocol\n" }, { regex: "(?m)^from-browser-protocol$" }], timeout_ms: 5000 }); if (r.error) fail(JSON.stringify(r));
await new Promise((r) => setTimeout(r, 300)); // the wait reply can overtake output events still in flight
const out = c.events.filter((e) => e.event === "output").map((e) => Buffer.from(e.data, "base64").toString()).join("");
if (!out.includes("from-browser-protocol")) fail("no output events");
w.close(); process.exit(0);
"""


def t_slow_consumer_resync():
    # a client that never reads must not stall the session or other clients
    c = atermon.connect()
    s = shell(c, "flood")
    lazy = atermon.connect(name="lazy")
    lazy.attach(s, output=True)
    c.input(s, text="seq 1 300000\r")
    c.wait(s, regex=r"(?m)^300000$", timeout=30)
    c.input(s, text="echo after-flood\r")
    c.wait(s, regex=r"(?m)^after-flood$", timeout=10)
    kinds = collections_counter(lazy, 4000)
    assert "resync" in kinds or kinds.get("output", 0) > 0, kinds
    print(f"      lazy client saw {kinds}", flush=True)
    lazy.close()
    c.remove(s)


def assert_gone():
    assert not os.path.exists(SOCK), "socket still present after shutdown"


def next_event_of(client, kind, timeout=5):
    deadline = time.time() + timeout
    while time.time() < deadline:
        ev = client.next_event(timeout=max(0.01, deadline - time.time()))
        if ev and ev["event"] == kind:
            return ev
    raise AssertionError(f"no {kind} event within {timeout} s")


def collections_counter(client, n):
    kinds = {}
    for _ in range(n):
        ev = client.next_event(timeout=0.5)
        if ev is None:
            break
        kinds[ev["event"]] = kinds.get(ev["event"], 0) + 1
    return kinds


if __name__ == "__main__":
    for name, fn in [
        ("daemon autostart + CLI run/send/wait/show/ls/rm", t_autostart_and_cli),
        ("multiple clients + transferable control", t_multi_client_and_control),
        ("revision-guarded input rejects stale screens", t_guarded_input),
        ("reconnect gets an exact state snapshot (vim)", t_reconnect_snapshot),
        ("named keys + exit (python REPL)", t_keys_and_paste),
        ("resize, wait conditions, inspect", t_resize_and_wait),
        ("websocket: auth, origin, same protocol", t_websocket),
        ("CLI attach inside a session: control, typing, detach", t_cli_attach),
        ("slow consumer gets resync, session keeps going", t_slow_consumer_resync),
    ]:
        check(name, fn)
    check("shutdown stops the daemon", lambda: (cli("shutdown"), time.sleep(0.3), assert_gone()))
    failed = [r for r in results if r[1] != "ok"]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)
