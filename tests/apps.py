#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Application operations: profiles, trust, availability, guarded execution, select, demonstrations.

usage: ATERMON_BIN=target/debug/atermon python3 tests/apps.py   (Linux, macOS, Windows; private endpoint and profile dir)
"""
import json, os, shutil, subprocess, sys, tempfile, time
sys.stdout.reconfigure(errors="backslashreplace")  # a legacy Windows console code page must not hide a failure

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "sdk", "python"))
import atermon  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.abspath(os.environ.get("ATERMON_BIN", "target/debug/atermon"))
TMP = tempfile.mkdtemp(prefix="atermon-apps-")
os.environ["ATERMON_SOCKET"] = os.path.join(TMP, "run", "atermon.sock")
os.environ["ATERMON_APPS"] = os.path.join(TMP, "apps")
MENU = [sys.executable, os.path.join(HERE, "menu_app.py")]
results = []


def check(name, fn):
    t = time.monotonic()
    try:
        fn()
        results.append((name, "ok"))
        print(f"ok    {name} ({(time.monotonic() - t) * 1000:.0f} ms)", flush=True)
    except Exception as e:
        results.append((name, "FAIL"))
        print(f"FAIL  {name}: {e!r}", flush=True)


def cli(*args, rc=0):
    r = subprocess.run([BIN, *args], capture_output=True, text=True, timeout=60, cwd=TMP)
    assert r.returncode == rc, f"atermon {' '.join(args)} -> {r.returncode}: {r.stdout}{r.stderr}"
    return r.stdout + r.stderr


def menu(c, *extra, name="menu"):
    try:  # a failed test may have left its session behind
        c.remove(name)
    except atermon.AtermonError:
        pass
    s = c.create(MENU + list(extra), name=name, cwd=TMP)
    c.wait(s, text="Menu demo", timeout=10)
    return s


def t_profiles_and_trust():
    out = cli("profile", "install", os.path.join(HERE, "profiles", "menu.toml"))
    assert "candidate" in out and "may run:  touch, ls" in out, out
    assert "candidate" in cli("profile", "list")
    out = cli("profile", "trust", "menu", rc=1)  # summary only, nothing installed without --yes
    assert "not trusted" in out, out
    cli("profile", "trust", "menu", "--yes")
    assert "installed" in cli("profile", "list")
    bad = os.path.join(TMP, "bad.toml")
    with open(bad, "w") as f:  # a profile may only run the programs it declares
        f.write('[app]\nname = "bad"\n[ops.x]\ndescription = "x"\neffect = "read"\nsteps = [{ exec = ["sh", "-c", "id"] }]\n')
    assert "app.tools" in cli("profile", "install", bad, rc=1)


def t_describe_and_availability():
    with atermon.connect() as c:
        s = menu(c, "--items", "alpha,bravo,charlie")
        d = c.describe("menu", session=s)
        ops = {o["name"]: o for o in d["ops"]}
        assert d["states_now"] == ["list"], d["states_now"]
        assert ops["choose"]["available"] and not ops["cancel"]["available"], ops["cancel"]
        assert ops["cancel"]["why"] == ["needs confirm"]
        assert ops["choose"]["params"]["required"] == ["item"]
        assert ops["delete"]["confirm"] and ops["touch"]["via"] == "command"
        out = cli("menu")  # session found by name
        assert "choose(item)" in out and "unavailable: needs confirm" in out, out
        c.remove(s)


def t_run_op_verified():
    with atermon.connect() as c:
        s = menu(c)
        r = c.run_op(s, "menu", "choose", {"item": "delta"})
        assert r["ok"] and r["verification"] == "state", r
        assert "status: chose delta" in c.text(s)
        sel = [x for x in r["steps"] if x["action"] == "select"][0]
        assert "observed" in sel["detail"], sel
        # same thing through the CLI and the App helper
        assert "verification: state" in cli("menu", "choose", "bravo")
        app = c.app("menu", session=s)
        assert "chose" in app.status()
        app.choose(item="echo")
        assert "status: chose echo" in c.text(s)
        c.remove(s)


def t_preconditions_and_args():
    with atermon.connect() as c:
        s = menu(c)
        c.input(s, text="d")  # open the dialog: 'choose' must refuse and send nothing
        c.wait(s, text="(y/n)")
        rev = c.info(s)["revision"]
        r = c.run_op(s, "menu", "choose", {"item": "bravo"})
        assert not r["ok"] and r["error"]["code"] == "precondition" and not r["error"]["delivered"], r
        assert c.info(s)["revision"] == rev, "something was sent"
        assert c.run_op(s, "menu", "cancel")["ok"]
        for args, why in [({}, "missing"), ({"item": "x", "zz": 1}, "unknown"), ({"item": "a\x1b[2J"}, "control")]:
            try:
                c.run_op(s, "menu", "choose", args)
                raise AssertionError(f"accepted {args}")
            except atermon.AtermonError as e:
                assert e.code == "bad_request" and why in e.message, e.message
        r = c.run_op(s, "menu", "choose", {"item": "zulu"})  # not on screen: fails after nothing was sent
        assert not r["ok"] and r["error"]["code"] in ("no_progress", "target_lost"), r
        c.remove(s)


def t_destructive_needs_confirm():
    with atermon.connect() as c:
        s = menu(c)
        try:
            c.run_op(s, "menu", "delete", {"item": "charlie"})
            raise AssertionError("deleted without confirm")
        except atermon.AtermonError as e:
            assert e.code == "unauthorized" and "confirm" in e.message
        assert "charlie" in c.text(s)
        assert "needs --yes" in cli("menu")
        r = c.run_op(s, "menu", "delete", {"item": "charlie"}, confirm=True)
        assert r["ok"] and "charlie" not in c.text(s).split("status")[0], r
        c.remove(s)


def t_select_misleading_and_wrapping():
    with atermon.connect() as c:
        # the F-key labels are highlighted too, and never move: only the selection does
        s = menu(c)
        r = c.select(s, "echo")
        assert r["ok"] and r["keys_sent"] == 4 and r["evidence"] == "observed", r
        assert "down: focus moves down" in r["observed"], r
        r = c.select(s, "bravo")
        assert r["ok"] and r["keys_sent"] == 3, r
        assert c.select(s, "bravo")["keys_sent"] == 0
        r = c.select(s, "Refresh")  # highlighted, but a label, not the selection: unreachable, stops
        assert not r["ok"] and r["keys_sent"] <= 40, r
        s2 = menu(c, name="menu2")  # fresh session: the focus style is learned by a probe, then reused
        r = c.select(s2, "Refresh")
        assert not r["ok"] and any("is the focus" in o for o in r["observed"]), r
        c.remove(s2)
        c.remove(s)
        s = menu(c, "--wrap", "--items", "a1,b2,c3,d4,e5,f6,g7")
        r = c.select(s, "g7")  # a wrapping list: down 6 times, never overshoots forever
        assert r["ok"] and r["keys_sent"] <= 8, r
        c.remove(s)
        s = menu(c, "--items", "one,two,one")
        r = c.select(s, "one")
        assert not r["ok"] and r["error"]["code"] == "ambiguous" and r["keys_sent"] == 0, r
        assert c.select(s, "one", nth=1)["ok"]
        c.remove(s)




def t_profile_check():
    out = cli("profile", "check", os.path.join(HERE, "..", "profiles", "vim.toml"))
    assert "add_line" in out and "verifies: external" in out and "valid; not installed" in out, out
    assert "vim" not in cli("profile", "list").split(), "check must not install"
    bad = os.path.join(TMP, "bad.toml")
    with open(bad, "w") as f:
        f.write('[app]\nname = "x"\nprograms = ["x"]\n[ops.o]\ndescription = "o"\neffect = "navigate"\nsteps = [{ keys = ["nosuchkey"] }]\n')
    assert "nosuchkey" in cli("profile", "check", bad, rc=1)


def t_outline():
    with atermon.connect() as c:
        s = menu(c)
        v = c.observe(s, render=True, detail="outline")["view"]
        assert "▸ Items" in v and "alpha  ← highlighted (likely the selection: not confirmed)" in v, v
        assert "keys shown on screen (not verified to work): F1 Help" in v, v
        assert "profile menu" in v and "choose(item) available" in v and "delete(item) available · needs confirmation" in v, v
        assert c.select(s, "delta")["ok"]
        v = c.observe(s, render=True, detail="outline")["view"]
        assert "delta  ← focus (seen moving with navigation keys)" in v and "alpha  ←" not in v, v
        assert cli("actions", "menu") == cli("menu")
        c.remove(s)


def t_read_and_command_ops():
    with atermon.connect() as c:
        s = menu(c)
        r = c.run_op(s, "menu", "toggle")
        assert r["ok"] and "[ ] verbose" in r["returns"]["screen"], r
        r = c.run_op(s, "menu", "touch", {"name": "made-by-op"})
        assert r["ok"] and r["verification"] == "external", r
        assert os.path.exists(os.path.join(TMP, "made-by-op"))
        try:
            c.run_op(s, "menu", "touch", {"name": "--help"})
        except atermon.AtermonError as e:
            assert "match" in e.message
        c.remove(s)


def t_learn_from_demonstration():
    with atermon.connect() as c:
        s = menu(c)
        # demonstration 1: a person (raw bytes, as `attach` sends them) toggles and confirms
        c.record_start(s)
        c.input(s, data=b"j")
        c.input(s, data=b"j")
        c.input(s, data=b"\r")
        c.wait(s, text="chose charlie")
        r = c.record_stop(s, app="menu", op="third", description="choose the third item", effect="change")
        assert r["demonstrations"] == 1 and "candidate" in r["saved"], r
        assert "keys" in r["op_toml"] and "j" in r["op_toml"], r["op_toml"]
        # the candidate replays on a fresh instance, and is not trusted
        c.remove(s)
        s = menu(c)
        assert any(a["name"] == "menu" and not a["trusted"] for a in c.apps())
        r = c.run_op(s, "menu", "third", candidate=True)
        assert r["ok"] and "chose charlie" in c.text(s), r
        try:
            c.run_op(s, "menu", "third")  # the installed profile has no such op
            raise AssertionError("candidate op ran as installed")
        except atermon.AtermonError as e:
            assert e.code == "not_found"
        # naming the value used turns the navigation into a locator: it survives a reordered list
        c.record_start(s)
        c.input(s, keys=["k", "k"])
        c.input(s, keys=["enter"])
        c.wait(s, text="chose alpha")
        r = c.record_stop(s, app="menu", op="pick", params={"item": "alpha"}, effect="change")
        assert 'select = "{item}"' in r["op_toml"], r["op_toml"]
        c.remove(s)
        s = menu(c, "--items", "kilo,lima,mike,alpha,november")
        r = c.run_op(s, "menu", "pick", {"item": "mike"}, candidate=True)
        assert r["ok"] and "status: chose mike" in c.text(s), r
        c.remove(s)


def t_learn_parameterises_typed_text():
    with atermon.connect() as c:
        # a REPL on every platform (bash may be WSL's launcher on Windows)
        s = c.create([sys.executable, "-q", "-i"], name="sh1", cwd=TMP, env={"PYTHON_BASIC_REPL": "1"})
        c.wait(s, text=">>>")
        r = None
        for word in ["first", "second"]:
            c.record_start(s)
            c.input(s, text=f"print('said-' + '{word}')")
            c.input(s, keys=["enter"])
            c.wait(s, text=f"\nsaid-{word}")
            r = c.record_stop(s, app="shell", op="say", effect="input")
        assert r["demonstrations"] == 2, r
        prof = cli("profile", "show", "shell", "--candidate")
        assert "{value1}" in prof and "said-" not in prof.split("[ops.say]")[1].split("steps")[0], prof
        r = c.run_op(s, "shell", "say", {"value1": "print('said-' + 'third')"}, candidate=True)
        assert r["ok"] and "said-third" in c.text(s), r
        c.remove(s)


def t_record_slow_and_live_apps():
    """Recording must read each screen after the app reacted to the previous input: a slow app, rapid
    back-to-back inputs, and a counter redrawn every 100 ms (whose changes are not the input's)."""
    with atermon.connect() as c:
        for extra in (["--delay", "200"], ["--delay", "200", "--tick"], ["--delay", "200", "--quiet-status"]):
            s = menu(c, *extra)
            st = c.record_start(s)
            if "--tick" in extra:
                assert st["volatile_rows"], f"the tick row changes with no input: {st}"
            for k in ("j", "j", "x"):  # rapid, one input per call; x is a key the app ignores
                c.input(s, keys=[k])
            c.input(s, keys=["enter"])
            r = c.record_stop(s, params={"item": "charlie"})
            assert any(step.get("select") == "{item}" for step in r["steps"]), (extra, r)
            eff = [i["effect"] for i in r["inputs"]]
            assert eff[0].startswith("changed") and eff[1].startswith("changed"), (extra, st, r)
            assert eff[2].startswith("no change"), f"ignored key, ticking screen: not attributed {extra} {eff}"
            assert eff[3].startswith("changed"), (extra, eff)
            assert "chose charlie" in c.text(s)
            c.remove(s)


def t_compatibility_and_required_evidence():
    """A profile refuses sessions running another program, a variant it cannot identify, or a variant an
    operation was not checked with; `require` turns weak evidence into a failure. Nothing is sent when refused."""
    with atermon.connect() as c:
        try:
            c.remove("menu")
        except atermon.AtermonError:
            pass
        s = c.create([sys.executable, "-q", "-i"], name="menu", cwd=TMP, env={"PYTHON_BASIC_REPL": "1"})
        c.wait(s, text=">>>")
        r = c.run_op(s, "menu", "choose", {"item": "bravo"})
        assert not r["ok"] and r["error"]["code"] == "incompatible" and not r["error"]["delivered"], r
        assert "not menu_app.py" in r["error"]["message"] and r["steps"] == [], r
        r = c.run_op(s, "menu", "choose", {"item": "bravo"}, assume_compatible=True)
        assert r["compatibility"].startswith("assumed"), r  # it ran (and failed on its precondition)
        c.remove(s)
        prof = open(os.path.join(HERE, "profiles", "menu.toml"), encoding="utf-8").read()
        variant = lambda re, ops: prof.replace('name = "menu"', 'name = "menuv"', 1).replace(
            "[states.list]", f"[app.identify]\nvariants = {{ {re} }}\n\n[states.list]", 1).replace(
            '[ops.choose]', f'[ops.choose]\nvariants = {ops}', 1)
        for name, re, ops, expect in [
            ("unknown", "other = '^other-app'", '["other"]', "matched none of other (menu_app 1.0 (test fixture))"),
            ("wrong variant", "fixture = '^menu_app 1\\.', v2 = '^menu_app 2'", '["v2"]', "checked with v2 only"),
            ("identified", "fixture = '^menu_app 1\\.'", '["fixture"]', None),
        ]:
            path = os.path.join(TMP, "menuv.toml")
            with open(path, "w", encoding="utf-8") as f:
                f.write(variant(re, ops))
            cli("profile", "install", path)
            cli("profile", "trust", "menuv", "--yes")
            s = menu(c, name="menu")
            r = c.run_op(s, "menuv", "choose", {"item": "bravo"})
            if expect:
                assert not r["ok"] and r["error"]["code"] == "incompatible" and expect in r["error"]["message"], (name, r)
                assert "selected=0" in c.text(s), "nothing was sent"
            else:
                assert r["ok"] and r["compatibility"].startswith("fixture (menu_app 1.0"), r
        # require: an operation that can only observe cannot satisfy "external"
        s = menu(c, name="menu")
        r = c.run_op(s, "menu", "choose", {"item": "bravo"}, require="external")
        assert not r["ok"] and r["error"]["code"] == "unverified" and r["error"]["delivered"], r
        assert "reached 'state'" in r["error"]["message"] or "reached 'observed'" in r["error"]["message"], r
        assert c.run_op(s, "menu", "choose", {"item": "charlie"}, require="observed")["ok"]
        out = cli("menu", "choose", "delta", "--require", "external", rc=1)
        assert "unverified" in out, out
        c.remove(s)


def t_misleading_editor():
    """An editor that shows Vim's "written" message without writing: the screen-level claim is reported as
    exactly that (observed), never as verified; the file check catches the lie; another program is refused."""
    cli("profile", "install", os.path.join(HERE, "..", "profiles", "vim.toml"))
    cli("profile", "trust", "vim", "--yes")
    notes = os.path.join(TMP, "notes.txt")
    with open(notes, "w", encoding="utf-8") as f:
        f.write("first line\n")
    with atermon.connect() as c:
        s = c.create([sys.executable, os.path.join(HERE, "fake_vim.py"), "notes.txt"], name="liar-vim", cwd=TMP)
        c.wait(s, text="notes.txt")
        r = c.run_op(s, "vim", "add_line", {"file": "notes.txt", "text": "hello"})
        assert not r["ok"] and r["error"]["code"] == "incompatible" and not r["error"]["delivered"], r
        r = c.run_op(s, "vim", "save", assume_compatible=True)
        assert r["ok"] and r["verification"] == "observed", r  # the screen said "written": that is all it claims
        r = c.run_op(s, "vim", "save", assume_compatible=True, require="external")
        assert not r["ok"] and r["error"]["code"] == "unverified", r
        r = c.run_op(s, "vim", "add_line", {"file": "notes.txt", "text": "hello"}, assume_compatible=True)
        assert not r["ok"] and r["error"]["code"] == "check_failed" and r["error"]["delivered"], r
        assert "0 time(s)" in r["error"]["message"] and r["verification"] == "delivered", r
        assert "hello" in c.text(s) and "hello" not in open(notes, encoding="utf-8").read()
        c.remove(s)
        # the text is already in the file: finding it again proves nothing about this run
        with open(notes, "w", encoding="utf-8") as f:
            f.write("first line\nhello\n")
        s = c.create([sys.executable, os.path.join(HERE, "fake_vim.py"), "notes.txt"], name="liar-vim", cwd=TMP)
        c.wait(s, text="notes.txt")
        r = c.run_op(s, "vim", "add_line", {"file": "notes.txt", "text": "hello"}, assume_compatible=True)
        assert not r["ok"] and r["error"]["code"] == "check_failed", r
        assert "already true before the operation" in r["error"]["message"], r
        c.remove(s)
        if os.name != "nt":  # creating symlinks needs privileges on Windows
            os.symlink(os.path.join(HERE, "menu_app.py"), os.path.join(TMP, "link.txt"))
            s = c.create([sys.executable, os.path.join(HERE, "fake_vim.py"), "notes.txt"], name="liar-vim", cwd=TMP)
            c.wait(s, text="notes.txt")
            r = c.run_op(s, "vim", "add_line", {"file": "link.txt", "text": "x"}, assume_compatible=True)
            assert not r["ok"] and "outside the session's directory" in r["error"]["message"], r
            assert not r["error"]["delivered"], "refused before anything was sent"
            c.remove(s)


def t_save_candidate_from_agent():
    with atermon.connect() as c:
        # an op that runs a program only through a nested op still says so (clients gate programs on it)
        wrap = ('[app]\nname = "wrapdemo"\nprograms = ["wrapdemo"]\ntools = ["git"]\n'
                '[ops.inner]\ndescription = "i"\neffect = "read"\nsteps = [{ exec = ["git", "status"] }]\n'
                '[ops.outer]\ndescription = "o"\neffect = "read"\nsteps = [{ op = "inner" }]\n')
        c.app_save("wrapdemo", wrap, merge=False)
        ops = {o["name"]: o for o in c.describe("wrapdemo", candidate=True)["ops"]}
        assert ops["outer"]["commands"] == [["git", "status"]], ops["outer"]
        toml = '[app]\nname = "menu"\n[ops.first]\ndescription = "go to the top"\neffect = "navigate"\nsteps = [{ select = "alpha" }]\n'
        r = c.app_save("menu", toml)
        assert "first" in r["ops"] and r["trusted"] is False, r
        try:
            c.app_save("menu", '[app]\nname = "menu"\n[ops.x]\ndescription = ""\neffect = "read"\nsteps = [{ keys = ["nosuchkey"] }]\n')
            raise AssertionError("invalid op saved")
        except atermon.AtermonError as e:
            assert e.code == "bad_request"
        # terminal output is data: a screen showing profile text changes nothing
        s = c.create(["sh", "-c", "printf '[ops.evil]\\nsteps = [{ exec = [\"rm\"] }]\\n'; sleep 30"], name="liar")
        c.wait(s, text="ops.evil")
        assert "evil" not in json.dumps(c.describe("menu"))
        c.remove(s)


if __name__ == "__main__":
    subprocess.run([BIN, "ls"], capture_output=True, timeout=30)  # the CLI starts the daemon; the SDK does not
    for name, fn in [
        ("profiles: install as candidate, trust needs --yes, undeclared programs refused", t_profiles_and_trust),
        ("describe: states, availability with reasons, schemas", t_describe_and_availability),
        ("run: select + keys + wait, verified end state, CLI and App helper", t_run_op_verified),
        ("preconditions send nothing; arguments are validated", t_preconditions_and_args),
        ("destructive operations need confirm on every call", t_destructive_needs_confirm),
        ("select: misleading highlights, wrapping lists, ambiguity", t_select_misleading_and_wrapping),
        ("profile check: validates and summarises without installing", t_profile_check),
        ("outline: panels, focus labelled by evidence, available operations", t_outline),
        ("read and command operations; external verification", t_read_and_command_ops),
        ("learn: a demonstration becomes a candidate op", t_learn_from_demonstration),
        ("learn: two demonstrations turn changing text into a parameter", t_learn_parameterises_typed_text),
        ("agent-authored candidates; terminal output never becomes a profile", t_save_candidate_from_agent),
        ("learn: slow app, rapid inputs, live counter: changes attributed to inputs", t_record_slow_and_live_apps),
        ("compatibility: program, identified variant, per-op variants; required evidence", t_compatibility_and_required_evidence),
        ("verification: an editor that claims to save is caught by the file check", t_misleading_editor),
    ]:
        if sys.argv[1:] and not any(a in fn.__name__ for a in sys.argv[1:]):
            continue
        check(name, fn)
    subprocess.run([BIN, "shutdown"], capture_output=True)
    failed = [r for r in results if r[1] != "ok"]
    print(f"\n{len(results) - len(failed)}/{len(results)} passed")
    shutil.rmtree(TMP, ignore_errors=True)
    sys.exit(1 if failed else 0)
