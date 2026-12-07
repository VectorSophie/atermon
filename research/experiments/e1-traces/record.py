#!/usr/bin/env python3
"""Record a real application's PTY output as a replayable trace.

Usage: record.py SCENARIO.json OUTDIR

Scenario: {"name", "cmd": [...], "cols", "rows", "env": {...}, "cwd", "setup": "sh",
           "steps": [{"send": "..."} | {"sleep": s} | {"wait": "regex", "timeout": s} | {"mark": "label"}]}

Writes OUTDIR/NAME.trace.jsonl: {"t": sec, "o": b64} output chunks, {"t", "i": b64} input,
{"t", "m": label} checkpoints, {"t", "r": b64} replies we sent to terminal queries.
Writes OUTDIR/NAME.census.json: terminal queries and feature sequences the app emitted.

A live pyte screen is kept only to (a) answer CPR with a real cursor position and
(b) evaluate "wait" regexes. pyte is NOT the ground truth for anything.
"""
import base64, codecs, json, os, pty, re, select, signal, struct, subprocess, sys, termios, time, fcntl
import pyte

# Queries a terminal is expected to answer. Values: reply (str) or callable(screen, match) -> str.
REPLIES = [
    ("DA1", rb"\x1b\[0?c", "\x1b[?62;22c"),
    ("DA2", rb"\x1b\[>0?c", "\x1b[>1;10;0c"),
    ("DA3", rb"\x1b\[=0?c", None),
    ("DSR", rb"\x1b\[5n", "\x1b[0n"),
    ("CPR", rb"\x1b\[\??6n", lambda s, m: f"\x1b[{s.cursor.y + 1};{s.cursor.x + 1}R"),
    ("XTVERSION", rb"\x1b\[>0?q", "\x1bP>|atermon-lab(0)\x1b\\"),
    ("OSC10?", rb"\x1b\]10;\?(?:\x07|\x1b\\)", "\x1b]10;rgb:cccc/cccc/cccc\x1b\\"),
    ("OSC11?", rb"\x1b\]11;\?(?:\x07|\x1b\\)", "\x1b]11;rgb:0000/0000/0000\x1b\\"),
    ("OSC4?", rb"\x1b\]4;\d+;\?(?:\x07|\x1b\\)", None),
    ("OSC52?", rb"\x1b\]52;[a-z]*;\?(?:\x07|\x1b\\)", None),
    ("DECRQM", rb"\x1b\[\??\d+\$p", None),
    ("KITTY_KBD?", rb"\x1b\[\?u", None),
    ("XTGETTCAP", rb"\x1bP\+q[0-9A-Fa-f;]*\x1b\\", None),
    ("DECRQSS", rb"\x1bP\$q[^\x1b]*\x1b\\", None),
    ("XTWINOPS_REPORT", rb"\x1b\[1[4689]t", None),
    ("KITTY_GFX?", rb"\x1b_G[^\x1b]*a=q[^\x1b]*\x1b\\", None),
]
# Feature sequences worth counting (not answered).
FEATURES = [
    ("DECSET", rb"\x1b\[\?([\d;]+)h"), ("DECRST", rb"\x1b\[\?([\d;]+)l"),
    ("KITTY_KBD_PUSH", rb"\x1b\[>\d*u"), ("KITTY_KBD_SET", rb"\x1b\[=\d+;?\d*u"),
    ("OSC", rb"\x1b\](\d+);"), ("SIXEL", rb"\x1bP[\d;]*q"), ("KITTY_GFX", rb"\x1b_G"),
    ("DECSTBM", rb"\x1b\[\d*;\d*r"), ("DECSCUSR", rb"\x1b\[\d? q"), ("SGR_TRUECOLOR", rb"\x1b\[[\d;]*[34]8;2;"),
    ("SGR_UNDERLINE_STYLE", rb"\x1b\[4:\d"), ("REP", rb"\x1b\[\d*b"), ("SYNC_BSU", rb"\x1b\[\?2026h"),
]


def unescape(s):
    return codecs.decode(s, "unicode_escape").encode("latin-1") if "\\" in s else s.encode()


