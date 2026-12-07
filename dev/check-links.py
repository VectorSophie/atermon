#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Every relative link in the repository's markdown points at a file that exists (anchors not checked).
usage: python3 dev/check-links.py   (exit 1 and a list on failure)"""
import os, re, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
files = subprocess.run(["git", "-C", root, "ls-files", "--cached", "--others", "--exclude-standard", "*.md"], capture_output=True, text=True).stdout.split()
bad = []
for f in files:
    if f.startswith("research/results/"):
        continue
    text = open(os.path.join(root, f), encoding="utf-8").read()
    text = re.sub(r"```.*?```", "", text, flags=re.S)  # code blocks are not links
    for m in re.finditer(r'\]\(([^)\s]+)\)|(?:src|srcset|href)="([^"]+)"', text):
        target = (m.group(1) or m.group(2)).split("#")[0]
        if not target or re.match(r"^[a-z]+:", target):
            continue
        if not os.path.exists(os.path.normpath(os.path.join(root, os.path.dirname(f), target))):
            bad.append(f"{f}: {target}")
print("\n".join(bad) or f"links ok ({len(files)} files)")
sys.exit(1 if bad else 0)
