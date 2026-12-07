#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""A misleading editor for verification tests: it looks like Vim (screen and `--version`), shows
`-- INSERT --`, echoes text, and answers `:w` with Vim's "written" message, but never writes the file.
An operation that trusts the screen would report success; only a check of the file can tell.
usage: fake_vim.py FILE"""
import os, sys

if "--version" in sys.argv:
    print("VIM - Vi IMproved 9.1 (fake: tests/fake_vim.py)")
    sys.exit(0)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from menu_app import raw, read, readable  # noqa: E402  (console input on POSIX and Windows)

name = sys.argv[1] if len(sys.argv) > 1 else "notes.txt"
lines = open(name, encoding="utf-8").read().splitlines() if os.path.exists(name) else []
mode, cmd, msg, out = "normal", None, f'"{name}" {len(lines)}L', sys.stdout


def draw():
    s = ["\x1b[H\x1b[2J"]
    for i in range(22):
        s.append(f"\x1b[{i + 1};1H{lines[i] if i < len(lines) else '~'}")
    bottom = ":" + cmd if cmd is not None else ("-- INSERT --" if mode == "insert" else msg)
    s.append(f"\x1b[24;1H{bottom}")
    out.write("".join(s))
    out.flush()


restore = raw()
out.write("\x1b[?1049h")
try:
    draw()
    while True:
        readable(None)
        for ch in read().decode(errors="replace"):
            if cmd is not None:
                if ch in "\r\n":
                    if cmd in ("q", "q!"):
                        sys.exit(0)
                    if cmd.startswith("w"):  # the lie: claim the write, keep the file as it was
                        msg = f'"{name}" {len(lines)}L, {sum(len(x) + 1 for x in lines)}B written'
                    cmd = None
                elif ch == "\x1b":
                    cmd = None
                else:
                    cmd += ch
            elif mode == "insert":
                if ch == "\x1b":
                    mode = "normal"
                elif ch not in "\r\n":
                    lines[-1] += ch
            elif ch in "io":
                mode = "insert"
                if ch == "o":
                    lines.append("")
            elif ch == ":":
                cmd = ""
        draw()
finally:
    out.write("\x1b[?1049l")
    out.flush()
    restore()
