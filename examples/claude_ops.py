#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A plain program (no LLM) using Claude Code through operations someone else taught Atermon.

    atermon run -d -n claude -- claude        # an unmodified Claude Code, in a session
    python3 examples/claude_ops.py "What does app.py do, in one sentence?"

Needs the `claude` profile installed (profiles/claude.toml: `atermon profile install` then `trust`).
"""
import sys

import atermon

question = sys.argv[1] if len(sys.argv) > 1 else "In one sentence, what does this project do?"
claude = atermon.app("claude")  # finds the session running claude
print("available now:", ", ".join(o["name"] for o in claude.ops() if o["available"]))
claude.prompt(text=question)  # waits for the answer; raises OperationFailed (whose result says if input went out)
print(claude.read())
print("status:", claude.status())
