#!/usr/bin/env python3
"""Synthetic TUI whose list reorders on a timer (like a live process list or a streaming picker).
Keys: j/k move, Enter selects -> prints 'SELECTED <item>' and exits. argv[1] = reorder interval ms."""
import os, random, select, sys, termios, time, tty

ITEMS = ["apple", "banana", "cherry", "damson", "elder", "fig"]
interval = int(sys.argv[1]) / 1000
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd)
cur, order, nxt = 0, ITEMS[:], time.monotonic() + interval


def draw():
    out = "\x1b[H\x1b[2J" + "".join(f"{'>' if i == cur else ' '} {it}\r\n" for i, it in enumerate(order))
    os.write(1, out.encode())


draw()
try:
    while True:
        r, _, _ = select.select([fd], [], [], max(0, nxt - time.monotonic()))
        if not r:
            random.shuffle(order)
            nxt = time.monotonic() + interval
            draw()
            continue
        for ch in os.read(fd, 64):
            if ch == ord("j"):
                cur = min(cur + 1, len(order) - 1)
            elif ch == ord("k"):
                cur = max(cur - 1, 0)
            elif ch in (13, 10):
                os.write(1, f"\r\nSELECTED {order[cur]}\r\n".encode())
                sys.exit(0)
        draw()
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
