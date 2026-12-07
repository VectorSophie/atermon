# ADR 0008: R2 — usable, installable, shareable

**Status:** accepted for R2 (implementation decisions; revisit at R3).

## Context

The owner approved R1 and asked R2 to make Atermon accessible, reliable and easy to install, without
adding architecture. The success test: another developer installs it, launches their app, and uses it
from another device or program without knowing the internals.

R1 left gaps:
- the browser client was never run in a real browser;
- the licence statements disagreed with each other;
- the network token gave access to everything;
- no binaries were built;
- there were no remote-access paths beyond `ssh -L`.

## Decisions

1. **Authorization is a scope on the connection, not a new subsystem.**
   - `hello` returns `scope {session, write, admin}`, and every method checks it in the one place
     (`Conn::session`/`Conn::admin`) that already resolved sessions.
   - Share tokens (`share.create`) bind one session, view or write, with an optional TTL, and are
     revocable.
   - Revocation closes live connections through a `watch` channel.
   - Out-of-scope sessions answer `not_found`, so a share cannot even learn that other sessions exist.
   - Rejected: per-user accounts, role systems, and capability tokens with caveats. All are more
     mechanism than "share this one app" needs.

2. **Remote access reuses SSH; no new network stack.**
   - `atermon bridge` relays stdio to the local socket. `--remote ssh://host` and the SDKs' `ssh=` run
     `ssh -T host atermon bridge`.
   - Authentication, encryption, host keys and jump hosts all come from SSH, and the daemon gains no
     listener.
   - For browsers: loopback plus `ssh -L`, or `tailscale serve` in front of the loopback listener
     (`--allow-host` and `--public-url`, so the Host/Origin checks still apply).
   - Plain HTTP on a LAN stays behind `--allow-remote`.

3. **WebRTC: still no-go (unchanged from R0).**
   - It needs a signalling service and, behind symmetric NATs, a TURN relay: infrastructure we would
     have to run or depend on, against the local-first principle.
   - The cases it would serve (a device behind NAT, no inbound port) are covered by SSH (outbound only)
     and Tailscale (NAT traversal, TLS, identity), which users already run.
   - Revisit if someone needs browser-to-host access with neither SSH nor a tailnet.

4. **Resource limits are counters with environment overrides.**
   - Limits: sessions, network clients, pending waits per connection, and line or message size.
   - New error code `limit` (an addition within `atermon/0`).

5. **Browser client stays one file over the same protocol.**
   - It reads `scope`: view-only badge, no session picker for shares, revocation messaging.
   - Phones: the font fits the app's width, plus a key bar (Esc, Tab, sticky Ctrl/Alt, arrows) shown
     only on coarse pointers.
   - Tested in headless Chromium (Playwright, desktop plus an iPhone 13 profile) on both engines, and
     in Edge on Windows through an SSH tunnel.

6. **Distribution: static binaries from CI, nothing else to install.**
   - Linux: musl static-pie for x86_64 and aarch64. The aarch64 build is cross-compiled with
     `rust-lld`; no cross toolchain needed.
   - macOS: aarch64 and x86_64, built on a macOS runner.
   - Releases are created as **drafts** for a maintainer to publish. `install.sh` verifies SHA-256.
   - Tarballs include `THIRD_PARTY_LICENSES.txt`: cargo-about for crates, plus a hand-kept list for
     libghostty-vt and its embedded simdutf, highway and uucode, xterm.js and musl.
   - Builds are reproducible within one toolchain image (bit-identical across target dirs);
     `--remap-path-prefix` removes host paths.
   - Not done: distro packages, Homebrew, crates.io publishing. Add them when users ask; the tarball is
     what those would wrap.

7. **Windows: client platform for now.** See `research/notes/platforms.md`. Porting the daemon is five
   contained `cfg` modules (pipe listener, detach, signals, console raw mode, inspect), with no protocol
   change. ConPTY fidelity is the open risk.

8. **Licensing resolved.**
   - Runtime, including the browser client: AGPL-3.0-only.
   - `spec/`, `atermon-protocol` and the SDKs: Apache-2.0.
   - `spec/protocol.md`, `licensing.md` and the R0 report now say the same.

## Consequences

- The full-access web token is still a shell, by design (the browser can launch apps). The guide and
  CLI say so, and steer sharing to `share`.
- `atermon-protocol`'s client now uses a reader thread and works over any byte stream (socket, SSH,
  pipes). This is what lets the Rust client compile on Windows.
- The alacritty snapshot no longer pads rows with spaces. This was found by the browser tests:
  renderers kept literal blanks that copy/paste would carry.
