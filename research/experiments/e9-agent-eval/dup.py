#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""How much of a rendered view is element text that the numbered rows already show. usage: dup.py e8-*.json"""
import json, re, sys
import tiktoken

enc = tiktoken.get_encoding("o200k_base")
tok = lambda s: len(enc.encode(s))  # noqa: E731
for path in sys.argv[1:]:
    d = json.load(open(path))
    print(f"## {d['engine']}\n\n| scenario | view | rows part | elements part | quoted element text |\n|---|---|---|---|---|")
    for r in d["results"]:
        v = r.get("view_sample")
        if not v:
            continue
        rows, _, els = v.partition("-- elements --\n")
        quoted = "".join(re.findall(r'"((?:[^"\\]|\\.)*)"', els))
        print(f"| {r['scenario']} | {tok(v)} | {tok(rows)} | {tok(els)} | {tok(quoted)} |")
