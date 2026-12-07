# ADR 0003: State synchronisation by revision (snapshot, then stream), not by byte replay

**Status:** accepted (R0 approved by the owner; R1 deviations in ADR 0007).

## Context

- **E6:** replaying the last 1 KiB of output into a fresh engine reproduced the screen for only 3 of 18 traces; a 16 KiB tail did so for 2 of 3. Byte-tail replay (sshx, dtach-style) is wrong after any cut.
- **E2:** ghostty's VT formatter round-trips 75/75 checkpoints.
- **E4:**
  - agents need rendered text: 12k tokens over 75 checkpoints, against 94k for raw bytes;
  - line diffs don't beat full screens for agents (14.8k vs 12.1k tokens);
  - live viewers gain more from deflate than from diffing.
- **Prior art:** zmx, vibetunnel and ht use a VT snapshot plus the stream; Mosh synchronises state and skips intermediate frames.

## Decision

1. The session state has a monotonically increasing **revision** that bumps on each visible change (grid, cursor, modes). It also has a raw **stream offset**.
2. **Attach or reconnect** sends `snapshot(revision r, offset o)` followed by everything after `o`:
   - for renderer clients: a VT-formatted snapshot followed by raw output;
   - for state clients: cells or text.
3. **Subscriptions** are `{raw | cells | text} × {every | coalesced ≤ N Hz | on demand}`. A slow client is coalesced to the latest revision (it skips frames). It is never allowed to stall the session or other clients. A raw-subscribed client that overflows its bounded queue is resynced with a snapshot.
4. **Agents default to** text at a revision, on demand. Diffs are opt-in.
5. Revisions are respected at synchronized-update boundaries (mode 2026): no snapshot is published mid-update unless a timeout fires.
