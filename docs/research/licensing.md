# Licensing

Atermon is **AGPL-3.0-only**. This document checks every dependency or design source R0 considered against that.

This is a working summary, not legal advice.

## Compatibility rules applied

- **MIT, BSD-2/3, ISC, zlib, Apache-2.0** can be combined into AGPL-3.0 works. (Apache-2.0 is compatible with GPLv3 and AGPLv3, but not with GPLv2-only.)
- **GPL-3.0** (or later) can be combined with AGPL-3.0 under section 13 of both licences. **GPL-2.0-only** cannot.
- **MPL-2.0** is compatible, provided MPL files stay under MPL.
- **No licence** means all rights reserved: the code can be read but not copied.
- Shelling out to a separately installed program, such as `tmux`, is not combining. Linking or vendoring is.

## Candidate runtime dependencies

| component | licence | use | OK |
|---|---|---|---|
| libghostty-vt (ghostty) | MIT | engine (static link) | yes |
| alacritty_terminal | Apache-2.0 | fallback engine | yes |
| wezterm-term / portable-pty / termwiz | MIT | PTY spawning (portable-pty) | yes |
| @xterm/xterm, headless, addons | MIT | browser client renderer | yes |
| ghostty-web | MIT | browser client renderer (same engine) | yes |
| avt | Apache-2.0 | not chosen | yes |
| vt100 (Rust) | MIT | not chosen | yes |
| libvterm | MIT | not chosen | yes |
| pyte | LGPL-3.0 | tests only | yes |
| Zig toolchain | MIT | build only | yes |
| tokio, serde, rustls, tungstenite | MIT / Apache-2.0 | likely runtime crates | yes |

## Sources consulted for design only (no code copied)

| project | licence | note |
|---|---|---|
| coder/agent-tty | Apache-2.0 | |
| anomalyco/terminal-control | MIT | |
| microsoft/tui-test | MIT | its conformance cases could be adapted with attribution |
| beorn/termless | MIT | its corpus (128 cases from libvterm, 24 from ghostty) is MIT; **consume it, don't fork it** |
| headless-terminal, terminal-use, ttyd, sshx, zmx, vibetunnel | MIT | |
| shpool, andyk/ht, npcterm | Apache-2.0 | |
| tmux | ISC | control-mode protocol is a design reference; invoked as an external binary |
| Mosh | GPL-3.0+ (with OpenSSL exception) | compatible, but only SSP *ideas* are used |
| provide-uterm | AGPL-3.0-or-later per SPDX headers, **no LICENSE file** | treat as unclear; design reference only |
| **compoundingtech/pty** | **none** | **read only. Do not copy code, tests or the conformance suite.** |
| **LatentEvals/hty** | **none** | read only |
| ConductorOne/agent-tui | NOASSERTION (GitHub) | read only until clarified |

## Test suites

| suite | licence | use |
|---|---|---|
| vttest | MIT-like (Dickey) | run as an external program |
| esctest | GPL-2.0 (George Nachman) | **run externally only; do not vendor** (GPL-2.0-only clashes with AGPL-3.0). Re-check the exact licence text before any adaptation. |
| termless corpus | MIT | can be vendored with attribution |
| kitty / VTE test suites | GPL-3.0 / LGPL | compatible in principle; termless chose not to vendor them, so keep them external to avoid licence mixing in fixtures |

## Atermon's own obligations

- AGPL section 13: a **network-served** Atermon (the WebSocket server) must offer its source to remote users. Add a `source` endpoint or link in the hello message and the browser client footer.
- Static linking means `THIRD_PARTY_LICENSES` must ship the MIT and Apache notices, including ghostty's.
- **SDKs and client libraries:** if they are AGPL, embedders must comply too. **Decision needed (GO/NO-GO list):** whether to licence the protocol schema and client SDKs more permissively (for example Apache-2.0 or MIT) while keeping the runtime AGPL. That is common for protocol adoption. Only the copyright holder can decide.
