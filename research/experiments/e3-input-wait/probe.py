#!/usr/bin/env python3
"""E3: can a PTY host tell, without application cooperation, that an app is waiting for input?

For each scenario we drive a real program into a state whose ground truth we know
("awaiting" = it will act on the next keystroke; "busy" = it will not), then sample
what a host can observe from outside, and score several detection heuristics.

Usage: probe.py OUT.json   (Linux only; run inside the lab container)
"""
import json, os, pty, re, select, struct, sys, termios, time, fcntl

READ_NR, POLL_NRS = {0: "read", 17: "pread64", 19: "readv"}, {7: "poll", 23: "select", 232: "epoll_wait", 270: "pselect6", 271: "ppoll", 281: "epoll_pwait", 441: "epoll_pwait2"}

# (name, argv, [(send-bytes, settle-seconds)], expected label, note)
SCEN = [
    ("bash-prompt", ["bash", "--norc", "-i"], [], "awaiting", "shell at prompt"),
    ("bash-sleep", ["bash", "--norc", "-i"], [(b"sleep 30\r", 0.5)], "busy", "fg child sleeping, no output"),
    ("bash-cpu-silent", ["bash", "--norc", "-i"], [(b"python3 -c 'while 1: pass'\r", 0.8)], "busy", "fg child burning CPU, no output"),
    ("bash-bg-job-prompt", ["bash", "--norc", "-i"], [(b"sleep 30 &\r", 0.5)], "awaiting", "background job, shell at prompt"),
    ("password-read-s", ["bash", "--norc", "-i"], [(b"read -s -p 'Password: ' pw\r", 0.5)], "awaiting", "secret prompt, echo off"),
    ("cat-stdin", ["bash", "--norc", "-i"], [(b"cat\r", 0.5)], "awaiting", "canonical-mode line reader"),
    ("net-accept", ["bash", "--norc", "-i"], [(b"python3 -c \"import socket;s=socket.socket();s.bind(('127.0.0.1',0));s.listen();s.accept()\"\r", 0.8)], "busy", "blocked on socket, not tty"),
    ("python-repl-idle", ["python3", "-q"], [], "awaiting", "REPL prompt"),
    ("python-repl-compute", ["python3", "-q"], [(b"sum(range(10**10))\r", 0.5)], "busy", "REPL evaluating"),
    ("python-input-after-work", ["python3", "-q", "-c", "import time; time.sleep(1.2); input('name? ')"], [(b"", 2.0)], "awaiting", "script prompts after work"),
    ("python-sleep-then-input", ["python3", "-q", "-c", "import time; time.sleep(30)"], [], "busy", "script sleeping, will never read"),
    ("node-repl-idle", ["node"], [(b"", 1.5)], "awaiting", "libuv epoll on stdin"),
    ("node-repl-timer", ["node"], [(b"setTimeout(()=>{}, 30000)\r", 0.5)], "awaiting", "idle REPL with pending timer"),
    ("vim-idle", ["vim.basic", "--clean"], [(b"", 1.5)], "awaiting", "modal editor"),
    ("htop-idle", ["htop", "-d", "5"], [(b"", 1.5)], "awaiting", "periodic redraw every 0.5s"),
    ("less-idle", ["less", "/etc/services"], [], "awaiting", "pager"),
    ("gum-input", ["gum", "input"], [(b"", 1.0)], "awaiting", "Go/bubbletea prompt"),
    ("tmux-nested-busy", ["tmux", "-L", "e3", "-f", "/dev/null", "new-session", "sleep 30"], [(b"", 1.0)], "busy", "inner pane busy, outer sees tmux client"),
    ("tmux-nested-prompt", ["tmux", "-L", "e3b", "-f", "/dev/null", "new-session", "bash --norc"], [(b"", 1.0)], "awaiting", "inner shell at prompt"),
    ("worker-busy-polling-tty", ["python3", "-q", "-c", "import threading,time\ndef w():\n  while 1: sum(range(10**6))\nthreading.Thread(target=w,daemon=True).start()\ninput('working... ')"], [(b"", 1.0)], "busy", "SEMANTIC LIMIT: computing in a worker thread while main thread reads tty"),
    ("fzf-idle", ["bash", "-c", "seq 1 100 | fzf"], [(b"", 1.0)], "awaiting", "fuzzy finder reading /dev/tty"),
]


def rd(p):
    try:
        return open(p).read().strip()
    except OSError:
        return None


def proc_info(pid, tid):
    base = f"/proc/{pid}/task/{tid}"
    st = rd(f"{base}/stat")
    if not st:
        return None
    rest = st[st.rfind(")") + 2:].split()
    sysc = (rd(f"{base}/syscall") or "").split()
    return {"pid": pid, "tid": tid, "comm": st[st.find("(") + 1:st.rfind(")")], "state": rest[0], "pgrp": int(rest[2]),
            "cpu": int(rest[11]) + int(rest[12]), "wchan": rd(f"{base}/wchan"),
            "sys": None if not sysc or sysc[0] == "running" else int(sysc[0]), "arg0": int(sysc[1], 16) if len(sysc) > 1 else None}


def fd_is(pid, fd, target):
    try:
        return os.readlink(f"/proc/{pid}/fd/{fd}") == target
    except OSError:
        return False