def main(scen_path, outdir):
    sc = json.load(open(scen_path))
    name, cols, rows = sc["name"], sc.get("cols", 80), sc.get("rows", 24)
    os.makedirs(outdir, exist_ok=True)
    if sc.get("setup"):
        subprocess.run(["bash", "-c", sc["setup"]], check=True, cwd="/tmp")
    env = {"PATH": os.environ["PATH"], "HOME": os.environ.get("HOME", "/tmp"), "LANG": "C.UTF-8",
           "TERM": "xterm-256color", "COLORTERM": "truecolor", **sc.get("env", {})}
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(sc.get("cwd", "/tmp"))
        os.execvpe(sc["cmd"][0], sc["cmd"], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
    screen = pyte.Screen(cols, rows)
    stream = pyte.ByteStream(screen)
    screen.write_process_input = lambda data: None  # we answer queries ourselves
    t0 = time.monotonic()
    out = open(os.path.join(outdir, name + ".trace.jsonl"), "w")
    census = {"queries": {}, "features": {}, "decset": {}, "osc": {}}
    tail = b""
    alive = True

    def log(kind, data):
        out.write(json.dumps({"t": round(time.monotonic() - t0, 4), kind: base64.b64encode(data).decode() if isinstance(data, bytes) else data}) + "\n")

    def pump(timeout):
        nonlocal tail, alive
        end = time.monotonic() + timeout
        while alive:
            r, _, _ = select.select([fd], [], [], max(0, end - time.monotonic()))
            if not r:
                return
            try:
                data = os.read(fd, 65536)
            except OSError:
                alive = False
                return
            if not data:
                alive = False
                return
            log("o", data)
            try:
                stream.feed(data)
            except Exception as e:  # pyte is a helper here, not the subject; record its crashes
                census.setdefault("pyte_errors", []).append(repr(e)[:160])
            buf = tail + data
            for label, rx, reply in REPLIES:
                for m in re.finditer(rx, buf):
                    if m.end() <= len(tail):
                        continue  # already handled in previous chunk
                    census["queries"][label] = census["queries"].get(label, 0) + 1
                    if reply is not None:
                        rep = (reply(screen, m) if callable(reply) else reply).encode()
                        os.write(fd, rep)
                        log("r", rep)
            for label, rx in FEATURES:
                for m in re.finditer(rx, buf):
                    if m.end() <= len(tail):
                        continue
                    census["features"][label] = census["features"].get(label, 0) + 1
                    if label in ("DECSET", "DECRST"):
                        for n in m.group(1).split(b";"):
                            k = f"{label[3:]}:{n.decode()}"
                            census["decset"][k] = census["decset"].get(k, 0) + 1
                    if label == "OSC":
                        k = m.group(1).decode()
                        census["osc"][k] = census["osc"].get(k, 0) + 1
            tail = buf[-64:]
            if time.monotonic() >= end:
                return

    def screen_text():
        return "\n".join(screen.display)

    pump(sc.get("startup", 1.5))
    failures = []
    for i, st in enumerate(sc["steps"]):
        if "send" in st:
            data = unescape(st["send"])
            log("i", data)
            try:
                os.write(fd, data)
            except OSError:
                failures.append(f"step {i}: write failed (process gone)")
            pump(st.get("settle", 0.3))
        elif "sleep" in st:
            pump(st["sleep"])
        elif "wait" in st:
            end = time.monotonic() + st.get("timeout", 5)
            while alive and not re.search(st["wait"], screen_text()) and time.monotonic() < end:
                pump(0.05)
            if not re.search(st["wait"], screen_text()):
                failures.append(f"step {i}: wait {st['wait']!r} timed out")
        elif "mark" in st:
            pump(st.get("settle", 0.3))
            log("m", st["mark"])
    pump(0.5)
    if alive:
        os.kill(pid, signal.SIGHUP)
        pump(0.5)
    try:
        _, status = os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        status = None
    out.close()
    census.update(name=name, failures=failures, exit_status=status, cols=cols, rows=rows, final_screen_pyte=screen.display)
    json.dump(census, open(os.path.join(outdir, name + ".census.json"), "w"), indent=1)
    print(name, "failures:", failures or "none", "queries:", census["queries"])


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
