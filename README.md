<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="300">
</picture>

# Atermon

*ἀτέρμων · Without boundaries.*

Any terminal. Any client. Anywhere.

Atermon is an open runtime and protocol that makes existing interactive terminal applications accessible to humans, browsers, agents and other software, without modifying the applications.

**Status:** R1, a minimal working runtime (Linux), with protocol `atermon/0`, a draft that may still change. Research findings: `docs/R0_REPORT.md`.

## Try it

```sh
cargo build --release            # needs Zig 0.17 for libghostty-vt (or: --no-default-features --features alacritty)
atermon run -n notes -- vim notes.txt     # launch once; Ctrl-] detaches, the app keeps running
atermon attach notes                       # come back from any terminal
atermon show notes                         # the screen as text
atermon send notes --text 'ihello' && atermon send notes esc
atermon wait notes --text hello
atermon web                                # browser client on 127.0.0.1, prints a URL with a token
```

From code (Python SDK, stdlib only):

```python
import atermon
c = atermon.connect()
s = c.create(["python3", "-q"])
c.wait(s, text=">>>")
rev = c.snapshot(s)["revision"]
c.input(s, text="6*7\r", expect_revision=rev)   # rejected with "stale" if the screen changed
c.wait(s, regex=r"(?m)^42$")
```

## What R1 provides

- **Host:** one per-user daemon (auto-started) keeps sessions alive. libghostty-vt is the authoritative engine; alacritty_terminal is the fallback.
- **Protocol (`spec/protocol.md`):** sessions, text/VT snapshots at a revision, named keys encoded for the app's current mode, paste, mouse, revision-guarded input, waits, and events. It runs over a local socket and over WebSocket.
- **Clients:** CLI (`atermon`), browser (xterm.js), Rust client (`atermon-protocol`), Python SDK (`sdk/python`).
- **Shared sessions:** many clients at once, an optional input-control lease that can be handed over, and gap-free attach and reconnect from snapshots.
- **Secure defaults:**
  - the local socket is restricted to your uid;
  - the web server binds loopback only and needs a token, with Host/Origin checks.
- **Isolation:** none. A session runs with your privileges.

Tests: `tests/integration.py` (protocol behaviour) and `tests/compat.py` (real apps). Results are in `research/results/r1-*`.

## Branding

See `assets/brand/README.md` for SVG masters, transparent PNG exports, app icons, social previews and color variants.

## License

- Runtime (`crates/atermon`, including the browser client): `AGPL-3.0-only`, see `LICENSE`.
- Protocol specification (`spec/`), protocol crate (`crates/atermon-protocol`) and SDKs (`sdk/`): `Apache-2.0`, see `LICENSE-APACHE`.
- Vendored xterm.js: MIT, see `crates/atermon/web/vendor/LICENSE`.
