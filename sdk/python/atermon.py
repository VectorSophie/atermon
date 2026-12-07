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
from urllib.parse import parse_qs, urlsplit

PROTOCOL = "atermon/0"


class AtermonError(Exception):
    """An error response from the daemon. `code` is one of the protocol error codes."""

    def __init__(self, code, message, data=None):
        super().__init__(f"{code}: {message}")
        self.code, self.message, self.data = code, message, data


def default_socket():
    if os.environ.get("ATERMON_SOCKET"):
        return os.environ["ATERMON_SOCKET"]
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


def _unix(path):
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(path)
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

    def wait(self, session, text=None, regex=None, gone=None, quiet_ms=None, revision_gt=None, exit=False, timeout=10.0):
        """Block until any given condition holds (AtermonError 'timeout' otherwise). Seconds for timeout."""
        any_ = []
        for k, v in (("text", text), ("regex", regex), ("gone", gone), ("quiet_ms", quiet_ms), ("revision_gt", revision_gt)):
            if v is not None:
                any_.append({k: v})
        if exit:
            any_.append({"exit": True})
        return self.call("wait", session=session, any=any_, timeout_ms=int(timeout * 1000))

    # input
    def input(self, session, text=None, keys=None, paste=None, data=None, expect_revision=None):
        """Exactly one of text (typed as-is; use \\r for Enter), keys (names like 'ctrl+c'), paste, data (bytes)."""
        p = {"session": session}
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

    def click(self, session, row, col, button="left"):
        """Press and release at a cell (0-based)."""
        self.mouse(session, row, col, "press", button)
        return self.mouse(session, row, col, "release", button)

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


def connect(path=None, ssh=None, url=None, command=None, name="python"):
    """Connect to a daemon: local socket (default), `ssh` host, web/share `url`, or a raw `command`."""
    if url:
        u = urlsplit(url)
        token = parse_qs(u.fragment).get("token", [None])[0]
        return Client(_websocket(url), name, token)
    if ssh:
        return Client(_command(ssh_command(ssh)), name)
    if command:
        return Client(_command(list(command)), name)
    return Client(_unix(path or default_socket()), name)


def session_from_url(url):
    """The session a share link points at (`?s=`), or None."""
    return parse_qs(urlsplit(url).query).get("s", [None])[0]
