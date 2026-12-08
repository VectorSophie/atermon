# atermon (Python SDK)

One stdlib-only module for the `atermon/0` protocol. Apache-2.0. Alpha: the protocol and this API may still
change between releases.

It talks to the `atermon` runtime, installed separately: see https://github.com/VectorSophie/atermon#quick-start.

```sh
# the wheel attached to each GitHub release (not on PyPI yet); also installs `atermon-mcp`, the MCP server
pip install https://github.com/VectorSophie/atermon/releases/download/v0.1.1/atermon-0.1.1-py3-none-any.whl
```

```python
import atermon

c = atermon.connect()                       # local daemon, started if not running yet (needs `atermon` on PATH)
# c = atermon.connect(ssh="me@server")      # daemon on another machine, over ssh (`atermon bridge`)
# c = atermon.connect(url="https://host/?s=s1#token=...")   # a link from `atermon web` / `atermon share`

s = c.create(["python3", "-q"])             # or attach to an existing session id/name
c.wait(s, text=">>>")
c.input(s, text="6*7\r")
c.wait(s, regex=r"(?m)^42$")               # timeouts are in seconds here (the CLI takes milliseconds)
print(c.text(s))                             # rendered screen rows
print(c.outline(s))                          # panels, focus, key hints, available operations
c.input(s, keys=["ctrl+d"])
```

Regexes use Rust syntax and see the visible rows joined by newlines, trailing empty rows included: `(?m)` makes
`^` and `$` work per row, and `\z` is the end of the screen. A line the terminal soft-wrapped spans two rows;
`wait(s, regex=..., logical=True)` matches logical lines instead (`text=` always does).

Every call maps to one protocol method (`spec/protocol.md`); errors raise `atermon.AtermonError` with `.code`.
