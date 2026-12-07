# Demonstrations

`demo.py` runs four short demonstrations against an unmodified `vim`. It needs `atermon` (or `ATERMON_BIN`),
`vim` and Python 3.8+, and works on Linux, macOS and Windows:

```sh
python3 examples/demo.py            # all four; or: devices | together | agent | takeover
```

Recorded runs: [`demo-output-linux.txt`](demo-output-linux.txt) and
[`demo-output-windows.txt`](demo-output-windows.txt). Links are shortened in the output; `--show-links` prints them
in full (they contain access tokens).

The "agent" in these demos is a **scripted client** that makes the same calls an MCP agent makes (`observe`,
`find`, `act`, control), so every run gives the same result without a model. A real model doing this through the
MCP adapter, including its mistakes, is recorded in
[`research/results/r4/demo/`](../research/results/r4/demo/README.md).

| demo | shows |
|---|---|
| `devices` | one vim session, open at once in a terminal, a browser (full link) and a phone (view-only share link): same revision, same text. The share link cannot type and cannot see other sessions. |
| `together` | a person types in vim; the agent's `observe since_last` returns only the rows that changed; the agent appends a line with one `act` call; the person sees it on screen and in the saved file. |
| `agent` | view sizes for brief, normal and full detail, and full detail for a 2-row region; `find` locates `timeout = 30` and returns a ref; an edit guarded by "only if `timeout = 30` is still on screen" goes through; the same guard is refused with nothing sent once the text has changed. |
| `takeover` | the agent writes steps; the person takes control; the agent's next step is refused (`not_controller`, nothing sent) and it does not force; the person edits, then releases; the agent resumes. Same process ID throughout: nothing restarted. |

## With a real agent

```sh
pipx install ./sdk/python         # from a checkout, or the .whl from a release: gives `atermon-mcp`
claude mcp add atermon -- atermon-mcp
atermon run -n notes -- vim notes.txt     # then ask the agent to work in session "notes"
atermon web notes                          # and watch, or take over, in the browser
```

## Browser screenshots

`screenshots.mjs` opens one Midnight Commander session in desktop Chromium through the full link and in an
emulated iPhone 13 through a view-only share link (Playwright). Output: `research/reports/img/desktop-mc.png`,
`research/reports/img/phone-mc.png`.
