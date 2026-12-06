#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""A tiny full-screen app with known ground truth, for observation and locator tests.

A boxed list with one inverse (selected) item, checkboxes, an F-key bar with coloured labels, a status
line, and with --tick a counter redrawn every 100 ms (continuous redraw, like htop).
Keys: j/down, k/up move; space toggles 'verbose'; enter prints 'chose <item>'; q quits.
d asks 'Delete <item>? (y/n)'; y deletes it, n or Esc cancels. --wrap: moving past an end wraps around.
Mouse (SGR): clicking an item selects it and prints 'clicked <item>'.
"""
import os, re, select, sys, termios, tty

ITEMS = sys.argv[sys.argv.index("--items") + 1].split(",") if "--items" in sys.argv else [
    "alpha", "bravo", "charlie", "delta", "echo"]
TICK = "--tick" in sys.argv
WRAP = "--wrap" in sys.argv
sel, verbose, status, tick, asking = 0, True, "ready", 0, False
out = sys.stdout


def draw():
    w = 30
    s = ["\x1b[H\x1b[2J", "\x1b[1;1H\x1b[1mMenu demo\x1b[0m"]
    s.append(f"\x1b[3;1H╭─ Items {'─' * (w - 9)}╮")
    for i, it in enumerate(ITEMS):
        body = f" {it:<{w - 2}}"
        if i == sel:
            body = f"\x1b[7m{body}\x1b[0m"
        s.append(f"\x1b[{4 + i};1H│{body}│")
    s.append(f"\x1b[{4 + len(ITEMS)};1H╰{'─' * (w - 1)}╯")
    r = 5 + len(ITEMS)
    s.append(f"\x1b[{r + 1};1H[{'x' if verbose else ' '}] verbose  [ ] dry run")
    s.append(f"\x1b[{r + 2};1Hstatus: {status}  selected={sel}")
    if TICK:
        s.append(f"\x1b[{r + 3};1Htick {tick}")
    if asking:
        s.append(f"\x1b[6;6H┌──────────────────────┐\x1b[7;6H│ Delete {ITEMS[sel]:<8}? (y/n) │\x1b[8;6H└──────────────────────┘")
    s.append(f"\x1b[{r + 5};1HF1\x1b[46;30mHelp  \x1b[0mF5\x1b[46;30mRefresh\x1b[0mF10\x1b[46;30mQuit  \x1b[0m")
    out.write("".join(s))
    out.flush()


def move(i, d):
    if WRAP:
        return (i + d) % len(ITEMS)
    return max(0, min(len(ITEMS) - 1, i + d))


def main():
    global sel, verbose, status, tick, asking
    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    tty.setraw(fd)
    out.write("\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h")
    try:
        draw()
        buf = b""
        while True:
            r, _, _ = select.select([fd], [], [], 0.1 if TICK else None)
            if not r:
                tick += 1
                draw()
                continue
            buf += os.read(fd, 1024)
            while buf:
                m = re.match(rb"\x1b\[<(\d+);(\d+);(\d+)([Mm])", buf)
                if m:
                    buf = buf[m.end():]
                    row, press = int(m[3]) - 1, m[4] == b"M"
                    if press and int(m[1]) == 0 and 3 <= row < 3 + len(ITEMS):
                        sel = row - 3
                        status = f"clicked {ITEMS[sel]}"
                    continue
                for k, act in ((b"\x1b[A", "up"), (b"\x1bOA", "up"), (b"\x1b[B", "down"), (b"\x1bOB", "down")):
                    if buf.startswith(k):
                        buf = buf[len(k):]
                        if not asking:
                            sel = move(sel, -1 if act == "up" else 1)
                        break
                else:
                    c, buf = buf[:1], buf[1:]
                    if asking:
                        if c == b"y":
                            status = f"deleted {ITEMS.pop(sel)}"
                            sel = min(sel, len(ITEMS) - 1)
                        if c in b"yn\x1b":
                            asking = False
                        continue
                    if c == b"q":
                        return
                    if c == b"d" and ITEMS:
                        asking = True
                    elif c == b"j":
                        sel = move(sel, 1)
                    elif c == b"k":
                        sel = move(sel, -1)
                    elif c == b" ":
                        verbose = not verbose
                    elif c in b"\r\n":
                        status = f"chose {ITEMS[sel]}"
                    elif c == b"\x1b":
                        pass
            draw()
    finally:
        out.write("\x1b[?1006l\x1b[?1000l\x1b[?25h\x1b[?1049l")
        out.flush()
        termios.tcsetattr(fd, termios.TCSADRAIN, old)


if __name__ == "__main__":
    main()
