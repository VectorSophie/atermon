# ADR 0006: Transports, protocol encoding and implementation language

**Status:** accepted (R0 approved by the owner; R1 deviations in ADR 0007).

## Transports (see `research/notes/protocol-research.md`)

| order | transport | notes |
|---|---|---|
| v1 | Unix domain socket + stdio JSON lines | same message schema on both |
| v1 | WebSocket (loopback by default) | binary output frames, JSON control, permessage-deflate; auth required beyond loopback |
| v1 | SSH (`ssh host atermon attach …`) | the stdio protocol over an SSH channel; reuses SSH identities |
| R1 | Windows named pipe | with ConPTY |
| later, optional | WebRTC data channel; Mosh-like UDP state sync | the state-sync design (ADR 0003) keeps the door open |

**Encoding:**
- Control messages are JSON, versioned by a `hello` exchange with `protocol_version` and `capabilities`.
- Bulk output is length-prefixed binary.
- JSON Schema files are published.
- A black-box conformance suite runs against any implementation.

## Language: Rust (proposed)

- **For Rust:**
  - portable-pty (ConPTY plus Unix);
  - tokio and rustls for transports;
  - bindgen for the libghostty C ABI;
  - the strongest prior art is Rust (terminal-control, tui-test, compoundingtech/pty);
  - single static binary;
  - the owner and contributors can read the competitor code that matters.
- **Zig** (as zmx does): native to libghostty, but a thinner ecosystem for WebSocket, TLS, SSH and Windows. Revisit only if the C ABI binding becomes painful.
- **TypeScript/Node** (agent-tty, terminal-use): fast to start, but a Node runtime for a daemon and weaker PTY and process control. Fine for the browser client and the JS SDK.
- **Go** (headless-terminal): good for networking, but cgo makes static linking of the Zig library and cross-compilation harder.
