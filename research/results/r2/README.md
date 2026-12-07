# R2 results (2026-12-04)

Lab: `LAB`, image `atermon-dev:r2` (`dev/Dockerfile.r2`). Command: `dev/b.sh sh dev/full-suite.sh OUT`.
The binary was built once with both engines (`--features atermon/alacritty`), and `ATERMON_ENGINE` picks
the engine at runtime. Versions: `research/revisions.md` (R2 section).

## Tested (here, with these files as output)

| suite | ghostty | alacritty | files |
|---|---|---|---|
| fmt, clippy `-D warnings`, unit tests | ok | ok | — |
| integration (protocol, shares, bridge, limits, …) | 13/13 | 13/13 | `integration-*.txt` |
| compat: real-app interactions | 44/44 | 44/44 | `compat-*.{txt,json}` |
| compat: exact reconnect (text, cursor, modes) | 40/40 | 40/40 | same |
| compat: replayed VT byte-identical incl. colours/attributes (new) | 40/40 | 40/40 | same |
| browser: headless Chromium, desktop + iPhone 13 profile | 8/8 | 8/8 | `browser-*.txt`, `screenshots-*/` |
| flood `seq 300000` | 0.14 s, 14.4 MB/s | 0.14 s, 14.1 MB/s | `flood-*.txt` |
| soak 600 s: input→screen latency p50/p99/max | 0.7/1.1/3.1 ms | 0.6/0.9/2.3 ms | `soak-*.json` |
| soak 600 s: daemon RSS start→end | 13.6→14.0 MiB (flat) | 22.9→34.6 MiB, flat after 60 s (scrollback filling) | same |

The soak ran four sessions at once:
- an unthrottled output loop, which reached about 0.53 M revisions;
- htop;
- `top -d 0.2`;
- a bash probe typed into once a second.

A lazy client attached to the flood session and never read its events. All four sessions were alive
at the end.

**Compat additions in R2:**
- apps: GNU screen (nested multiplexer), w3m, ncdu;
- mouse: clicking mc's and htop's "Quit" quits them, and an nvim click moves the cursor to the clicked
  line;
- resize: vim reports the new `&columns &lines`, htop redraws its function bar on the new last row,
  and `stty size` matches;
- Unicode (Hangul, ✓, combining é, 😀, skin-tone emoji, tab) and colours (16, 256, truecolor, bold,
  italic, underline, reverse), checked by the reconnect replay;
- bracketed paste in bash and vim.

**Browser checks:**
- the full link renders a session, and typing reaches the app;
- the browser screen equals the daemon's snapshot (vim, Unicode);
- control moves between desktop and phone, and the watcher's input is rejected;
- the phone key bar (sticky Ctrl, arrows) works, and the font fits 100 columns on a phone;
- a view-only share streams output, ignores input, lists only its session, and revocation disconnects
  the viewer;
- a write share and a real mouse click in mc work;
- Fit resizes the app;
- bad and missing tokens are reported.

**Cross-device (Windows 11 workstation → Tailscale SSH → lab daemon in a container):**
- Python SDK `connect(ssh=…)`: input→screen median 31 ms, max 63 ms (n=20). A vim edit from Windows
  landed in the file on the server.
- Microsoft Edge 158 (headless) on Windows rendered a full link and a view-only share through
  `ssh -L` (`windows/`). The share shows the "view only" badge, no session picker, colours and Hangul.

**Packaging, on the lab:**
- static musl builds for x86_64 (static-pie, 10.9 MB) and aarch64 (cross, `rust-lld`);
- two builds in separate target dirs were bit-identical (sha256 `04286d60…46b7`);
- the x86_64 binary ran sessions in bare `alpine:3.22`;
- `install.sh` installed from a local mirror, and refused a tampered tarball;
- `pip install sdk/python` works;
- `cargo-about` produced the licence bundle.

**Type-checks (compile only, not run):**
- `aarch64-apple-darwin`, alacritty engine: 0 errors;
- `x86_64-pc-windows-gnu`: `atermon-protocol` 0 errors, `atermon` 39 errors, all in the 5 places
  listed in `docs/research/platforms.md`.

## Found and fixed by these tests

- `atermon bridge` hung with a Python peer (`std::io::copy`); replaced with a plain loop.
- The alacritty snapshot padded rows with literal spaces. Browser rows then disagreed with the daemon
  and copy/paste would carry the blanks. Blank cells are now left empty.

## Not tested

- macOS binaries: built only by the release workflow, which has not run.
- Interaction on macOS.
- Windows-native daemon.
- GitHub Actions workflows: not run yet; CI runs when this branch is pushed.
- `tailscale serve` with `--public-url`: the code path (allowed Host) is covered by unit and integration
  tests, but not through a real tailnet proxy.
- Real phones (only Chromium's iPhone profile).
- Kitty keyboard protocol differences between engines.
- Reproducibility across machines (only across target dirs on one host).
