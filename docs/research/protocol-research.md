# Protocol research

**Scope:** how clients talk to an Atermon session, both locally and remotely, and what the protocol must carry.

**Evidence:**
- E4 (observation cost)
- E5 (revision-aware input and delivery states)
- E6 (resync)
- source reading of ttyd, sshx, vibetunnel, tmux control mode, Mosh SSP, terminal-control and compoundingtech/pty

## 1. What goes over the wire

### Observation (E4, 26 real traces, 286 PTY chunks, 75 agent checkpoints; results in `research/results/e4-e6/`)

**Live observer** (every PTY chunk becomes a frame), total bytes for all traces:

| encoding | bytes | with per-connection deflate (context takeover) |
|---|---|---|
| raw PTY stream | 177,882 | 22,639 |
| full text snapshot per frame | 185,836 | **14,101** |
| changed rows + cursor per frame (JSON) | 75,051 | 16,757 |

**Agent observing at checkpoints**, tokens (o200k_base) summed over 75 observations:

| what the agent receives | total | median | p90 |
|---|---|---|---|
| rendered screen text | **12,082** | 76 | 456 |
| unified diff vs the previous observation | 14,808 | 104 | 603 |
| raw bytes since the previous observation | 93,993 | 179 | 2,260 |
| raw bytes with ANSI stripped | 14,786 | 48 | 457 |

**Conclusions:**
1. **Agents should get rendered state, never raw bytes.** Raw output is 7.8× more tokens, and ANSI stripping is *wrong*: cursor-addressed redraws come out as garbled text.
2. **Diffs don't pay off for agents.** A line diff costs more than the whole screen (an 80×24 screen is small, and diff syntax adds overhead). Offer a diff as an option for large or scrolling screens; default to the full screen plus a revision number.
3. **For live viewers, compression is the bigger lever.** Deflate with context takeover cuts every encoding by 4.5–13×. After compression, the three encodings are within 1.6× of each other.
   - Raw plus compression is the cheapest way to keep **full fidelity** (colours, attributes) for a renderer.
   - Text frames lose attributes.
   - Cell-diff frames with attributes are the next step to measure in R1.

### Resync (E6): replay the last K bytes into a fresh engine and compare with the true final screen

| tail kept | traces where the tail was shorter than the stream | screen correct |
|---|---|---|
| 1 KiB | 18 | 3 (btop, lazygit, tmux, which redraw everything often) |
| 4 KiB | 8 | 2 |
| 16 KiB | 3 | 2 |

A byte tail is wrong in most cases: sshx's model fails here. **Resync must send a state snapshot** (ghostty VT formatter output, which round-tripped 75/75 in E2) followed by the live stream from that point. That is the zmx/vibetunnel/ht pattern, and it is the same idea as Mosh's state synchronisation.

## 2. Session model the protocol encodes

```
session
 ├─ revision r      monotonically increasing; bumps on each emulator state change that alters the visible grid, cursor or modes
 ├─ stream offset o bytes of PTY output processed so far (the raw log offset)
 ├─ controller      at most one client holds the input lease (or none); others observe
 └─ clients         each with a subscription: {state | text | raw} × {every frame | coalesced ≤ N Hz | on demand}
```

### Operation states for input (E5)

| state | meaning | how it's observed | E5 result |
|---|---|---|---|
| `rejected` | `expect_revision` ≠ current revision, or no lease | host-side check under the same lock as screen updates | see §3 |
| `accepted` | host took it; ordering fixed | — | — |
| `written` | bytes are in the PTY master | `write()` returned | — |
| `consumed` | the app `read()` the bytes | `TIOCINQ` on a held slave fd returns to 0 | reading app: about 1 ms; busy app: stays queued; **partial canonical line: never visible** |
| `observed` | the screen revision moved after consumption | revision counter | — |
| `confirmed` | the app acknowledged it semantically | OSC 133 C/D, or an app semantic channel | cooperative only |

Each step is reported as **evidence, with a timestamp**. "Not consumed after T" is useful: the app is busy, or a canonical line is incomplete.

### Revision-aware input

`send(keys, expect_revision=r)`: the host rejects the send if the visible state changed since the client observed revision `r`. This is an optimistic-concurrency check, the same idea as an HTTP `If-Match`. It protects against acting on a stale screen. E5 Part A measures how much it helps and what remains (see §3).

### Waits

