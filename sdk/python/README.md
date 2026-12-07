# atermon (Python SDK)

One stdlib-only module for the `atermon/0` protocol. Apache-2.0. Alpha: the protocol and this API may still
change between releases.

It talks to the `atermon` runtime, installed separately: see https://github.com/VectorSophie/atermon#quick-start.

```sh
pip install atermon        # also installs `atermon-mcp`, the MCP server (docs/integrations.md in the repository)
```

```python
import atermon

c = atermon.connect()                       # local daemon (starts with any `atermon` command)
# c = atermon.connect(ssh="me@server")      # daemon on another machine, over ssh (`atermon bridge`)
# c = atermon.connect(url="https://host/?s=s1#token=...")   # a link from `atermon web` / `atermon share`

s = c.create(["python3", "-q"])             # or attach to an existing session id/name
c.wait(s, text=">>>")
c.input(s, text="6*7\r")
c.wait(s, regex=r"(?m)^42$")
print(c.text(s))                             # rendered screen rows
c.input(s, keys=["ctrl+d"])
```

Every call maps to one protocol method (`spec/protocol.md`); errors raise `atermon.AtermonError` with `.code`.
