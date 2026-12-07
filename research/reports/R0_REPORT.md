# Atermon R0 report: research, investigation and technical definition

**Branch:** `research/r0`.

**Status:** findings for owner review. No production code has been written. Every architectural decision below is *proposed* until approved (see the GO/NO-GO table).

**Evidence base:**
- Source reading of 8 direct competitors, 10 infrastructure projects and about 15 adjacent tools at pinned commits (`research/revisions.md`).
- Seven lab experiments, E1–E7 (`research/notes/findings.md`, `research/results/`).
- A 77-app corpus (`benchmarks/corpus/apps.json`).

Throughout, **A/S/T** mark claims that are advertised, verified in source, or tested in the lab.

---

## 1. What problem should Atermon actually solve?

Running a terminal app and scraping its screen is solved. At least 15 tools do it (S).

The unsolved problem: **an interactive terminal app can't be treated as a shared, long-lived, addressable resource that several kinds of clients use safely at the same time.** Clients include a person in a terminal, a browser, an agent and a script.

Concretely, no single installable tool today lets you:

1. `atermon expose -- lazygit` and get a persistent session;
2. attach to it from a terminal, a browser and an agent at once, each with a correct screen state (including after reconnecting);
3. know **who is in control**, and hand control over explicitly;
4. send input that is **rejected if the sender's view is stale**, and see what happened to it: accepted, written, consumed by the app, reflected on screen;
5. wait on **evidence-backed** conditions instead of sleeps;
6. do all of this locally, or remotely over SSH or an authenticated WebSocket, through **one versioned protocol** with a conformance suite.

Atermon's contribution is points 2–6 as **a protocol plus a reference runtime**. It is not another PTY-to-MCP wrapper.

## 2. Who experiences this problem?

| who | pain today | evidence |
|---|---|---|
| **Agent harness builders** (coding agents, eval and RL environments) | Every team rebuilds PTY + emulator + wait, using different engines and different heuristics. Waits are flaky: npcterm-style "foreground is the shell" is wrong in 11 of 21 cases. | 15+ near-identical tools (S); E3 |
| **Agent users who want to watch or step in** | Agent sessions are opaque or read-only (agent-tty dashboard, headless-terminal `watch`). There's no handoff: a human taking over races the agent. | S: agent-tty, terminal-use (no arbitration) |
| **TUI test authors** | tui-test and termless solve testing well, but only inside a test runner. They don't share live sessions. | S |
| **People sharing a terminal remotely** (pairing, support, demos) | ttyd starts a new process per connection. tmate and Upterm need tmux and a relay. sshx replays raw bytes, which is wrong on reconnect (E6). | S + E6 |
| **Tool builders** (IDE panels, dashboards, bots) | No stable protocol to build on. tmux control mode is the closest, and it is tmux-specific. | prior-art.md |

## 3. How do existing implementations address it?

The full analysis is in `research/notes/competitor-analysis.md` and `prior-art.md`. They fall into three families:

- **Agent drivers** (agent-tty, terminal-control, terminal-use, headless-terminal, agent-tui, npcterm and others):
  - a PTY plus a headless emulator (increasingly libghostty-vt);
  - a CLI, MCP or JSONL API;
  - text/regex/idle waits and snapshots.

  The best of them:
  - terminal-control has capability negotiation, a mode-aware mouse encoder and an opt-in semantic socket;
  - agent-tty has an event log, a query responder and a `run` sentinel;
  - headless-terminal has composable waits.
- **Session keepers and sharers** (tmux, screen, zmx, shpool, tmate, Upterm, sshx, vibetunnel, ttyd):
  - the ones that store state (tmux, zmx, vibetunnel) serialize emulator state on reattach;
  - the ones that replay bytes (sshx, dtach) are wrong on reconnect.
- **Test frameworks** (tui-test, termless): an emulator behind a trait, a conformance suite, declared divergences between backends.

provide-uterm already has roles, leases and resume tokens, but inside a very large, unadopted platform on pyte.

## 4. Where do they remain inconvenient, incomplete or fragmented?

- **Single-client by design.** No agent driver arbitrates control; the attach features are read-only or "everyone types". (S)
- **Input is fire-and-forget.** No tool reports whether the app *read* the input. None rejects input based on a stale view. (S)
- **Readiness is a hidden heuristic.** Quiet timers and "foreground is the shell" come back as a boolean. E3 shows 10–13 of 21 correct for those. (S + E3)
- **Weak engines in places.** pyte in uterm (57/75 on real apps), xterm-headless in terminal-use (no encoders; serialize round-trip 63/75). (E2)
- **Reconnect correctness:** sshx-style byte tails reproduce the screen in only 3 of 18 cases at 1 KiB. (E6)
- **Fragmentation:** every tool has its own CLI or MCP surface. Nothing is versioned and implementation-independent apart from tmux control mode and terminal-control's driver protocol.
- **Deployment friction:** sharing a live agent session with a human through a browser today means tmux + ttyd + a reverse proxy + auth glue, or adopting a monolith.

