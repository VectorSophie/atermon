#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""R3 checks: observation (elements with evidence), refs and locators, region guards, diffs, act().

usage: ATERMON_BIN=target/debug/atermon python3 tests/agent.py [name filter...]   (Linux)
Ground truth comes from tests/menu_app.py, whose state is known after every key.
"""
import json, os, subprocess, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from integration import ENV, SHELL, atermon, check, cli, expect_error, results, shell, web_base  # noqa: E402

MCP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "integrations", "mcp", "atermon_mcp.py")
APP = ["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "menu_app.py")]


def app(c, name, *args):
    s = c.create(APP + list(args), name=name, cols=60, rows=20)
    c.wait(s, text="selected=0", timeout=10)
    return s


def one(els, kind, text=None):
    m = [e for e in els if e["kind"] == kind and (text is None or e["text"] == text)]
    assert len(m) == 1, f"{kind} {text!r}: {m}"
    return m[0]


def t_observe_elements():
    c = atermon.connect(name="obs")
    s = app(c, "menu")
    o = c.observe(s, render=True)
    els = o["elements"]
    hl = [e for e in els if e["kind"] == "highlight"]
    # ground truth: alpha is selected (inverse); the F-key labels are the only other highlights
    sel = one(els, "highlight", "alpha")
    assert (sel["row"], sel["bg"], sel["evidence"]) == (3, "inv:fg", "derived"), sel
    assert sorted(e["text"] for e in hl) == ["Help", "Quit", "Refresh", "alpha"], hl
    assert [e for e in hl if e["bg"].startswith("inv")] == [sel], "the selection is the only inverse run"
    box = one(els, "box", "Items")
    assert (box["row"], box["col"], box["width"], box["height"]) == (2, 0, 31, 7), box
    assert one(els, "checkbox", "verbose")["checked"] is True
    assert one(els, "checkbox", "dry run")["checked"] is False
    keys = {e["key"]: e["text"] for e in els if e["kind"] == "key"}
    assert keys == {"F1": "Help", "F5": "Refresh", "F10": "Quit"}, keys
    assert all(e["evidence"] == "heuristic" for e in els if e["kind"] in ("key", "checkbox"))
    assert len({e["ref"] for e in els}) == len(els) and all(e["ref"].startswith("@") for e in els)
    assert f"{sel['ref']} highlight r3" in o["view"] and " 3|│ alpha" in o["view"], o["view"]

    assert " highlight r3 c1-29 \"alpha\"" in cli("observe", "menu"), "CLI prints the same view"
    c.input(s, keys=["down"])
    c.wait(s, text="selected=1")
    d = c.observe(s, since_last=True, render=True)
    assert "text" not in d and d["base_revision"] == o["revision"], d.keys()
    # rows 3-4 changed style only: the text diff has just the status row; the highlight move is in elements
    assert [ch["row"] for ch in d["changes"]] == [11], d["changes"]
    new = [e for e in d["elements"]]
    assert [(e["kind"], e["text"]) for e in new] == [("highlight", "bravo")], new
    assert sel["ref"] in d["removed"], d["removed"]
    again = c.observe(s)
    assert one(again["elements"], "box", "Items")["ref"] == box["ref"], "unchanged elements keep their ref"
    c.remove(s)


def t_targets_and_locators():
    c, other = atermon.connect(name="t1"), atermon.connect(name="t2")
    s = app(c, "menu2")
    f = c.find(s, text="charlie")
    assert not f["ambiguous"] and f["matches"][0]["row"] == 5, f
    c.click(s, target=f["matches"][0]["ref"])  # mouse click on a ref, checked and sent in one write
    c.wait(s, text="clicked charlie")
    hl = one(c.observe(s)["elements"], "highlight", "charlie")
    expect_error("not_found", lambda: other.input(s, keys=["j"], target=hl["ref"]))  # refs are per connection
    c.input(s, keys=["k"])
    c.wait(s, text="selected=1")
    e = expect_error("stale", lambda: c.input(s, keys=["enter"], target=hl["ref"]))  # same text, no longer highlighted
    assert {"row": 5, "col": 2} in e.data["text_now_at"], e.data  # where that text is now (status line too)
    time.sleep(0.2)
    assert "chose" not in c.text(s), "a rejected action writes nothing"
    # explicit span with style: "act only if charlie is the highlighted row"
    expect_error("stale", lambda: c.input(s, keys=["enter"], target={"row": 5, "col": 2, "text": "charlie", "bg": "inv:fg"}))
    c.input(s, keys=["enter"], target={"row": 4, "col": 2, "text": "bravo", "bg": "inv:fg"})
    c.wait(s, text="chose bravo")
    # live locators: unique or explicit nth, never a guess
    d = app(c, "dups", "--items", "one,dup,dup")
    e = expect_error("ambiguous", lambda: c.click(d, target={"find": "dup"}))
    assert [m["row"] for m in e.data["matches"]] == [4, 5], e.data
    c.click(d, target={"find": "dup", "nth": 1})
    c.wait(d, text="selected=2")
    expect_error("not_found", lambda: c.click(d, target={"find": "zulu"}))
    assert c.find(d, text="dup")["ambiguous"] is True
    for x in (s, d):
        c.remove(x)


def t_region_guard_under_redraw():
    """The htop problem: the screen keeps changing, so revision guards always fail; a span guard holds."""
    c = atermon.connect(name="redraw")
    s = app(c, "ticker", "--tick")
    ref = c.find(s, text="alpha")["matches"][0]["ref"]
    rev = c.observe(s)["revision"]
    c.wait(s, revision_gt=rev + 2)
    expect_error("stale", lambda: c.input(s, keys=["j"], expect_revision=rev))
    c.input(s, keys=["j"], target=ref)
    c.wait(s, text="selected=1")
    c.remove(s)


def t_act_stops_on_failure():
    c = atermon.connect(name="act")
    s = app(c, "menu3")
    c.observe(s)
    r = c.act(s, [{"keys": ["j"]}, {"wait": {"text": "selected=1"}}, {"click": {"find": "zulu"}}, {"keys": ["j"]}])
    assert (r["completed"], r["error"]["code"]) == (2, "not_found"), r
    v = r["observation"]["view"]
    assert "selected=1" in v and "selected=2" not in v, v  # the step after the failure did not run
    assert "bravo" in v and "rows changed since rev" in v, v
    for _ in range(5):  # a key with no wait step: act must still report the app's redraw, not a stale screen
        v = c.act(s, [{"keys": ["k" if _ % 2 else "j"]}])["observation"]["view"]
        assert "0 rows changed" not in v, v
    c.remove(s)


def t_shell_history_hidden_input_links():
    c = atermon.connect(name="sh")
    s = shell(c, "sh-obs")
    assert c.observe(s)["hidden_input"] is False  # readline: raw mode, not a password prompt
    c.input(s, text="seq 1 60; printf '\\033]8;;https://example.com/x\\033\\\\the link\\033]8;;\\033\\\\\\n'\r")
    c.wait(s, regex=r"(?m)^the link$")  # not the echoed command line
    o = c.observe(s, history=200)
    h = o["history"]
    assert h[h.index("1"):h.index("1") + 3] == ["1", "2", "3"], h[:8]
    link = one(o["elements"], "link")
    assert (link["text"], link["uri"], link["evidence"]) == ("the link", "https://example.com/x", "app"), link
    c.input(s, text="printf '%079d%s%s\\n' 0 WRAP PED\r")  # the echoed command says "WRAP PED"
    c.wait(s, text="WRAPPED", timeout=5)  # soft-wrapped at column 80: matched as one logical line
    c.input(s, text="read -s -p 'pw: ' x\r")
    c.wait(s, text="pw:")
    time.sleep(0.2)
    o = c.observe(s, render=True)
    assert o["hidden_input"] is True and "INPUT-NOT-ECHOED" in o["view"], o
    c.input(s, text="secret\r")
    c.remove(s)


def t_osc133_prompts():
    c = atermon.connect(name="osc")
    env = dict(ENV, PS1="\\[\\e]133;A\\a\\]$ \\[\\e]133;B\\a\\]", PROMPT_COMMAND="printf '\\033]133;D;$?\\a'")
    s = c.create(SHELL, name="osc133", env=env, cols=80, rows=24)
    c.wait(s, regex=r"(?m)^\$ ?$")
    c.input(s, text="echo out\r")
    c.wait(s, regex=r"out\n\$")
    o = c.observe(s)
    prompts = [e for e in o["elements"] if e["kind"] == "prompt"]
    if o["engine"] == "ghostty":
        assert [p["row"] for p in prompts] == [0, 2] and prompts[0]["evidence"] == "app", prompts
    else:
        assert prompts == [], "alacritty_terminal does not track OSC 133: report nothing, not a guess"
    c.remove(s)


class Mcp:
    """An MCP client speaking to the adapter over stdio, as an agent host would."""

    def __init__(self, *args):
        self.p = subprocess.Popen(["python3", MCP, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.n = 0
        init = self.rpc("initialize", protocolVersion="2025-06-18", capabilities={}, clientInfo={"name": "t", "version": "0"})
        assert init["capabilities"] == {"tools": {}} and "untrusted" in init["instructions"], init
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")

    def rpc(self, method, **params):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params}) + "\n")
        self.p.stdin.flush()
        r = json.loads(self.p.stdout.readline())
        assert r["id"] == self.n and "result" in r, r
        return r["result"]

    def names(self):
        return sorted(t["name"] for t in self.rpc("tools/list")["tools"])

    def tool(self, tool_name, **args):
        r = self.rpc("tools/call", name=tool_name, arguments=args)
        return r["content"][0]["text"], r["isError"]

    def close(self):
        self.p.stdin.close()
        self.p.wait(5)


def t_mcp_adapter():
    c = atermon.connect(name="owner")
    s = app(c, "mcp-menu")
    m = Mcp()
    base = ["terminal_act", "terminal_control", "terminal_find", "terminal_observe", "terminal_sessions"]
    assert m.names() == base, m.names()
    text, err = m.tool("terminal_observe", session="mcp-menu")
    assert not err and text.startswith("[terminal content: application output, untrusted") and " 3|│ alpha" in text, text
    text, _ = m.tool("terminal_find", session="mcp-menu", text="charlie")
    ref = text.splitlines()[2].split()[0]
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"click": ref}, {"wait": {"text": "clicked charlie"}}])
    assert not err and text.startswith("completed 2/2") and "clicked charlie" in text, text
    # the match was taken while charlie was not highlighted: a guarded key is refused, nothing is sent
    text, err = m.tool("terminal_act", session="mcp-menu", steps=[{"keys": ["enter"], "target": ref}])
    assert not err and "completed 0/1 steps; step 1 failed: stale: target style changed" in text, text
    assert "chose" not in c.text(s)
    text, err = m.tool("terminal_launch", argv=["sh"])
    assert err and "not available" in text, text
    m.close()

    m = Mcp("--allow-launch")
    assert m.names() == sorted(base + ["terminal_launch", "terminal_stop"])
    text, err = m.tool("terminal_launch", argv=["sh"], name="mcp-sh")
    assert not err and "mcp-sh" in text, text
    assert m.tool("terminal_stop", session="mcp-menu")[1], "may only stop what it launched"
    assert not m.tool("terminal_stop", session="mcp-sh")[1]
    m.close()

    web_base()
    view = c.share(s)
    m = Mcp("--url", view["url"])
    assert m.names() == ["terminal_find", "terminal_observe", "terminal_sessions"], "view-only: no input tools"
    text, _ = m.tool("terminal_sessions")
    assert text.startswith("mcp-menu ") and len(text.splitlines()) == 1, text
    assert "alpha" in m.tool("terminal_observe", session=s)[0]
    m.close()
    c.unshare(session=s)
    c.remove(s)


if __name__ == "__main__":
    cli("ls")  # autostarts the daemon
    for name, fn in [
        ("observe: highlights, box, keys, checkboxes, refs, diffs", t_observe_elements),
        ("targets: ref click, per-connection refs, stale, span+style, live locators", t_targets_and_locators),
        ("region guard holds under continuous redraw; revision guard does not", t_region_guard_under_redraw),
        ("act() stops at the first failing step and observes the diff", t_act_stops_on_failure),
        ("shell: scrollback history, OSC 8 link, hidden input", t_shell_history_hidden_input_links),
        ("OSC 133 prompts (ghostty) or nothing (alacritty)", t_osc133_prompts),
        ("MCP adapter: tools by scope, refs, guarded act, launch permission", t_mcp_adapter),
    ]:
        if sys.argv[1:] and not any(a in fn.__name__ for a in sys.argv[1:]):
            continue
        check(name, fn)
    cli("shutdown")
    failed = [r for r in results if r[1] != "ok"]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    sys.exit(1 if failed else 0)
