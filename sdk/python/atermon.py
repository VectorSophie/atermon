# SPDX-License-Identifier: Apache-2.0
"""Atermon client for Python (stdlib only). Speaks protocol atermon/0 over the local Unix socket.

    import atermon
    c = atermon.connect()
    s = c.create(["python3", "-q"])
    c.wait(s, text=">>>")
    snap = c.snapshot(s)
    c.input(s, text="6*7\\n", expect_revision=snap["revision"])
    c.wait(s, text="42")
"""
import base64
import collections
import json
import os
import socket

PROTOCOL = "atermon/0"


class AtermonError(Exception):
    def __init__(self, code, message, data=None):
        super().__init__(f"{code}: {message}")
        self.code, self.message, self.data = code, message, data


def default_socket():
    if os.environ.get("ATERMON_SOCKET"):
        return os.environ["ATERMON_SOCKET"]
    if os.environ.get("XDG_RUNTIME_DIR"):
        return os.path.join(os.environ["XDG_RUNTIME_DIR"], "atermon", "atermon.sock")
    return f"/tmp/atermon-{os.getuid()}/atermon.sock"


class Client:
    def __init__(self, path=None, name="python"):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(path or default_socket())
        self.buf = b""
        self.next_id = 1
        self.events = collections.deque()
        hello = self.call("hello", client=name)
        self.client_id = hello["client_id"]
        self.capabilities = hello["capabilities"]

    def close(self):
        self.sock.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _read(self, timeout=None):
        """One message, or None if nothing complete arrived within `timeout` seconds."""
        while b"\n" not in self.buf:
            self.sock.settimeout(timeout)
            try:
                chunk = self.sock.recv(1 << 16)
            except (socket.timeout, TimeoutError):
                return None
            finally:
                self.sock.settimeout(None)
            if not chunk:
                raise ConnectionError("daemon closed the connection")
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def call(self, method, **params):
        rid = self.next_id
        self.next_id += 1
        self.sock.sendall(json.dumps({"id": rid, "method": method, "params": params}).encode() + b"\n")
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
            return self.events.popleft()
        while True:
            m = self._read(timeout)
            if m is None or "event" in m:
                return m

    # sessions
    def create(self, argv, name=None, cwd=None, env=None, cols=None, rows=None):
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
        return self.call("screen.get", session=session, format=format)

    def text(self, session):
        return "\n".join(self.snapshot(session)["text"]).rstrip("\n")

    def attach(self, session, output=True, changes=False, strip_queries=False):
        return self.call("session.attach", session=session, output=output, changes=changes, strip_queries=strip_queries)

    def wait(self, session, text=None, regex=None, gone=None, quiet_ms=None, revision_gt=None, exit=False, timeout=10.0):
        any_ = []
        for k, v in (("text", text), ("regex", regex), ("gone", gone), ("quiet_ms", quiet_ms), ("revision_gt", revision_gt)):
            if v is not None:
                any_.append({k: v})
        if exit:
            any_.append({"exit": True})
        return self.call("wait", session=session, any=any_, timeout_ms=int(timeout * 1000))

    # input
    def input(self, session, text=None, keys=None, paste=None, data=None, expect_revision=None):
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

    def mouse(self, session, row, col, action="press", button="left", mods=(), expect_revision=None):
        p = {"session": session, "row": row, "col": col, "action": action, "button": button, "mods": list(mods)}
        if expect_revision is not None:
            p["expect_revision"] = expect_revision
        return self.call("mouse", **p)

    def acquire(self, session, force=False):
        return self.call("control.acquire", session=session, force=force)["controller"]

    def release(self, session):
        return self.call("control.release", session=session)["controller"]


def connect(path=None, name="python"):
    return Client(path, name)
