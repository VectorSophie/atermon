# SPDX-License-Identifier: Apache-2.0
"""Atermon client for Python (stdlib only, Python 3.8+). Speaks protocol atermon/0.

Three ways in:

    c = atermon.connect()                                   # local daemon (Unix socket)
    c = atermon.connect(ssh="me@box")                       # remote daemon over SSH (`atermon bridge`)
    c = atermon.connect(url="http://127.0.0.1:7681/?s=s1#token=...")   # web/share link (WebSocket)

Then:

    s = c.create(["python3", "-q"])
    c.wait(s, text=">>>")
    rev = c.snapshot(s)["revision"]
    c.input(s, text="6*7\\r", expect_revision=rev)   # AtermonError("stale") if the screen changed
    c.wait(s, regex=r"(?m)^42$")
    print(c.text(s))
"""
import base64
import hashlib
import json
import os
import queue
import shlex
import socket
import struct
import subprocess
import threading
import time
from urllib.parse import parse_qs, urlsplit

PROTOCOL = "atermon/0"
CLICK_GAP = 0.2  # seconds between clicks in one act()


class AtermonError(Exception):
    """An error response from the daemon. `code` is one of the protocol error codes."""

    def __init__(self, code, message, data=None):
        super().__init__(f"{code}: {message}")
        self.code, self.message, self.data = code, message, data


def default_socket():
    if os.environ.get("ATERMON_SOCKET"):
        return os.environ["ATERMON_SOCKET"]
    if os.name == "nt" and os.environ.get("LOCALAPPDATA"):
        return os.path.join(os.environ["LOCALAPPDATA"], "atermon", "endpoint")
    if os.environ.get("XDG_RUNTIME_DIR"):
        return os.path.join(os.environ["XDG_RUNTIME_DIR"], "atermon", "atermon.sock")
    import tempfile

    return os.path.join(tempfile.gettempdir(), f"atermon-{os.getuid()}", "atermon.sock")


def ssh_command(remote):
    """`ssh://[user@]host[:port]` or `host` to the command running `atermon bridge` there."""
    r = remote.split("://", 1)[1] if "://" in remote else remote
    r = r.rstrip("/")
    argv = ["ssh", "-T", "-o", "BatchMode=yes"]
    host, _, port = r.rpartition(":")
    if host and port.isdigit():
        argv += ["-p", port]
    else:
        host = r
    remote_cmd = os.environ.get("ATERMON_REMOTE_COMMAND", "atermon bridge")
    return argv + [host] + shlex.split(remote_cmd)


# ---------- transports: each yields lines (bytes) into a queue and exposes send(bytes) ----------


class _Lines:
    def __init__(self, readline, send, close):
        self.q = queue.Queue()
        self._send, self._close = send, close

        def pump():
            try:
                while True:
                    line = readline()
                    if not line:
                        break
                    self.q.put(line)
            except Exception:
                pass
            self.q.put(None)  # EOF

        threading.Thread(target=pump, daemon=True).start()

    def send(self, data):
        self._send(data)

    def close(self):
        self._close()


def _local(path):
    """The local daemon: its Unix socket, or on Windows the loopback address and token in the endpoint file."""
    token = None
    if os.name == "nt":
        for attempt in range(20):  # a daemon starting or stopping may be replacing the file: Windows refuses it
            try:
                with open(path, encoding="utf-8") as f:
                    addr, token = f.read().split()[:2]
                break
            except PermissionError:
                if attempt == 19:
                    raise
                time.sleep(0.05)
        host, port = addr.rsplit(":", 1)
        if host != "127.0.0.1":
            raise AtermonError("bad_request", f"endpoint file {path} does not name a loopback address")
        sock = socket.create_connection((host, int(port)))
    else:
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.connect(path)
    return _sock_lines(sock), token


def _sock_lines(sock):
    f = sock.makefile("rb")

    def close():
        try:
            sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        sock.close()

    return _Lines(f.readline, sock.sendall, close)


def _command(argv):
    p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def send(data):
        p.stdin.write(data)
        p.stdin.flush()

    def close():
        try:
            p.stdin.close()
        except OSError:
            pass
        p.terminate()
        p.wait(timeout=5)

    return _Lines(p.stdout.readline, send, close)


