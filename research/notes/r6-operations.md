# Operations, demonstrations and semantics: what existing systems teach (R6)

Sources were cloned outside the repo (`~/atermon-lab/r6-repos`) at the revisions in `research/revisions.md`
(R6 section). Marks: **[src]** read in source, **[doc]** their docs or README, **[run]** we ran it, **[R3]**
covered in `interface-automation.md`. No code was copied; licences are listed with the revisions.

## The question R6 asked

R3 made one screen understandable (elements, refs, evidence levels). R6 asks what lets knowledge about an
*application* be built once and reused: by later agents, programs and people, with no LLM at run time.

## Programming by demonstration and skill libraries

| system | how knowledge is captured | how it is reused | what we took / did differently |
|---|---|---|---|
| OpenAdapt (MIT) | records a GUI workflow once; "compile" turns it into a deterministic program **[doc]** | compiled replays make zero model calls ("219 -> 10 calls", their measurement) **[doc]**; served as MCP tools (`mcpify`) **[doc]**; "duplicate-submit protection on uncertain writes", read-back after writes, a receipt saying how each write was checked **[doc]** | the closest prior art to R6. Same conclusions reached independently: compile, don't re-plan; no retry after an uncertain write; say how a result was checked (our `verification`). Their replay "does not ask for approval or check the saved record" in `flow replay` **[doc]**; ours checks preconditions and effects on every run |
| Agent Workflow Memory (Apache-2.0) | an LLM *induces* workflows from trajectories, abstracting example-specific values **[doc]**, `induce_prompt.py` calls a hosted model **[src]** | workflows go into the agent's memory (prompt) **[doc]** | parameterisation is the core idea; but induced workflows are prompt text for an LLM, not executable. Ours are executable and checked; abstraction is mechanical (values that differ, or that the demonstrator names) |
| Voyager (MIT) | skills are JavaScript functions written by the model; a critic agent (GPT-4) self-verifies **[src]** `voyager.py`, `CriticAgent` | retrieval by embedding from a vector DB **[src]** `agents/skill.py` (Chroma) | skills as code, verified before being kept. We do not let a model's own judgement promote a skill: candidates are tested against the app and trusted by a person |
| WebRobot, others | (paper only; not read in source) | | demonstrations generalise over *which* item, not *how many keys*: ours compile navigation that ends on a named value into `select` |

## Exploration and model learning

| system | approach | lesson |
|---|---|---|
| DroidBot (MIT) | builds a UI transition graph (`UTG.add_transition(event, old_state, new_state)`) **[src]**; policies DFS/BFS (naive, greedy), monkey, replay **[src]** `input_policy.py` | states as screen abstractions and transitions as events is the right shape. Unbounded exploration sends arbitrary input: forbidden here on live sessions (brief), and in terminals a key can delete or submit |
| AALpy (licence not found in its root: read only) | active (L*, KV, L#) and passive (RPNI, EDSM) automata learning **[doc]** | active learning needs resets and an equivalence oracle; a real TUI with side effects provides neither cheaply. Passive learning from recorded runs is the realistic part, and what `record` gathers |

We did **not** build autonomous exploration. See the report's NO-GO.

## Semantics from the application

| system | what it exposes | lesson |
|---|---|---|
| terminal-control semantic protocol (MIT) | an owner-only Unix socket in `TERMCTRL_SEMANTIC_SOCKET`; a hello/ready handshake; `semantic.snapshot` returns `termctrl-semantic-snapshot-v1` nodes with `id`, `role`, `label?`, `focused`, `disabled` **[doc]** `docs/semantic-protocol.md`; only for apps started with the OpenTUI host profile; "snapshots are application output and must be treated as untrusted" **[doc]** | the right design for app-declared semantics (our evidence level `app`): opt-in, per-launch, untrusted. Its adapter covers one framework (OpenTUI). Compatibility is possible later (P2); nothing in R6 depends on it |
| AccessKit (Apache-2.0, licence file read) | a tree of nodes with roles and actions: `Click, Focus, Blur, Collapse, Expand, Decrement, Increment, ScrollIntoView, SetTextSelection, SetValue, ShowContextMenu, ...` **[src]** `accesskit/src/lib.rs` | the action vocabulary of R6's utilities (focus, select, toggle, invoke, set_value, scroll) maps onto these. In a terminal none of these exist unless the app declares them; `select` derives `Focus` from observation instead |
| UIA control patterns, AT-SPI | (docs only, from R3) | patterns (Invoke, Toggle, Selection, Value) are capabilities, not widgets: an operation is the terminal analogue, attached to an app rather than a control |
| BRLTTY (LGPL-2.1) | [R3] highlight and cursor tracking from attributes | confirms the physical evidence we rely on |
| TUI frameworks: Bubble Tea, Ratatui, Textual, prompt-toolkit, OpenTUI | no screen-reader or semantic output in the frameworks we read, except mentions in Textual's roadmap/FAQ **[src]** grep for "accessib" | apps built on them expose nothing beyond the grid. Derived and observed semantics are the only general path today |

## CLI introspection

| system | what | lesson |
|---|---|---|
| carapace-spec (MIT) | YAML spec: `name`, `description`, `flags` (`--optarg?`, `-r, --repeatable*`, `-v=`), `completion`, nested `commands` **[doc]** | a CLI's own description of itself is the strongest evidence for `via = "command"` operations: flags, values, subcommands. A profile could import one (not done) |
| withfig autocomplete-tools (MIT) | generators that produce completion specs from CLI frameworks **[doc]** (package list) | same: the program can describe itself; we would rather read that than guess |
| OSC 133 | (R0) prompt/command boundaries | lets a shell op know a command finished; not used by R6 profiles |

## Terminal testing

| system | lesson |
|---|---|
| tui-test (MIT) | Playwright-style terminal tests: `getByText("Continue")`, auto-waiting assertions **[doc]**. Locators by visible text plus waiting is the model `select`, `click` and `wait` steps follow |
| agent-tty, terminal-use, termless | [R3] commodity PTY + snapshot + keys tools; none keeps reusable application knowledge |

## What R6 adds that we did not find elsewhere

Stated carefully, as the R0 principle asks: the pieces exist (compiled replay in OpenAdapt, skill libraries
in Voyager, app semantics in terminal-control). We did not find, for terminal applications:

1. an operation format that is *executable without a model* and carries its own preconditions (states),
   effect class, parameter schema, verification and provenance, reusable from CLI, SDK and MCP alike;
2. a navigation primitive (`select`) that establishes focus from what moves, with no app knowledge;
3. a trust path where agent-taught and demonstrated knowledge stays a candidate until a person promotes it,
   and terminal output can never become configuration.