## 5. What capabilities are technically achievable? (universally, without app cooperation)

| capability | how | evidence |
|---|---|---|
| exact screen state (grid, cursor, modes, alt screen, hyperlinks, OSC 133 marks) | libghostty-vt | E2: 75/75, 18/18 |
| correct reconnect / late join | VT snapshot at revision r, then the stream | E2 round-trip 75/75; E6 |
| a correct terminal environment for apps (query answers) | the engine's device responses, answered by the host only | E1: 10/26 apps query |
| mode-correct keys, mouse, paste, focus | libghostty encoders from the negotiated state | S: libghostty headers, terminal-control |
| revision-guarded input | compare the revision under the publish lock | E5: 0 wrong actions guarded vs 15/20 wrong naive at 250 ms think time |
| delivery evidence: accepted, written, consumed, observed | `write()`, `TIOCINQ` on a held slave fd, revision | E5 Part B |
| readiness **evidence** | `tcgetpgrp`, per-thread `/proc` syscall + fd, termios, quiet, OSC 133 | E3: H3 19/21 |
| multi-client with leases and per-client backpressure | host design (pty, uterm prior art) | S |
| cheap observation | text at a revision for agents; deflate for streams | E4 |

## 6. Which capabilities are fundamentally limited?

- **"The app is waiting for *my* input"** can't be known in general:
  - periodic redraws (htop);
  - nested multiplexers and ssh (opaque);
  - a worker thread computing while the main thread polls the tty.

  Only cooperative signals give certainty. (E3)
- **"The app performed the intended action"** (application-confirmed) needs cooperation: OSC 133 C/D for shells, or an app semantic channel. A screen change is correlation, not confirmation.
- **Consumption** is invisible for partial canonical-mode lines, and on Windows ConPTY. (E5 Part B; ConPTY by documentation)
- **Revision guards trade safety for liveness.** When the screen changes faster than the client's think time, guarded sends starve. (E5 Part A)
- **Semantic UI structure** (widgets, focus, roles) is not in the byte stream. Universal semantic understanding is a **non-goal**.
- **Unicode cluster width** has no consensus across terminals. The server engine must be authoritative. (E2b)
- **ConPTY output is a re-rendering** by conhost; byte-exact recording is impossible on Windows. (documentation; not tested in R0)
- **A PTY is not a sandbox.**

## 7. What architecture should we choose, and why?

**A standalone runtime that owns the PTY and embeds libghostty-vt on one actor thread, exposing a versioned, transport-independent protocol.** Backends such as tmux control mode and remote Atermon instances are adapters behind the same protocol. ADRs 0001–0006 have the details.

**Why not build on tmux?** It loses readiness and delivery evidence (tmux owns the PTY; E3 shows nested tmux is opaque), and its clients are all equal, with no leases.

**Why not fork an agent driver?** They are single-controller, their protocols are theirs, and the useful ideas (capability negotiation, encoders from state, composable waits) are small to re-implement.

**Why libghostty-vt?** It came first on fidelity, inspection, serialization, encoders and speed (`research/notes/backend-evaluation.md`), with a stable C ABI and a browser build. The costs are Zig 0.17 in the build, no thread safety, and the native snapshot format being unstable across versions.

**Why Rust?** portable-pty with ConPTY, tokio and rustls, bindgen to the C ABI, and the strongest prior art is Rust. Zig was considered and remains possible. This needs owner confirmation.

The original hypothesis ("Rust host + authoritative engine + transport-independent protocol") **survives**. Ghostty was chosen on measured evidence, not because it was mentioned. **WebRTC is demoted to optional.**

## 8. What should our protocol standardize?

1. **Session lifecycle:** create/expose, list, attach, detach, resize, signal, exit status (from `waitpid` only), close reasons.
2. **State model:** `revision`, `stream_offset`; snapshot formats (`text`, `cells`, `vt`, optionally `html`); subscriptions `{raw | cells | text} × {every | coalesced | on-demand}`; resync semantics.
3. **Typed input:** `text`, `key` (named keys plus modifiers, encoded by the host), `mouse` (cell coordinates; error if mouse reporting is off), `paste`, `signal`, `raw`. Each carries `op_id`, `lease_id` and an optional `expect_revision`.
4. **Operation lifecycle events:** `rejected | accepted | written | consumed | observed | confirmed`, each with a timestamp and its evidence source.
5. **Control:** leases (grant, expire, revoke, transfer), roles (observer, controller, owner).
6. **Waits:** composable `all`/`any` over screen predicates, revision, quiet, prompt mark, kernel evidence, op state and exit. Each reports its trigger and evidence.
7. **Evidence record:** a named set of readiness hints, never a single opaque boolean.
8. **Capabilities and versioning:** a `hello` exchange with `protocol_version` and `capabilities[]`; JSON Schema files; a conformance suite.
9. **Optional typed side channels:** OSC 133 marks, OSC 7 cwd, app semantic channels (terminal-control style), tmux control mode, recordings (asciicast).

