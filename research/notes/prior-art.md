# Prior art

The tools below predate the agent-terminal wave, or sit beside it, and they settle most design questions. Commits are listed in `research/revisions.md`. Evidence levels (A/S/T) are defined in `competitor-analysis.md`.

## Multiplexers and session keepers

| tool | state on reattach | multi-client | structured access | notes |
|---|---|---|---|---|
| tmux (528c95d, ISC) | full: tmux owns an emulator per pane | yes, all clients equal | **control mode** `-CC`: `%output`, `%layout-change`, `%window-add`, `%pause`/`%continue` per pane, `%extended-output` with age (S: `control.c`, `control-notify.c`) | Per-pane flow control already exists. It re-encodes output for its own outer terminal, so the inner app's bytes are not preserved. |
| GNU Screen (GPL-3.0) | full | yes (multiuser ACLs) | none comparable | Licence and age make it reference-only. |
| zmx (c272cae, MIT) | VT-serialized libghostty state (S: `loop.zig serializeTerminalState`) | yes | none | "You might not need tmux." Same snapshot-plus-stream pattern as Atermon. |
| shpool (80e21b9, Apache-2.0) | redraw via a vt100 crate fork | single | none | Keeps native scrollback. |
| dtach / abduco | none: raw passthrough | yes | none | Shows the failure mode: a reattach gets a broken screen until the app redraws. E6 quantifies this. |

**Lesson:** hosting an emulator server-side and serializing it for reattach is the established, proven approach. tmux control mode is the closest thing to a structured protocol. It is pane-oriented, text-escaped and tmux-specific.

## Remote and shared terminals

| tool | transport | server state | sharing / auth | notes |
|---|---|---|---|---|
| Mosh (decd9b7, GPL-3.0) | UDP **SSP** (State Synchronization Protocol) | full emulator on **both** ends; `Complete::diff_from()` sends minimal VT to move the client from its acknowledged state to the current one (S: `statesync/completeterminal.h`) | SSH bootstrap; AES-OCB | Synchronises **states, not streams**: intermediate frames may be skipped. Predictive local echo. This is the model for lossy, slow and agent observers. |
| tmate (333c141, ISC) | SSH to a relay | tmux fork | read-only and read-write SSH URLs; tokens in the URL | Easy sharing, but the session URL is the credential. |
| Upterm (36549e3, Apache-2.0) | reverse SSH tunnel to a relay | none (host-side multiplexing) | `--authorized-keys`, `--github-user` and similar allow-lists | Better authentication model: the host pins identities. |
| sshx (3604e8e, MIT) | gRPC, end-to-end encrypted (Argon2 + AES) | **raw byte tail**, no emulator | room key in the URL fragment; optional write password | A reconnect replays the tail. E6: a 1 KiB tail reproduces the screen for only 3 of 18 traces, and a 16 KiB tail for 2 of 3. |
| vibetunnel (f78324f, MIT) | WS v3 binary frames multiplexed on one `/ws` | **server-side ghostty → SNAPSHOT_VT frames** plus a raw stream | basic auth or keychain; Tailscale/ngrok for remote | Converged on zmx/ht's approach. |
| ttyd (MIT) | WS | none; a new process per connection | basic auth, `-W` for writable | Baseline. |

**Lesson:** two families exist:

- **stream replicators** (ttyd, sshx, dtach): cheap, and broken on reconnect;
- **state synchronisers** (Mosh, tmux, zmx, vibetunnel, ht): need an emulator on the server.

Atermon must be a state synchroniser. Mosh's "diff from the client's acknowledged state" is the right model for slow observers, as opposed to unbounded queues (E4/E6).

## Automation lineage

- **expect / pexpect / pyte**: regex over a byte stream, plus a minimal emulator. pyte fails 7 of the 18 spec fixtures in E2b and has no alternate screen.
- **asciinema** (asciicast v2/v3) and **ALiS**: recording and live-stream formats. Worth emitting for interoperability; not a control protocol.
- **ht (andyk)** in 2024 started the "headless terminal with JSON API" pattern. The 2026 wave (agent-tty, terminal-control and others) re-implements it with libghostty.

## Testing and conformance

- **vttest** (VT100–VT520 menus) and **esctest** (GPL, xterm-oriented, automated): useful as **external** oracles. GPL suites must not be vendored into an AGPL-3.0-only repo without checking compatibility. GPL-3.0 is compatible with AGPL-3.0; GPL-2.0-only is not. termless notes that it never vendored them.
- **termless** (3ace861, MIT): 12 backends, a 152-case corpus (128 from libvterm, 24 from ghostty), and a `known-gaps.json` ratchet. **terminfo.dev**, by the same author, publishes a capability matrix. Atermon's suite should consume termless cases rather than rewrite them.
- **tui-test** conformance suite plus `Divergence` enum: see `competitor-analysis.md`.

## Protocol precedents for cooperative semantics

- **OSC 133** (FinalTerm, iTerm2, VS Code, ghostty, WezTerm) prompt/command/output marks. This is the cheapest high-value cooperative signal. libghostty exposes `CURSOR_AT_PROMPT`.
- **OSC 7** cwd; **OSC 8** hyperlinks; **OSC 52** clipboard (a security-sensitive write path).
- **neovim RPC**, **tmux control mode** and the **terminal-control semantic socket**: app-specific structured channels. Atermon should **carry** such channels as optional, typed side-channels, not invent per-app semantics.
