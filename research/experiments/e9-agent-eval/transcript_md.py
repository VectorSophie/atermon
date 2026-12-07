#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Adapter transcript (--transcript JSONL) -> markdown: every tool call and exactly what the agent received.
usage: transcript_md.py TRANSCRIPT.jsonl > demo.md"""
import json, sys, time

rows = [json.loads(x) for x in open(sys.argv[1]) if x.strip()]
t0 = rows[0]["t"] if rows else 0
for i, r in enumerate(rows, 1):
    args = json.dumps(r["arguments"], ensure_ascii=False)
    print(f"### {i}. +{r['t'] - t0:.1f}s `{r['tool']}` {args}" + (" — **error**" if r["isError"] else ""))
    print("\n```text\n" + r["result"].rstrip() + "\n```\n")
print(f"{len(rows)} tool calls, {time.strftime('%H:%M:%S', time.gmtime(rows[-1]['t'] - t0)) if rows else 0} elapsed")