It should **not** standardise app semantics, rendering, or AI-specific concepts.

## 9. What can we reuse?

| reuse | what | licence |
|---|---|---|
| libghostty-vt | engine, encoders, formatter | MIT |
| portable-pty | PTY spawn (Unix + ConPTY) | MIT |
| ghostty-web or xterm.js | browser renderer | MIT |
| tui-test shell-integration scripts | OSC 133/7 for 7 shells | MIT, with attribution |
| termless corpus (152 cases) + tui-test conformance ideas | engine conformance tests | MIT |
| tokio, rustls, tungstenite, serde | runtime plumbing | MIT/Apache |
| asciicast / ALiS | recording and live-stream interop | open formats |

**Design-only** (no code reuse):
- compoundingtech/pty: actor, backpressure and close contract (no licence);
- terminal-control: semantic socket, driver capability negotiation;
- Mosh SSP: state sync;
- tmux control mode;
- uterm: leases and roles.

## 10. What would make Atermon worth installing?

For each audience, compared against what they already have:

- **Agent builders:**
  - one binary;
  - the best engine (measured);
  - waits that say *why* they fired;
  - input that can't act on a stale screen and tells you whether the app read it;
  - a stable protocol with an MCP adapter included.

  This beats re-implementing it, and beats the 15 existing single-purpose tools on the dimensions E3, E5 and E6 measure.
- **Humans supervising agents:**
  - `atermon attach <session>` from any terminal or browser;
  - see exactly what the agent sees;
  - take control explicitly, and hand it back.

  Nobody offers this today without tmux plus glue.
- **Remote sharing:** a correct screen on reconnect, read-only by default, SSH-native access. That's ttyd/tmate/sshx convenience without their correctness or authentication gaps.
- **Builders:** a documented protocol and conformance suite, so their client or backend works with every Atermon-compatible runtime.

**What would *not* make it worth installing:** "PTY + MCP" alone. That is commoditised.

## 11. What should the first usable release contain? (v0.1)

**In scope:**
- **Platforms:** Linux and macOS.
- `atermon expose [--name] -- <cmd>`, `atermon attach <name>` (native terminal passthrough with lease handoff), `atermon ls`, `atermon kill`.
- libghostty-vt engine. The host answers queries. Default `TERM=xterm-256color`.
- **Protocol v0** over a Unix socket and stdio JSON lines:
  - hello and capabilities;
  - snapshot (text, cells, vt);
  - subscribe;
  - typed input with op lifecycle (accepted, written, consumed, observed);
  - `expect_revision`;
  - leases;
  - composable waits with evidence;
  - exit status.
- **Readiness evidence:** H3 with fd-to-pty resolution; OSC 133 integration scripts for bash, zsh and fish.
- **Bundled adapters:** an MCP adapter (thin), and an asciicast recording (opt-in, redacting while echo is off).
- **Tests:** compatibility suite layers L0–L5 run in CI against the 15-app set. Published results include the competitor baselines.

**Out of v0.1:**
- browser client and WebSocket (v0.2, loopback-only with token auth first);
- SSH remote (v0.2);
- Windows ConPTY (v0.3);
- tmux control-mode backend;
- WebRTC;
- graphics side channels.

## 12. What evidence supports these conclusions?

| conclusion | evidence |
|---|---|
| The agent-driver pattern is commoditised; shared control is open | source review of 8 competitors and about 15 adjacent tools (`competitor-analysis.md`, S) |
| libghostty-vt is the best engine | E2: 75 real-app checkpoints, 7 voters; E2b: 18 fixtures; round-trip; 64 MiB throughput |
| Queries must be answered by the host | E1 census; agent-tty `terminalQueryResponder.ts` (S) |
| Readiness must be evidence-based | E3: 21 scenarios, 4 heuristics, best 19/21; failure classes identified |
| Consumption is observable | E5 Part B: `TIOCINQ` drain (raw reader about 1 ms; busy app stays queued) |
| Revision guards help, and their limits | E5 Part A: at 250 ms think time, naive 5/20 correct vs guarded 20/20; 0 accepted-but-wrong across all guarded trials; starvation at 500 ms |
| Text at a revision is the right agent default | E4: 12.1k vs 94k tokens (raw) vs 14.8k (diff) |
| Reconnect needs snapshots | E6 tail-replay failures; E2 VT round-trip 75/75 |
| Competitor waits are fooled in ordinary use | E7: termctrl text wait matched the echoed command (12 ms); agent-tty idle wait returned 957 ms into a 3 s busy command |