def epoll_watches(pid, epfd, tty):
    """True if the epoll instance at epfd has the tty among its targets (fdinfo lists tfd numbers)."""
    info = rd(f"/proc/{pid}/fdinfo/{epfd}") or ""
    return any(fd_is(pid, int(m), tty) for m in re.findall(r"tfd:\s+(\d+)", info))


def sample(master, tty, last_out, cpu_prev):
    fg = os.tcgetpgrp(master)
    attrs = termios.tcgetattr(master)
    procs = []  # one entry per THREAD of every process in the foreground process group
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                tids = os.listdir(f"/proc/{d}/task")
            except OSError:
                continue
            procs += [p for p in (proc_info(int(d), int(t)) for t in tids) if p and p["pgrp"] == fg]
    for p in procs:
        p["cpu_delta"] = p["cpu"] - cpu_prev.get(p["tid"], p["cpu"])
        cpu_prev[p["tid"]] = p["cpu"]
        s = p["sys"]
        p["tty_read"] = s in READ_NR and fd_is(p["pid"], p["arg0"], tty)
        p["tty_epoll"] = s in (232, 281, 441) and epoll_watches(p["pid"], p["arg0"], tty)
        p["poll_any"] = s in POLL_NRS
        p["has_tty0"] = fd_is(p["pid"], 0, tty)
    return {"quiet_ms": int((time.monotonic() - last_out) * 1000), "icanon": bool(attrs[3] & termios.ICANON), "echo": bool(attrs[3] & termios.ECHO),
            "fg_comms": [p["comm"] for p in procs], "procs": procs}


SHELLS = {"bash", "zsh", "fish", "sh", "dash"}


def heuristics(s):
    ps = s["procs"]
    idle_cpu = all(p["cpu_delta"] == 0 for p in ps)  # across all threads of the fg group
    return {
        "H1_quiet500": s["quiet_ms"] >= 500,
        "H2_fg_is_shell": bool(ps) and all(p["comm"] in SHELLS for p in ps),
        "H3_blocked_in_io_wait": idle_cpu and any(p["state"] == "S" and (p["sys"] in READ_NR or p["sys"] in POLL_NRS) for p in ps),
        "H4_waits_on_tty": idle_cpu and any(p["state"] == "S" and (p["tty_read"] or p["tty_epoll"] or (p["poll_any"] and p["sys"] not in (232, 281, 441) and p["has_tty0"])) for p in ps),
    }


def run(name, argv, steps, expect, note):
    env = {"PATH": os.environ["PATH"], "HOME": os.environ.get("HOME", "/tmp"), "TERM": "xterm-256color", "LANG": "C.UTF-8", "PS1": "$ "}
    pid, fd = pty.fork()
    if pid == 0:
        os.execvpe(argv[0], argv, env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    time.sleep(0.2)
    tty = os.readlink(f"/proc/{pid}/fd/0")
    last = [time.monotonic()]

    def pump(t):
        end = time.monotonic() + t
        while time.monotonic() < end:
            r, _, _ = select.select([fd], [], [], max(0, end - time.monotonic()))
            if r:
                try:
                    if os.read(fd, 65536):
                        last[0] = time.monotonic()
                except OSError:
                    return
    pump(1.5)
    for data, settle in steps:
        if data:
            os.write(fd, data)
        pump(settle)
    cpu_prev, samples = {}, []
    sample(fd, tty, last[0], cpu_prev)  # prime CPU baseline
    for _ in range(4):
        pump(0.3)
        s = sample(fd, tty, last[0], cpu_prev)
        s["h"] = heuristics(s)
        samples.append(s)
    os.kill(pid, 9)
    os.system("tmux -L e3 kill-server 2>/dev/null; tmux -L e3b kill-server 2>/dev/null; pkill -9 -f 'sleep 30' 2>/dev/null; pkill -9 -f 'while 1: pass' 2>/dev/null; pkill -9 -f s.accept 2>/dev/null")
    return {"name": name, "expect": expect, "note": note, "samples": samples}


if __name__ == "__main__":
    res = [run(*s) for s in SCEN]
    json.dump(res, open(sys.argv[1], "w"), indent=1)
    hs = ["H1_quiet500", "H2_fg_is_shell", "H3_blocked_in_io_wait", "H4_waits_on_tty"]
    print(f"{'scenario':26} {'truth':9} " + " ".join(h[:14].ljust(14) for h in hs) + "  fg / syscalls")
    score = {h: 0 for h in hs}
    for r in res:
        row = []
        for h in hs:
            votes = [s["h"][h] for s in r["samples"]]
            said = "awaiting" if sum(votes) > len(votes) / 2 else "busy"
            ok = said == r["expect"]
            score[h] += ok
            row.append(f"{said[:5]}{'' if ok else ' ✗'}".ljust(14))
        last = r["samples"][-1]
        print(f"{r['name']:26} {r['expect']:9} " + " ".join(row) + "  " + ",".join(f"{p['comm']}:{p['state']}:{p['sys']}:{p['wchan']}" for p in last["procs"])[:70])
    print("correct:", {h: f"{v}/{len(res)}" for h, v in score.items()})
