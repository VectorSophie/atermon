#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""The adapter moved to sdk/python/atermon_mcp.py (installed as `atermon-mcp`). This path keeps existing MCP
client configs working."""
import os, runpy

runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python", "atermon_mcp.py"),
               run_name="__main__")