**Explicit evidence gaps:**
- no ConPTY experiments;
- no live multi-observer or network-interruption test;
- no resize/reflow fixtures;
- E7 covered two competitors on three workflows;
- tui-test and headless-terminal were not exercised.

---

## Roadmap (proposed)

| phase | content | exit criterion |
|---|---|---|
| **R1: core spike** (2–4 weeks) | Rust host. libghostty C ABI binding. Actor engine. PTY lifecycle. Query answering. Revision + snapshot. Unix socket + stdio protocol v0 draft (JSON Schema). L0/L1 suite in CI. | 15-app set starts and renders identically to E2 traces; protocol v0 schema reviewed |
| **R2: interaction** | typed input with encoders; op lifecycle (TIOCINQ); leases; composable waits + evidence; OSC 133 scripts; `attach` passthrough with handoff; MCP adapter; L2–L5 suite with competitor baselines | v0.1 release criteria (§11) met |
| **R3: remote** | WebSocket (loopback + token, then TLS); browser client (ghostty-web); SSH attach; multi-observer + network-interruption suite (L6); security tests | v0.2 |
| **R4: platforms and backends** | ConPTY (Windows); tmux control-mode backend; region-scoped revision guards; endurance suite | v0.3 |
| later | Mosh-like UDP state sync; WebRTC; graphics side channel; more cooperative semantic adapters | demand-driven |

## Unresolved questions

1. ~~**Licensing of the protocol schema and SDKs.**~~ Resolved in R1: the spec and SDKs are Apache-2.0, and the runtime is AGPL-3.0-only.
2. **Language confirmation:** Rust vs Zig for the host (ADR 0006).
3. **Region-scoped revision guards:** the semantics and wire format for "reject only if region R changed", to counter the starvation E5 measured.
4. **Browser token bootstrap:** one-time URL fragment exchanged for an HttpOnly cookie, or reverse-proxy-only.
5. **Windows:** does libghostty-vt build and behave under ConPTY? What readiness evidence exists without `/proc`?
6. **Scrollback policy:** caps, memory and what late joiners receive for inline apps.
7. **Semantic channel:** adopt terminal-control's `TERMCTRL_SEMANTIC_SOCKET` shape (interop), or define an Atermon one? Talk to its authors.
8. **Naming and packaging:** the binary name clashes (headless-terminal's `ht`, for example) argue for checking `atermon` on crates.io, npm and Homebrew early.

## GO / NO-GO decisions (for owner approval)

| component | recommendation | basis |
|---|---|---|
| Standalone runtime owning the PTY (ADR 0001) | **GO** | E3/E5 need PTY ownership; competitor gaps |
| libghostty-vt via C ABI, pinned vt-1.0.x (ADR 0002) | **GO** | E2/E2b/bench |
| alacritty_terminal fallback behind an `Engine` boundary | **GO (boundary only)**; no second implementation until needed | YAGNI; keeps the swap cheap |
| Custom terminal emulator | **NO-GO** | brief + E2 |
| Build on tmux as the core | **NO-GO** (tmux as an optional backend later: **GO for R4**) | E3 opacity; no leases |
| Fork an existing agent driver | **NO-GO** | protocol ownership, single-controller design |
| Snapshot-plus-stream state sync with revisions (ADR 0003) | **GO** | E2, E4, E6 |
| Leases + revision-guarded input + op lifecycle (ADR 0004) | **GO** | E5; no competitor has it |
| Readiness as evidence, OSC 133 integration (ADR 0005) | **GO** | E3 |
| Unix socket + stdio protocol first (ADR 0006) | **GO** | local-first |
| WebSocket + browser client | **GO for v0.2** (loopback + token auth first) | demand; security model |
| SSH remote | **GO for v0.2** | reuses existing authentication |
| WebRTC | **NO-GO for v0.x** (revisit on demand) | adds infrastructure, no semantics |
| Mosh-style UDP transport | **NO-GO for v0.x** | state-sync design keeps it possible |
| MCP | **GO as a thin adapter only** | table stakes, not the core API |
| LLM or semantic inference in the core | **NO-GO** | brief; E3 shows evidence plus cooperation is the honest path |
| Rust as the host language | **GO, pending owner confirmation** | ADR 0006 |
| Windows ConPTY | **GO for R4**, after research | untested in R0 |
