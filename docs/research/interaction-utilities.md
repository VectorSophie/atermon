# Interaction utilities (R3)

Where each utility lives, and why. Protocol = `spec/protocol.md` (every client gets it, enforced by the
host atomically with the session state). SDK = `sdk/python/atermon.py` (composition of protocol calls).
MCP = `integrations/mcp/atermon_mcp.py`.

| utility | where | notes |
|---|---|---|
| observe (text, elements, refs, spans, history, render) | protocol `observe` | one implementation (`view.rs`) for CLI, SDK, MCP, browser |
| find (text, regex, highlighted) | protocol `find` | returns refs that survive the next `observe` |
| inspect an element | `observe` element fields + `spans` | no separate call: the element carries bounds, bg, evidence, key, checked, uri |
| region | `{row, col, text, width}` targets; `observe` rows | a region *parameter* to crop observations was not needed at 100x30 (views are 100–1300 tokens) |
| diff | protocol `observe {since_last}` | per connection, against your own last observation; says its base revision |
| click | protocol `mouse {action: click, target}` | press+release in one write; `unsupported` when the app has no mouse mode |
| scroll | protocol `mouse` wheel buttons (R1) | unchanged |
| press / type / paste | protocol `input {keys/text/paste, target}` | target checked in the same step as the write |
| interact / batch | SDK `act()`, MCP `terminal_act` | steps run in order and **stop at the first failure**; not atomic (a terminal has no rollback) |
| assert | targets, and `wait` | an assertion that must hold *at the moment of acting* is a target; one that must become true is a `wait` |
| wait | protocol `wait` (R1), now across soft-wrapped lines | |
| history | protocol `observe {history: N}` | |
| screenshot | browser client + Playwright (R2) | no host-side image rendering; text is the agent format |
| record | not built | recording conflicts with "no secrets by default"; would need opt-in and redaction of `hidden_input` periods |

## Refs and locators

- `@N` refs are per connection and per session, bound to (revision, kind, bounds, text, bg). An element
  that is unchanged between observations keeps its number, so an agent's plan stays valid across refreshes.
- Acting on a ref re-checks its cells at action time. If they changed: `stale`, with `found` (what is
  there now) and `text_now_at` (where the old text went). The host never retargets on its own; the agent
  decides (tested: a moved selection, a different connection's ref, a style-only change).
- Live locators `{find, nth?}` resolve at action time and refuse to guess: zero matches is `not_found`,
  several without `nth` is `ambiguous` with every match listed (tested with duplicate items).
- Resize: refs whose cells moved fail as stale; `since_last` after a resize returns a full observation.
- Reconnect: refs do not survive a connection; observe again (by design, matching agent-browser and
  chrome-devtools-mcp).

## Region-scoped guards: the htop problem

R1's `expect_revision` rejects input when *anything* changed. On htop or btop something always changes, so
revision guards starve (R0 E5). A target guards only its own cells: "press enter only if row 15 still
reads `730 root` with the highlight colour". `tests/agent.py t_region_guard_under_redraw` runs a ticking
app where `expect_revision` fails and a ref guard succeeds.

## Not built, and why

- **Batch atomicity**: impossible: the app reads input as it arrives.
- **Self-healing locators**: would silently promote a guess to an action.
- **Semantic "find the OK button"**: would need inference beyond the evidence we have; `find` + elements
  cover it deterministically, and the agent supplies the judgement.
- **Pipe execution**: not a terminal problem (see terminal-semantics.md).
