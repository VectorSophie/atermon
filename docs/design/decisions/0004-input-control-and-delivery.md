# ADR 0004: Control leases, revision-guarded input, and delivery evidence

**Status:** accepted (R0 approved by the owner; R1 deviations in ADR 0007).

## Context

- No surveyed tool except provide-uterm arbitrates control. terminal-use and ttyd let everyone type at once.
- E5 Part A measured stale-screen actions and the effect of a revision guard (see `research/notes/findings.md`).
- E5 Part B showed that `TIOCINQ` on a held slave fd distinguishes "app read it" (about 1 ms) from "app busy, still queued". It does not see partial canonical lines.

## Decision

- **Leases:** at most one controller per session. A lease is granted by the owner (or the first client, by policy), expires, and can be revoked. Every transfer is broadcast to all clients.
- **Input operations** carry `lease_id`, an optional `expect_revision` and an `op_id`. The host checks the revision under the same lock that publishes screen updates. If it doesn't match, the operation is `rejected(stale, current_revision)`.
- **Operation lifecycle** events are reported per `op_id`, each with timestamps:
  - `accepted` → `written` → `consumed` (TIOCINQ drain on POSIX) → `observed` (first revision after consumption) → `confirmed` (only from cooperative signals: OSC 133, an app semantic channel).

  Missing steps are reported as missing, never inferred.
- **Input kinds:**
  - `text` (bracketed when 2004 is set);
  - `key` (encoded from the terminal's negotiated keyboard mode);
  - `mouse` (encoded from the negotiated mouse mode; **error** if the app has not enabled mouse reporting);
  - `paste`;
  - `signal` (kill(2) to the foreground pgrp, distinct from writing `^C`);
  - `resize`;
  - `raw` (escape hatch, flagged in the audit log).

## Consequences

- The host keeps a slave fd open per session (to measure consumption). That fd must never be passed to the child.
- A guarded send can **starve** when the screen changes faster than the client's think time (E5). Clients need a fallback: an unguarded send after N rejections, or a region-scoped guard ("only reject if rows 0–5 changed"). Region guards are an R1 design item.
