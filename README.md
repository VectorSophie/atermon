<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/svg/stacked-dark.svg">
  <img alt="Atermon" src="assets/brand/svg/stacked-light.svg" width="300">
</picture>

# Atermon

*ἀτέρμων · Without boundaries.*

Any terminal. Any client. Anywhere.

Atermon is an open runtime and protocol that makes existing interactive terminal applications accessible to humans, browsers, agents and other software, without modifying the applications.

**Status:** R2: installable, shareable runtime for Linux (macOS builds in CI, not yet run; Windows as a client). Protocol `atermon/0` is a draft that may still change. Research: `docs/R0_REPORT.md`; decisions: `docs/decisions/`.

## Install

```sh
curl -fsSL https://github.com/VectorSophie/atermon/releases/latest/download/install.sh | sh
```

One static binary (Linux x86_64/aarch64, macOS), checksum-verified. No toolchain needed. Building from
source and other options: [docs/guide.md](docs/guide.md#install).

## Try it

```sh
atermon run -- htop             # launch once; Ctrl-] detaches, htop keeps running
atermon attach htop             # come back from any terminal
atermon share htop              # view-only browser link to htop only (--write to let them type)
atermon web                     # full-access browser client on 127.0.0.1 (treat the link like an SSH key)
atermon --remote ssh://me@server attach htop   # the same, on another machine, over SSH
```

From code (Python SDK, stdlib only; `pip install "git+https://github.com/VectorSophie/atermon#subdirectory=sdk/python"`):

```python
import atermon
c = atermon.connect()                 # or connect(ssh="me@server"), or connect(url=<share link>)
s = c.create(["python3", "-q"])
c.wait(s, text=">>>")
rev = c.snapshot(s)["revision"]
c.input(s, text="6*7\r", expect_revision=rev)   # rejected with "stale" if the screen changed
c.wait(s, regex=r"(?m)^42$")
```

The [guide](docs/guide.md) covers scripting, sharing, remote access (SSH, `tailscale serve`) and limits.

## What it provides

- **Host:** one per-user daemon (auto-started) keeps sessions alive. libghostty-vt is the authoritative engine; alacritty_terminal is the fallback.
- **Protocol (`spec/protocol.md`):** sessions, text/VT snapshots at a revision, named keys encoded for the app's current mode, paste, mouse, revision-guarded input, waits, and events. It runs over a local socket, WebSocket, or any byte pipe (`atermon bridge`, used over SSH).
- **Clients:** CLI (`atermon`), browser (xterm.js, works on phones), Rust client (`atermon-protocol`), Python SDK (`sdk/python`).
- **Shared sessions:** many clients at once, an input-control lease that can be handed over, and gap-free attach and reconnect from snapshots.
- **Access control:**
  - the local socket is restricted to your uid;
  - share links are limited to one session, view-only by default, can expire, and are revocable;
  - the web server binds loopback only, needs a token, and checks Host/Origin;
  - resource limits cap sessions, clients, waits and message size.
- **Isolation:** none. A session runs with your privileges; a PTY is not a sandbox.

Tests: `tests/integration.py` (protocol), `tests/compat.py` (44 real-app interactions), `tests/browser.mjs` (real Chromium), `tests/soak.py`, `tests/flood.py`. `dev/full-suite.sh` runs everything on both engines. Results: `research/results/r2/`.

## Branding

See `assets/brand/README.md` for SVG masters, transparent PNG exports, app icons, social previews and color variants.

## License

- Runtime (`crates/atermon`, including the browser client): `AGPL-3.0-only`, see `LICENSE`.
- Protocol specification (`spec/`), protocol crate (`crates/atermon-protocol`) and SDKs (`sdk/`): `Apache-2.0`, see `LICENSE-APACHE`.
- Vendored xterm.js: MIT, see `crates/atermon/web/vendor/LICENSE`.
- Release binaries also contain libghostty-vt (MIT) and the components listed in their `THIRD_PARTY_LICENSES.txt`.