def _websocket(url):
    """Minimal RFC 6455 client: text frames in and out, ping/pong, close. TLS for https/wss."""
    u = urlsplit(url)
    secure = u.scheme in ("https", "wss")
    port = u.port or (443 if secure else 80)
    sock = socket.create_connection((u.hostname, port))
    if secure:
        import ssl

        sock = ssl.create_default_context().wrap_socket(sock, server_hostname=u.hostname)
    key = base64.b64encode(os.urandom(16)).decode()
    host = u.netloc.rsplit("@", 1)[-1]
    origin = f"{'https' if secure else 'http'}://{host}"
    req = (
        f"GET /ws HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
        f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nOrigin: {origin}\r\n\r\n"
    )
    sock.sendall(req.encode())
    f = sock.makefile("rb")
    status = f.readline()
    if b" 101 " not in status:
        raise ConnectionError(f"websocket upgrade refused: {status.decode(errors='replace').strip()}")
    accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest())
    headers = b""
    while True:
        h = f.readline()
        if h in (b"\r\n", b""):
            break
        headers += h.lower()
    if b"sec-websocket-accept: " + accept.lower() not in headers:
        raise ConnectionError("websocket handshake failed")
    lock = threading.Lock()

    def frame(opcode, payload):
        mask = os.urandom(4)
        n = len(payload)
        head = bytes([0x80 | opcode])
        if n < 126:
            head += bytes([0x80 | n])
        elif n < 65536:
            head += bytes([0x80 | 126]) + struct.pack(">H", n)
        else:
            head += bytes([0x80 | 127]) + struct.pack(">Q", n)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        with lock:
            sock.sendall(head + mask + masked)

    def read_exact(n):
        b = f.read(n)
        if len(b) < n:
            raise EOFError
        return b

    def readline():
        message = b""
        while True:
            try:
                b0, b1 = read_exact(2)
            except EOFError:
                return b""
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack(">H", read_exact(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", read_exact(8))[0]
            payload = read_exact(n)
            op = b0 & 0x0F
            if op == 0x8:  # close
                return b""
            if op == 0x9:  # ping
                frame(0xA, payload)
                continue
            if op in (0x1, 0x0):
                message += payload
                if b0 & 0x80:  # FIN
                    return message + b"\n"

    def send(data):
        frame(0x1, data.rstrip(b"\n"))

    def close():
        try:
            frame(0x8, b"")
        except OSError:
            pass
        sock.close()

    return _Lines(readline, send, close)


class Client:
    def __init__(self, transport, name="python", token=None):
        self.t = transport
        self.next_id = 1
        self.events = []
        hello = self.call("hello", client=name, **({"token": token} if token else {}))
        self.client_id = hello["client_id"]
        self.capabilities = hello["capabilities"]
        self.scope = hello.get("scope")

    def close(self):
        self.t.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _read(self, timeout=None):
        try:
            line = self.t.q.get(timeout=timeout)
        except queue.Empty:
            return None
        if line is None:
            self.t.q.put(None)  # stay at EOF
            raise ConnectionError("the daemon closed the connection")
        return json.loads(line)

    def call(self, method, **params):
        rid = self.next_id
        self.next_id += 1
        self.t.send(json.dumps({"id": rid, "method": method, "params": params}).encode() + b"\n")
        while True:
            m = self._read()
            if "event" in m:
                self.events.append(m)
            elif m.get("id") == rid:
                if m.get("error"):
                    e = m["error"]
                    raise AtermonError(e["code"], e["message"], e.get("data"))
                return m.get("result")

    def next_event(self, timeout=None):
        """Next event from attached sessions, or None after `timeout` seconds."""
        if self.events:
            return self.events.pop(0)
        while True:
            m = self._read(timeout)
            if m is None or "event" in m:
                return m

    # sessions
    def create(self, argv, name=None, cwd=None, env=None, cols=None, rows=None):
        """Launch `argv` in a new session; returns the session id."""
        p = {"argv": list(argv)}
        for k, v in (("name", name), ("cwd", cwd), ("env", env), ("cols", cols), ("rows", rows)):
            if v is not None:
                p[k] = v
        return self.call("session.create", **p)["id"]

    def list(self):
        return self.call("session.list")["sessions"]

    def info(self, session):
        return self.call("session.get", session=session)

    def kill(self, session, signal="TERM"):
        self.call("session.kill", session=session, signal=signal)

    def remove(self, session):
        self.call("session.remove", session=session)

    def resize(self, session, cols, rows):
        self.call("session.resize", session=session, cols=cols, rows=rows)

    # observation
    def snapshot(self, session, format="text"):
        """Screen state at a revision: text rows, cursor, modes, title (and `vt` with format='vt'/'both')."""
        return self.call("screen.get", session=session, format=format)

    def text(self, session):
        """The visible screen as one string, trailing blank rows removed."""
        return "\n".join(self.snapshot(session)["text"]).rstrip("\n")

    def attach(self, session, output=True, changes=False, strip_queries=False):
        """Subscribe to events (see next_event). Returns the snapshot the stream continues from."""
        return self.call("session.attach", session=session, output=output, changes=changes, strip_queries=strip_queries)

    def wait(self, session, text=None, regex=None, gone=None, quiet_ms=None, revision_gt=None, exit=False, timeout=10.0,
             logical=False):
        """Block until any given condition holds (AtermonError 'timeout' otherwise). `timeout` is in seconds.

        regex: Rust syntax, matched against the rows joined by newlines (trailing empty rows included): use (?m)
        for per-row ^ and $, and \\z for the end. logical=True matches it against logical lines instead (rows the
        terminal soft-wrapped joined into one), as `text` and `gone` always do."""
        any_ = []
        for k, v in (("text", text), ("regex", regex), ("gone", gone), ("quiet_ms", quiet_ms), ("revision_gt", revision_gt)):
            if v is not None:
                any_.append({k: v, "logical": True} if k == "regex" and logical else {k: v})
        if exit:
            any_.append({"exit": True})
        return self.call("wait", session=session, any=any_, timeout_ms=int(timeout * 1000))

    # input
    def input(self, session, text=None, keys=None, paste=None, data=None, expect_revision=None, target=None):
        """Exactly one of text (typed as-is; use \\r for Enter), keys (names like 'ctrl+c'), paste, data (bytes).

        target: only write if it still holds: a ref ('@3') from this client's observe/find, a span
        {'row', 'col', 'text'[, 'width', 'bg']}, or a live locator {'find': text[, 'nth']}.
        """
        p = {"session": session}
        if target is not None:
            p["target"] = target
        if text is not None:
            p["text"] = text
        if keys is not None:
            p["keys"] = [keys] if isinstance(keys, str) else list(keys)
        if paste is not None:
            p["paste"] = paste
        if data is not None:
            p["bytes"] = base64.b64encode(data).decode()
        if expect_revision is not None:
            p["expect_revision"] = expect_revision
        return self.call("input", **p)

    def keys(self, session, *names):
        return self.input(session, keys=list(names))

    def mouse(self, session, row, col, action="press", button="left", mods=(), expect_revision=None):
        p = {"session": session, "row": row, "col": col, "action": action, "button": button, "mods": list(mods)}
        if expect_revision is not None:
            p["expect_revision"] = expect_revision
        return self.call("mouse", **p)

    def click(self, session, row=None, col=None, button="left", target=None):
        """Press and release at a cell (0-based), or on a target (see `input`), checked atomically."""
        if target is not None:
            return self.call("mouse", session=session, action="click", button=button, target=target)
        self.mouse(session, row, col, "press", button)
        return self.mouse(session, row, col, "release", button)

    # observation
    def observe(self, session, since_last=False, spans=False, history=None, render=False, detail=None, rows=None):
        """Screen text, elements with refs (@N), cursor and modes. since_last: only rows changed since this
        client's previous observe. render: also `view`, the compact text form for language models.
        detail: 'brief' | 'normal' | 'full' | 'outline' for the view (default: by screen; implies render);
        rows: [top, bottom] region."""
        render = render or detail is not None  # the daemon applies detail only to the rendered view
        p = {"session": session, "since_last": since_last, "spans": spans, "render": render}
        p.update({k: v for k, v in (("history", history), ("detail", detail), ("rows", rows)) if v is not None})
        return self.call("observe", **p)

    def outline(self, session):
        """The interface outline as text: panels, the focus and how it is known, key hints, and the operations
        available now (`atermon observe SESSION --detail outline`)."""
        return self.observe(session, detail="outline")["view"]

    def find(self, session, text=None, regex=None, highlighted=False):
        """Matches with refs usable as targets. `ambiguous` is true when there is more than one."""
        p = {"session": session, "highlighted": highlighted}
        p.update({k: v for k, v in (("text", text), ("regex", regex)) if v is not None})
        return self.call("find", **p)

    def act(self, session, steps, observe=True, settle_ms=150, timeout=10.0):
        """Run steps in order; stop at the first failure. Not atomic: completed steps stay done.

        Steps: {'keys': [...]} | {'text': s} | {'paste': s} (each may add 'target' and 'expect_revision'),
        {'click': '@3' | {'find': 'OK'} | {'row', 'col'} | span}, {'wait': {'text'|'gone'|'regex'|'quiet_ms': v},
        'timeout': seconds}. One step may combine click, input and wait (done in that order). If a step fails
        after part of it went out, the error's 'sent' lists what did (e.g. ['keys'] when only the wait failed).
        Then, if `observe`, waits up to 2 s for `settle_ms` of quiet output and returns
        the changes since this client's previous observe (rendered in `observation['view']`).
        """
        done, error, rev, last_click = 0, None, None, 0.0
        for st in steps:
            sent = []
            try:
                if set(st) <= {"observe"}:  # models add it; act observes at the end anyway
                    done += 1
                    continue
                extra = set(st) - {"keys", "text", "paste", "target", "expect_revision", "click", "button", "wait",
                                   "timeout"}
                if extra:  # never drop what the caller asked for (an agent's "count": 5 once sent one key)
                    raise AtermonError("bad_request", f"unknown field(s) {sorted(extra)} in step {st!r}; to repeat "
                                       "a key, list it again: {'keys': ['down', 'down', 'down']}")
                if "\n" in str(st.get("text", "")):  # an agent's "\n- item" joined nano's lines (Ctrl+J is Justify)
                    raise AtermonError("bad_request", "typed text contains a newline, which the app receives as Ctrl+J "
                                       "(in nano: Justify), not Enter: put {'keys': ['enter']} in its own step, or "
                                       "use paste")
                # one step may combine click, input and wait: done in that order, none dropped
                # (an earlier version: {"keys": [...], "wait": ...} waited, sent nothing and reported "delivered")
                kw = {k: st[k] for k in ("text", "keys", "paste", "target", "expect_revision") if k in st}
                sends = any(k in kw for k in ("text", "keys", "paste"))
                if kw and not sends:
                    raise AtermonError("bad_request", f"target and expect_revision go with keys, text or paste: {st!r}")
                if not (sends or "click" in st or "wait" in st):
                    raise AtermonError("bad_request", f"unknown step {st!r}")
                w = st.get("wait")
                if w is not None:  # checked before anything is sent; 'timeout' may sit inside the wait (models put it there)
                    allowed = {"text", "regex", "logical", "gone", "quiet_ms", "revision_gt", "exit", "timeout"}
                    if not isinstance(w, dict) or set(w) - allowed or not set(w) - {"timeout"}:
                        raise AtermonError("bad_request", f"wait takes text, regex, gone, quiet_ms or exit: {st!r}")
                    w = dict(w)
                    w.setdefault("timeout", st.get("timeout", timeout))
                if "click" in st:
                    # simplification: clicks closer than ncurses' mouseinterval (166 ms) fuse into a double click:
                    # dialog checklist: 3 clicks in one act toggled 1 item. Fixed spacing; other clients
                    # sending raw mouse input are not spaced (daemon-side spacing if that ever matters).
                    time.sleep(max(0.0, CLICK_GAP - (time.monotonic() - last_click)))
                    last_click = time.monotonic()
                    t = st["click"]
                    if isinstance(t, dict) and "row" in t and "text" not in t:
                        r = self.click(session, t["row"], t["col"], st.get("button", "left"))
                    else:
                        r = self.click(session, button=st.get("button", "left"), target=t)
                    rev = r.get("revision", rev)
                    sent.append("click")
                if sends:
                    rev = self.input(session, **kw).get("revision", rev)
                    sent += [k for k in ("keys", "text", "paste") if k in kw]
                if w is not None:
                    if "quiet_ms" in w and rev is not None:
                        # quiet must start after the app reacted: a screen already quiet before the input
                        # satisfied it at once (seen: act said "no visible change", the change came next)
                        try:
                            self.wait(session, revision_gt=rev, timeout=1.0)
                        except AtermonError:
                            pass  # no reaction in 1 s; the quiet wait below then measures from now
                    self.wait(session, **w)
                    rev = None  # the wait already saw the app react
                done += 1
            except AtermonError as e:
                error = {"code": e.code, "message": e.message, "data": e.data}
                if sent:
                    error["sent"] = sent
                break
        out = {"completed": done, "steps": len(steps), "error": error}
        if observe:
            if settle_ms:
                try:
                    # quiet alone passes before a slow app starts redrawing: first see some output (or 1 s)
                    if rev is not None:
                        try:
                            self.wait(session, revision_gt=rev, timeout=1.0)
                        except AtermonError:
                            pass  # the app ignored the input: observe anyway
                    self.wait(session, quiet_ms=settle_ms, timeout=2.0)
                except AtermonError:
                    pass  # continuous redraw (htop, clocks): observe anyway
            out["observation"] = self.observe(session, since_last=True, render=True)
        return out

    def acquire(self, session, force=False):
        return self.call("control.acquire", session=session, force=force)["controller"]

    def release(self, session):
        return self.call("control.release", session=session)["controller"]

    # sharing (local user only)
    def share(self, session, write=False, ttl_s=None):
        p = {"session": session, "write": write}
        if ttl_s is not None:
            p["ttl_s"] = ttl_s
        return self.call("share.create", **p)

    def unshare(self, id=None, session=None):
        p = {k: v for k, v in (("id", id), ("session", session)) if v is not None}
        return self.call("share.revoke", **p)["revoked"]


    # application operations
    def apps(self, session=None):
        """Installed (and, for the local user, candidate) application profiles."""
        p = {"session": session} if session else {}
        return self.call("app.list", **p)["apps"]

    def describe(self, app, session=None, candidate=False):
        """A profile's operations, with JSON Schemas and availability in the session's current state."""
        p = {"app": app, "candidate": candidate}
        if session:
            p["session"] = session
        return self.call("app.describe", **p)

    def run_op(self, session, app, op, args=None, confirm=False, candidate=False, require=None,
               assume_compatible=False):
        """Run one operation. Returns the result dict: `ok`, `verification`, `compatibility`, `steps`, `returns`,
        `error`. A failure is a result, not an exception; `error.delivered` means input already reached the app.
        require: minimum verification ("observed", "state", "external"), else the run is reported as failed.
        assume_compatible: run even if the session's program is not the one the profile describes."""
        p = {"require": require} if require else {}
        return self.call("app.run", session=session, app=app, op=op, args=args or {}, confirm=confirm,
                         candidate=candidate, assume_compatible=assume_compatible, **p)

    def app(self, name, session=None, candidate=False):
        """`claude = c.app("claude"); claude.prompt(text="...")`: operations as methods."""
        return App(self, name, session, candidate)

    def select(self, session, target, nth=None, next=None, prev=None, max_keys=40, within=None):
        """Move the app's own highlight onto visible text with its navigation keys (never presses Enter).
        within: only inside the panel (box) whose title contains this text."""
        p = {k: v for k, v in (("nth", nth), ("next", next), ("prev", prev), ("within", within)) if v is not None}
        return self.call("select", session=session, target=target, max_keys=max_keys, **p)

    def record_start(self, session):
        return self.call("record.start", session=session)

    def record_stop(self, session, app=None, op=None, params=None, description=None, effect=None):
        """Stop recording; with app and op, compile the demonstration into a candidate operation."""
        p = {k: v for k, v in (("app", app), ("op", op), ("description", description), ("effect", effect)) if v}
        return self.call("record.stop", session=session, params=params or {}, **p)

    def app_save(self, app, toml, merge=True):
        """Save an agent- or human-authored profile (TOML) as an untrusted candidate."""
        return self.call("app.save", app=app, toml=toml, merge=merge)


class OperationFailed(AtermonError):
    def __init__(self, result):
        e = result.get("error") or {}
        msg = e.get("message", "") + (f" (next: {e['hint']})" if e.get("hint") else "")
        super().__init__(e.get("code", "failed"), msg, result)
        self.result = result


class App:
    """An application's operations as methods. Each call returns the operation's `returns` (or the single
    returned value), and raises OperationFailed (with `.result`) when the operation fails."""

    def __init__(self, client, name, session=None, candidate=False):
        self.client, self.name, self.candidate = client, name, candidate
        self.session = session or self._find_session()

    def _find_session(self):
        d = self.client.describe(self.name, candidate=self.candidate)
        live = [s for s in self.client.list() if not s["exited"]]
        named = [s for s in live if s["name"] == self.name]
        progs = set(d["programs"])
        running = named or [s for s in live if s["argv"] and os.path.basename(s["argv"][0]).removesuffix(".exe") in progs]
        if len(running) != 1:
            raise AtermonError("not_found", f"{len(running)} sessions run {self.name}; pass session=")
        return running[0]["id"]

    def ops(self):
        return self.client.describe(self.name, self.session, self.candidate)["ops"]

    def state(self):
        return self.client.describe(self.name, self.session, self.candidate)["states_now"]

    def run(self, op, confirm=False, require=None, **args):
        r = self.client.run_op(self.session, self.name, op, args, confirm=confirm, candidate=self.candidate,
                               require=require)
        if not r["ok"]:
            raise OperationFailed(r)
        out = r.get("returns") or {}
        return next(iter(out.values())) if len(out) == 1 else (out or r)

    def __getattr__(self, op):
        if op.startswith("_"):
            raise AttributeError(op)
        return lambda confirm=False, require=None, **args: self.run(op, confirm=confirm, require=require, **args)


def app(name, session=None, candidate=False, **conn):
    """`claude = atermon.app("claude")`: connect (arguments as for connect()) and get the app's operations."""
    return connect(**conn).app(name, session, candidate)


def start_daemon(path=None):
    """Start the local daemon unless one is running, as every `atermon` command does (runs `atermon ls`)."""
    env = dict(os.environ, **({"ATERMON_SOCKET": path} if path else {}))
    try:
        subprocess.run(["atermon", "ls"], capture_output=True, timeout=30, env=env,
                       creationflags=0x08000000 if os.name == "nt" else 0)  # CREATE_NO_WINDOW: no console flash
    except FileNotFoundError:
        raise ConnectionError("no atermon daemon is running and `atermon` is not on PATH: install atermon, "
                              "or start it once with `atermon ls`") from None


def connect(path=None, ssh=None, url=None, command=None, name="python", autostart=True):
    """Connect to a daemon: local socket (default), `ssh` host, web/share `url`, or a raw `command`.

    A local daemon that is not running yet is started first, as the CLI does (autostart=False: raise instead).
    Remote connections never start anything."""
    if url:
        u = urlsplit(url)
        token = parse_qs(u.fragment).get("token", [None])[0]
        return Client(_websocket(url), name, token)
    if ssh:
        return Client(_command(ssh_command(ssh)), name)
    if command:
        return Client(_command(list(command)), name)
    try:
        t, token = _local(path or default_socket())
    except (FileNotFoundError, ConnectionRefusedError):  # never started, or a stale endpoint/socket
        if not autostart:
            raise
        start_daemon(path)
        t, token = _local(path or default_socket())
    return Client(t, name, token)


def session_from_url(url):
    """The session a share link points at (`?s=`), or None."""
    return parse_qs(urlsplit(url).query).get("s", [None])[0]
