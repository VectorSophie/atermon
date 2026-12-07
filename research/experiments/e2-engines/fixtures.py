#!/usr/bin/env python3
"""E2b: synthetic fixtures with known expected screens (where the spec/xterm behaviour is unambiguous),
plus Unicode cases where engines legitimately differ (expected=None: we only record behaviour).
Usage: fixtures.py OUT_BIN_DIR  -> writes fx-*.bin, index.json entries, expected.json"""
import json, os, struct, sys

C, R = 10, 4  # small screen keeps expectations readable
FX = {
    # name: (bytes, expected rows (right-trimmed) or None, expected cursor (row, col) or None, expected alt or None)
    "dec-graphics": (b"\x1b(0lqqk\x1b(B", ["┌──┐"], (0, 4), False),
    "wide-at-last-col-wraps": ("123456789한".encode(), ["123456789", "한"], (1, 2), False),
    "combining-acute": ("éx".encode(), ["éx"], (0, 2), False),
    "pending-wrap-then-cr": (b"0123456789\rX", ["X123456789"], (0, 1), False),
    "autowrap": (b"0123456789AB", ["0123456789", "AB"], (1, 2), False),
    "rep": (b"a\x1b[3b", ["aaaa"], (0, 4), False),
    "tab": (b"a\tb", ["a       b"], (0, 9), False),
    "decsc-decrc": (b"ab\x1b7cd\x1b8X", ["abXd"], (0, 3), False),
    "ich": (b"abc\r\x1b[2@", ["  abc"], (0, 0), False),
    "il": (b"1\r\n2\r\n3\x1b[2;1H\x1b[L", ["1", "", "2", "3"], (1, 0), False),
    "dl": (b"1\r\n2\r\n3\x1b[1;1H\x1b[M", ["2", "3"], (0, 0), False),
    "decstbm-scroll": (b"A\r\nB\r\nC\r\nD\x1b[2;3r\x1b[3;1H\nX", ["A", "C", "X", "D"], (2, 1), False),
    "alt-1049-restore": (b"main\x1b[?1049hALT\x1b[?1049l", ["main"], (0, 4), False),
    "alt-1049-active": (b"main\x1b[?1049hALT", ["    ALT"], (0, 7), True),  # 1049 saves, does not move, the cursor
    "alt-47-legacy": (b"main\x1b[?47hALT", ["    ALT"], (0, 7), True),
    "ris": (b"text\x1b[?1049h\x1bc", [], (0, 0), False),
    "erase-line-right": (b"abcdef\x1b[1;3H\x1b[K", ["ab"], (0, 2), False),
    "cup-clamp": (b"\x1b[99;99HZ", ["", "", "", "         Z"], None, False),  # col after last-column write: 9 + pending-wrap flag vs 10
    # Unicode clusters: no single correct answer across terminals; record what each engine does.
    "emoji-skin-tone": ("👍🏽X".encode(), None, None, None),
    "emoji-zwj-family": ("👨‍👩‍👧X".encode(), None, None, None),
    "emoji-vs16": ("❤️X".encode(), None, None, None),
    "keycap": ("1️⃣X".encode(), None, None, None),
    "flag": ("🇰🇷X".encode(), None, None, None),
}

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
idx_path = os.path.join(out, "index.json")
idx = json.load(open(idx_path)) if os.path.exists(idx_path) else {}
exp = {}
for name, (b, rows, cur, alt) in FX.items():
    with open(os.path.join(out, f"fx-{name}.bin"), "wb") as f:
        f.write(b"o" + struct.pack("<I", len(b)) + b + b"m" + struct.pack("<I", 5) + b"final")
    idx[f"fx-{name}"] = {"cols": C, "rows": R, "output_bytes": len(b)}
    exp[f"fx-{name}"] = {"rows": None if rows is None else rows + [""] * (R - len(rows)), "cursor": cur, "alt": alt}
json.dump(idx, open(idx_path, "w"), indent=1)
json.dump(exp, open(os.path.join(out, "expected.json"), "w"), indent=1, ensure_ascii=False)
print(len(FX), "fixtures")
