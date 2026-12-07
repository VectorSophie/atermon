# ADR 0012: R6: application operations, profiles and a local-only default

**Status:** proposed for R6 (`r6/interfaces`). Nothing is merged, tagged or published.

## Context

R1–R5 built a shared, observable terminal runtime and an agent interface for *one screen at a time*. Every
agent still had to work out each application from scratch, every time. The R6 brief refocused the product:
Atermon makes terminal applications programmable, like the DOM and accessibility APIs do for browsers, and
accumulates reusable operational knowledge that later agents, programs, scripts and people can call with no
LLM at run time. It also asked to remove what does not serve that (browser, web server, shares by default).

## Decisions

1. **Operations live in declarative profiles, executed by the daemon.** A profile (TOML, `docs/profiles.md`)
   has states (screen conditions) and operations (parameterised steps with preconditions, an effect class,
   a JSON Schema, verification and provenance). `app.run` executes steps through the same handlers, scope and
   control lease as direct calls, so an operation can never do more than its caller could.
   - *Why declarative, not code:* a person must be able to review what an agent taught before it runs; a
     profile cannot run arbitrary code, and its programs are listed (`app.tools`).
   - *Why in the daemon:* CLI, SDK and MCP get identical behaviour, and checks cannot be skipped by a client.
2. **Terminal output never becomes configuration.** Agent-taught operations (`app.save`) and compiled
   demonstrations (`record.stop`) are written as *candidates*; only a person promotes one (`profile trust`).
   Imported profiles are candidates too.
3. **Effects are ordered and enforced.** `read < navigate < input < change < submit < destructive <
   authorize`. `destructive` and `authorize` need explicit confirmation on every call; an op cannot call a
   stronger op; MCP agents get confirmation only with `--allow-confirm` and programs only with
   `--allow-launch`.
4. **No retries, and delivery is reported.** A failed operation says whether input had reached the app. The
   runtime never repeats a step that may have acted. Only `check` (a read-only program) is polled.
5. **Verification is a reported level, never assumed:** `none`, `delivered`, `observed`, `state`, `external`.
6. **`select` is the generic navigation primitive.** It moves the app's own focus with its keys and decides
   from what moved (the focus style is learned per session), bounded, stopping on no progress or ambiguity,
   never pressing Enter. *Why not static rules:* R3/E8 showed no static rule finds "the selection" among
   several highlights (4/10), while the one that moves after a key does (10/10).
7. **Demonstrations compile mechanically.** No LLM in the compiler: values that differ between
   demonstrations, or that the demonstrator names, become parameters; navigation ending on a named value
   becomes `select`; an op declaring a parameter it does not use is refused (E10 G found the alternative
   silently ignoring its argument).
8. **Mechanisms are explicit.** An operation that runs the program itself rather than driving the interface
   says `via = "command"` (lazygit `stage` vs `stage_cli`, Claude Code `prompt` vs `ask`).
9. **The default build is local-only.** The browser client, web server and shares move behind the `web`
   cargo feature: the default binary contains no web server (on Unix it cannot open a TCP listener at all;
   Windows keeps its loopback IPC from R5); 98 → 65 dependencies (E10 F). Human takeover is native
   `atermon attach`. Interface priority: CLI, then SDKs, then MCP, then profiles, then remote.

## Alternatives considered

- **LLM-driven replay or "self-healing" operations** (Stagehand style): rejected. It puts a model in the run
  path and silently changes what runs. A broken operation fails; repair is a new candidate.
- **Autonomous exploration to learn apps** (DroidBot, active automata learning): not built. On a live session
  it sends arbitrary keys (forbidden by the brief), and terminal apps offer neither resets nor an equivalence
  oracle. Agent-assisted teaching with candidate review was built instead.
- **Python plug-ins for operations:** rejected for the trust reason in 1.
- **Removing the web client entirely:** kept as an opt-in feature because R2's shares and browser tests are
  still the only way to view a session from a phone.

## Consequences

- `atermon/0` gains methods (`app.*`, `select`, `record.*`) and no meanings change. `share.*` and `web.start`
  exist only in web builds (the `share` capability says so).
- Profiles need maintenance when applications change; `tested_with` and `limitations` say what was checked.
- The evidence (E10, `research/reports/R6_REPORT.md`) shows operations are cheaper for agents and reusable by programs,
  and also that agent-taught operations needed human review before they were reliable.
