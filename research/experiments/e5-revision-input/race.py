#!/usr/bin/env python3
"""E5: revision-aware input and observable delivery states. Linux, lab container.

Part A (race): an agent observes the racy menu, "thinks" for T ms, then sends keys to select a target.
  naive   : send regardless of what changed meanwhile.
  guarded : the host rejects the send if the screen revision moved since the agent's observation;
            the agent re-observes and retries (bounded).
  Residual risk measured: the host accepted (revision matched) but the app still changed before reading.
Part B (delivery states): with the PTY slave fd kept open, ioctl(TIOCINQ) on the slave shows bytes written by
  the host but not yet read by the application. We measure write->consumed latency for an app that is
  reading vs. one that is busy, and canonical-mode behaviour.
Usage: race.py OUT.json
"""
import fcntl, json, os, random, re, select, struct, subprocess, sys, termios, threading, time
import pyte

HERE = os.path.dirname(os.path.abspath(__file__))


class Host:
    """Minimal authoritative session: PTY + emulator + revision counter + guarded input."""

    def __init__(self, argv, cols=40, rows=10):
        self.m, self.s = os.openpty()
        fcntl.ioctl(self.m, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.p = subprocess.Popen(argv, stdin=self.s, stdout=self.s, stderr=self.s, start_new_session=True,
                                  preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0), env={**os.environ, "TERM": "xterm-256color"})
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.ByteStream(self.screen)
        self.lock = threading.Lock()
        self.rev = 0
        self.text = ""
        self.alive = True
        threading.Thread(target=self._pump, daemon=True).start()

    def _pump(self):
        while self.alive:
            r, _, _ = select.select([self.m], [], [], 0.05)
            if not r:
                continue
            try:
                d = os.read(self.m, 65536)
            except OSError:
                self.alive = False
                return
            with self.lock:
                self.stream.feed(d)
                t = "\n".join(self.screen.display)
                if t != self.text:
                    self.text, self.rev = t, self.rev + 1

    def observe(self):
        with self.lock:
            return self.rev, self.text

    def send(self, data, expect_rev=None):
        """Returns 'rejected' or 'accepted'. Check + write happen under the same lock as screen updates,
        so no *observed* change can slip between them. Output the app has produced but we have not yet
        read from the master is invisible here -- that is the residual window."""
        with self.lock:
            if expect_rev is not None and expect_rev != self.rev:
                return "rejected"
            os.write(self.m, data)
            return "accepted"

    def inq(self):
        return struct.unpack("i", fcntl.ioctl(self.s, termios.TIOCINQ, b"\0\0\0\0"))[0]

    def close(self):
        self.alive = False
        try:
            self.p.kill()
        except Exception:
            pass
        os.close(self.m)
        os.close(self.s)


def trial(mode, think_ms, interval_ms, target):
    h = Host([sys.executable, os.path.join(HERE, "racy_menu.py"), str(interval_ms)])
    # random phase: without it every trial observes right after start, before the first reorder,
    # and no reorder can ever fall inside the think window (first run's flaw)
    time.sleep(0.3 + random.uniform(0, 1.0))
    retries = 0
    t0 = time.monotonic()
    accepted_rev = None
    while True:
        rev, text = h.observe()
        rows = text.split("\n")
        items = [r[2:].strip() for r in rows[:6]]
        cur = next((i for i, r in enumerate(rows[:6]) if r.startswith(">")), 0)
        if target not in items:
            time.sleep(0.01)
            continue
        delta = items.index(target) - cur
        keys = (b"j" * delta if delta > 0 else b"k" * -delta) + b"\r"
        time.sleep(think_ms / 1000)
        r = h.send(keys, rev if mode == "guarded" else None)
        if r == "accepted":
            accepted_rev = rev
            break
        retries += 1
        if retries >= 10:  # ponytail: bounded retry; think time > change interval starves the guarded agent
            break
    deadline = time.monotonic() + 2
    got = None
    while time.monotonic() < deadline and got is None:
        m = re.search(r"SELECTED (\w+)", h.observe()[1])
        got = m.group(1) if m else None
        time.sleep(0.01)
    lat = time.monotonic() - t0
    h.close()
    return {"accepted": accepted_rev is not None, "mode": mode, "think_ms": think_ms, "ok": got == target, "got": got, "retries": retries, "latency_s": round(lat, 3)}


def part_a():
    res = []
    for think in (0, 20, 100, 250, 500):
        for mode in ("naive", "guarded"):
            for _ in range(20):
                res.append(trial(mode, think, 300, random.choice(["apple", "banana", "cherry", "damson", "elder", "fig"])))
    summary = {}
    for r in res:
        k = f"{r['mode']}@{r['think_ms']}ms"
        s = summary.setdefault(k, {"n": 0, "ok": 0, "accepted": 0, "accepted_but_wrong": 0, "retries": 0, "lat": []})
        s["n"] += 1
        s["accepted"] += r["accepted"]
        s["accepted_but_wrong"] += r["accepted"] and not r["ok"]
        s["ok"] += r["ok"]
        s["retries"] += r["retries"]
        s["lat"].append(r["latency_s"])
    for s in summary.values():
        s["lat"].sort()
        s["median_latency_s"] = s["lat"][len(s["lat"]) // 2]
        del s["lat"]
    return res, summary


def part_b():
    out = {}
    # 1) app actively reading (cat in raw-ish canonical mode): bytes leave the queue quickly
    for name, argv, payload in [
        ("raw-reader(racy_menu)", [sys.executable, os.path.join(HERE, "racy_menu.py"), "100000"], b"j"),
        ("canonical-cat-no-newline", ["cat"], b"partial"),
        ("canonical-cat-newline", ["cat"], b"line\n"),
        ("busy-not-reading(sleep 2)", ["sleep", "2"], b"x\n"),
    ]:
        h = Host(argv)
        time.sleep(0.3)
        t0 = time.monotonic()
        h.send(payload)
        # PTY writes reach the slave's line discipline asynchronously (flip buffer work), so wait for the
        # bytes to show up before treating 0 as "consumed". Canonical mode counts only completed lines.
        seen = drained = None
        peak = 0
        while time.monotonic() - t0 < 2.5:
            q, t = h.inq(), round(time.monotonic() - t0, 4)
            peak = max(peak, q)
            if q and seen is None:
                seen = t
            if seen is not None and q == 0:
                drained = t
                break
            if seen is None and t > 0.2:
                break  # never became visible (e.g. partial canonical line)
            time.sleep(0.0005)
        out[name] = {"written": len(payload), "visible_after_s": seen, "peak_inq": peak, "consumed_after_s": drained}
        h.close()
    return out


if __name__ == "__main__":
    b = part_b()
    print("Part B (TIOCINQ):", json.dumps(b, indent=1), flush=True)
    if len(sys.argv) > 2 and sys.argv[2] == "b-only":
        sys.exit(0)
    res, summary = part_a()
    print("Part A:")
    for k, s in summary.items():
        print(f"  {k:18} ok {s['ok']}/{s['n']}  accepted {s['accepted']}  accepted-but-wrong {s['accepted_but_wrong']}  retries {s['retries']}  median latency {s['median_latency_s']}s")
    json.dump({"part_a": res, "summary": summary, "part_b": b}, open(sys.argv[1], "w"), indent=1)
