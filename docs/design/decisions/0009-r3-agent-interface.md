# ADR 0009: R3 — agent interface, observation and interaction utilities

**Status:** accepted for R3 (implementation decisions; revisit at R4).

## Context

R2 gave agents rendered text at a revision. Text loses what TUIs mostly communicate with: colour and
layout. In E8, plain text showed the selected item in 3 of 10 menus. Agents also had no way to say
"act on *that*" other than coordinates or a whole-screen revision guard, which starves on apps that
redraw continuously. Research on browser and terminal automation (`research/notes/interface-automation.md`)
showed refs, strict locators and diffs are the patterns agents use well elsewhere.

## Decisions

1. **One observation model, in the host.** `view.rs` turns the engine grid into elements (highlight,
   region, bar, box, key, checkbox/radio, prompt, link, match). `observe` and `find` are protocol methods,
   so the CLI (`atermon observe`), SDK, MCP adapter and any future client read the same thing. The
   adapters contain no screen logic.

2. **Evidence is part of the data.** Each element says `physical`, `derived`, `heuristic` or `app`.
   A highlight is reported as "differently coloured", never as "selected". Engine differences are
   reported as absent fields, not equalised (`research/notes/terminal-semantics.md`).

3. **Deterministic only.** No LLM, no vision model, no learned classifier in the runtime. Heuristics are
   a few regular expressions, labelled as heuristics.

4. **Refs plus guarded targets, never retargeting.** Refs are per connection, stable while an element is
   unchanged, and checked at action time against their cells; a mismatch is `stale` with what is there
   now. `{find, nth}` locators fail on ambiguity. Targets replace whole-screen revision guards for apps
   that redraw (the htop problem).

5. **Diffs include elements.** `since_last` returns changed rows *and* new/removed elements, because a
   selection move is often style-only (6 of 11 keys in E8 changed no text).

6. **Composition stays out of the protocol.** `act` (batch, stop on first failure, not atomic) lives in
   the SDK and the MCP adapter. The protocol gets only what needs the host's atomicity: observe, find,
   targets, click.

7. **The MCP adapter is thin, stdio, Apache-2.0.** Its tools follow the credential's scope (view-only
   gets no input tools); launching programs is a separate opt-in; it never takes control on its own;
   every result is marked untrusted; hidden input is flagged; nothing is recorded.

8. **Additive protocol change within `atermon/0`.** New methods, fields, an error code (`ambiguous`) and
   capabilities. One relaxation: `mouse.row`/`col` became optional when a `target` is given; existing
   clients that send them are unaffected.

## Consequences

- E8: the selection is inside a highlight in 10/10 ground-truth scenarios on both engines, and the
  highlight that moves after a key identifies it in 10/10. A static rule does not (4/10).
- The view costs a median 2.3x plain text; the `since_last` view after a key costs about a third of
  re-reading the text. Representation results only; no agent was evaluated.
- Heuristics fire on prose (E8 adversarial case). They are labelled; agents must treat them as hints.

## Rejected or deferred

- Region-crop parameter for `observe`, host-side screenshots, recording: not needed yet, or in conflict
  with "no secrets by default".
- A widget-metadata side channel for cooperating toolkits (level-4 evidence): worth doing with a toolkit
  partner (OpenTUI, Textual); not in R3.
- OSC 133 exit status: blocked on libghostty-vt exposing it.
- Agent-performance evaluation with real models: needs approval for model usage.