Waits are composable conditions, AND/OR, each reporting the trigger that fired:
- `text`/`regex` on screen or region;
- `revision > r`;
- `quiet ≥ ms`;
- `prompt` (OSC 133);
- `blocked_on_tty` (kernel hint);
- `consumed(op)`;
- `exit`.

This follows headless-terminal and terminal-control. A timeout returns the last evidence, not just an error.

## 3. Revision guard results (E5 Part A)

| think time | naive: correct (accepted but wrong) | guarded: correct | guarded rejections (total) | median latency naive / guarded |
|---|---|---|---|---|
| 0 ms | 20/20 (0) | 20/20 | 0 | 0.02 / 0.02 s |
| 20 ms | 19/20 (1) | 20/20 | 0 | 0.04 / 0.04 s |
| 100 ms | 15/20 (5) | 20/20 | 5 | 0.12 / 0.12 s |
| 250 ms | **5/20 (15)** | **20/20** | 47 | 0.27 / 0.77 s |
| 500 ms | 2/20 (18) | **0/20: starved** (10 rejections each, then gave up) | 200 | 0.52 / 7.0 s |

**Reading:**
- Naive sends act on a stale screen in proportion to think time divided by the change interval.
- The guard removed **every** wrong action: 0 accepted-but-wrong across all 100 guarded trials.
- The cost is retries and latency. Once think time exceeds the change interval, a whole-screen guard **can never succeed**.

**Design consequence (ADR 0004):**
- surface `stale` explicitly;
- let clients choose a policy;
- add **region-scoped guards** (reject only if the rows the action depends on changed).

**My error:** the first run observed at a fixed phase right after start, so no reorder could land inside the think window, and the two modes looked identical. I fixed it with a random observation phase.

**Residual risk not measured:** output the app has produced but the host hasn't read yet is invisible to the guard. The window is the PTY read latency, well under 1 ms here.

## 4. Transport

| option | fit | decision |
|---|---|---|
| **Unix domain socket** (mode 0600 in a per-user 0700 dir) | local CLI, SDKs, agents | **v1 primary.** Peer credentials via `SO_PEERCRED`. |
| **stdio JSON lines** (`atermon driver`) | agent harnesses, MCP | **v1.** Same messages as the socket. |
| Windows named pipe | Windows local | R1, with ConPTY. |
| **WebSocket** (RFC 6455) + permessage-deflate (RFC 7692) | browser clients, remote via a reverse proxy | **v1 for browser.** Binary frames for output, JSON for control (vibetunnel and ttyd use similar layouts). Requires auth (see security model). Never bind 0.0.0.0 by default. |
| **SSH** (subsystem or `ssh host atermon attach`) | remote humans and agents with existing keys | **v1 remote story.** Reuses SSH auth and encryption: the stdio protocol over an SSH channel. Upterm and tmate show the demand. |
| Mosh-style UDP state sync | lossy mobile links | Not v1. The protocol's "snapshot at revision r, then deltas" makes a later SSP-like transport possible. |
| **WebRTC** data channels | NAT traversal, peer-to-peer browser | **Optional, post-v1.** Needs signalling, STUN/TURN infrastructure and a security review. It adds no protocol semantics. |
| gRPC (sshx) | — | No: adds a toolchain and gains nothing over WS plus JSON/binary frames. |

**Framing:** reuse a single message schema across transports: JSON for control, length-prefixed binary for bulk output. Version it with a `hello` exchange that negotiates `protocol_version` and `capabilities[]`, as terminal-control does. Publish JSON Schema files, and a conformance suite in the style of compoundingtech/pty's `pty-conformance`.

## 5. Interop outputs (cheap, high value)

- asciicast v2/v3 recording of the raw log.
- ALiS live stream (asciinema-player).
- An MCP server as a thin adapter over the driver protocol: every competitor has one, so it is table stakes, but it must not be the core API.
- tmux control-mode ingestion, so a nested tmux can be exposed per pane (R2+).

## 6. Flow control and backpressure

- **PTY to host:** always read, because the emulator must see every byte. Backpressure from the app happens only via the kernel, if the host stalls.
- **Host to clients:**
  - Each client has a bounded queue.
  - A state-subscribed client that falls behind gets **coalesced** to the latest revision. Like Mosh, it skips intermediate frames.
  - A raw-subscribed client that overflows the cap is resynced with a snapshot (or disconnected, as in compoundingtech/pty's `ClientTooSlow`). **One slow client never stalls the session.**
- **Clients to host:**
  - an input budget per session (pty: 1 MiB, shared, blocking);
  - large pastes are chunked and report `consumed` progress.
