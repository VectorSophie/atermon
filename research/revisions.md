# External revisions examined in R0

Clones live outside the repo (C:/Workspace/atermon-lab/repos, ~/atermon-lab on the lab host). Format: repo, commit, commit date (dir if renamed).

```
coder/agent-tty 681bc58ec804e3e0ed5b90350ec05fd07d5dd182 2026-11-10
anomalyco/terminal-control 6c255aa4816d48fad78b45c9700235f3b7b71bc5 2026-11-11
provide-io/provide-uterm 89791294c4f8e67414d192b7158a4ce117c5da5f 2026-10-31
computer-agent-labs/terminal-use 6ba70d3a91c391aa1f0aa107037f467d19628e99 2026-10-21
montanaflynn/headless-terminal 92993b2cc09c3081af384ce5c683b2f448349d37 2026-08-31
compoundingtech/pty d0e816ac4129c97f39473855bb4fe527701ea07c 2026-11-12
microsoft/tui-test 9d65d67af34e9055efdacad7a56f41b5f0d9208a 2026-11-27
tsl0922/ttyd 2922cb89f518bae4d0fcf4d757a7419638fc71fc 2026-08-12
beorn/termless 3ace861dbc73a6db51e3a8fe88ba47a0c268d62b 2026-11-27
ghostty-org/ghostty 5207048aea7d069085138ae3c756ea221d2f99cf 2026-12-03
alacritty/alacritty e6b67c3ab1470bc42370d561e63c9e7f1ab549dc 2026-12-03
wezterm/wezterm aed0492fcc889fafba6325467801694e73d20467 2026-12-03
xtermjs/xterm.js 196f7bca6f8c60137c8ee7dbfdbb7859c5b2fe7b 2026-11-27
tmux/tmux 528c95d2efd57f1fb1daf8c7afecad0996ef58d0 2026-12-03
tmate-io/tmate 333c14183f77800ee62ef45155c0b84685fb22f9 2026-10-06
owenthereal/upterm 36549e3aa9d3ba3089de4e6fec3ecae74fcc4d63 2026-11-21
mobile-shell/mosh decd9b705eb81626f694335b8d5940538beb06da 2026-03-22
neovim/libvterm 934bc2fbf21800ac3458a499df8820ca5fb45fd3 2025-11-20
andyk/ht ed569e91a7a8930faea7d1364b2175747f8a54d2 2025-07-25 dir=ht
asciinema/avt eb5a8f47a23d929fdf7d0e942923052eac38ef04 2026-11-17 dir=avt
doy/vt100-rust fb0f54ec7222f4805f33cd3ca530229e0a0fe6ad 2026-10-19 dir=vt100-rust
LatentEvals/hty 8ec391c0f8515e208b0c059e7e5fdcf8211ed0a9 2026-08-31 dir=hty
ConductorOne/agent-tui 08930072341f5f128fb2ed18fb3df0579dd59ed6 2026-07-29 dir=agent-tui
alejandroqh/npcterm e22ac1e57ef6f125afb6c1b5e5671f155bb15e51 2026-04-23 dir=npcterm
elleryfamilia/terminal-mcp 008701ba7040baa07e96228db929af30d65d83b6 2026-11-27 dir=terminal-mcp
nvms/tui-mcp e2da9a6c39eaed1bf5c7868a636c4681dcad53d8 2026-08-02 dir=tui-mcp
Ar9av/termmirror 599f7af9f4a6f87d4376067938e74ff071898cc2 2026-11-17 dir=termmirror
amantus-ai/vibetunnel f78324f5a6f5617711581cf5b119651094b2d9bc 2026-08-05 dir=vibetunnel
ekzhang/sshx 3604e8ec5ce0e741bd4a7de2e339b980ca8a2d40 2026-09-21 dir=sshx
neurosnap/zmx c272caec4eab12b23b91cbac320e6745baa9dd57 2026-11-30 dir=zmx
shell-pool/shpool 80e21b920ce8c0d3602cdeee7138a92843e43f65 2026-12-02 dir=shpool
cs01/termpair 1410669675b67971db81630a05919b68434242a5 2026-03-24 dir=termpair
Uzaaft/libghostty-rs 36a4ddd5f96aaf0138ea00915cfa5616620b531f 2026-12-02
```

## Built / linked in experiments

| component | version | pin |
|---|---|---|
| libghostty-vt (C ABI) | vt-1.0.2 | ghostty commit 573c4a21e02311ae87844af26b6a7a179f82858e, Zig 0.17.1, ReleaseFast, static |
| alacritty_terminal | 0.26.0 | crates.io |
| wezterm-term | 0.1.0 (unpublished) | git wezterm/wezterm aed0492fcc889fafba6325467801694e73d20467 |
| vt100 | 0.18.1 | crates.io |
| avt | 0.21.0 | crates.io |
| libvterm | 0.3.3 | Ubuntu 24.04 libvterm-dev |
| @xterm/headless + addon-serialize + addon-unicode11 | 6.0.0 / 0.14.0 / 0.9.0 | npm |
| pyte | 0.8.2 | pip |
| terminal-control (termctrl) | 1.2.1 | crates.io, built in lab |
| agent-tty | 0.5.0 | npm |
| Toolchain | Rust 1.93.0, Zig 0.15.2 + 0.17.1, Node 24.11.1, Python 3.12, Ubuntu 24.04 | research/experiments/lab/Dockerfile |

## R1 runtime dependencies and test apps

| component | version | pin |
|---|---|---|
| libghostty-vt (Rust crate, uzaaft/libghostty-rs) | 0.2.x (git) | rev 36a4ddd5f96aaf0138ea00915cfa5616620b531f; builds ghostty vt-1.0.2 (573c4a2) with Zig 0.17.1 via `GHOSTTY_SOURCE_DIR` |
| alacritty_terminal | 0.26.0 | crates.io (`=0.26.0`) |
| @xterm/xterm (browser client, vendored) | 6.0.0 | npm tarball sha256 908e66e04af6c8dc6b00dd3b54de088e2e81e5ed866284fd6c2fb3c2d1c7a3f6 |
| other crates | see `Cargo.lock` | tokio 1.54, axum 0.8.9, portable-pty 0.9.0, clap 4.6 |
| Toolchain | Rust 1.100.1, Zig 0.17.1, Node 24.11.1, Python 3.12, Ubuntu 24.04 | `dev/Dockerfile` (`atermon-dev:r1`) |
| Coding agents (first screen only, no login) | codex-cli 0.173.0, opencode 1.19.6, gemini-cli 0.72.0, Claude Code 2.1.336 | npm at image build time |
| Notable apps | htop 3.3.0, tmux 3.4, nvim 0.9.5, fish 3.7.0, helix 24.07 | Ubuntu 24.04 packages / release tarball |

## R2 (2026-12-04)

| What | Revision | Notes |
|---|---|---|
| Playwright + Chromium (browser tests) | playwright 1.57.0, chromium build 1200 | npm, in `dev/Dockerfile.r2` (`atermon-dev:r2`) |
| cargo-about (licence bundle) | 0.8.4 | `cargo install --locked`, outside the repo (`~/atermon-lab/r1/.tools`) |
| Alpine (static-binary smoke test) | 3.22, `alpine@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f` | Docker Hub |
| New corpus apps | GNU screen 4.09.01, w3m 0.5.3+git20230121, ncdu 1.19 | Ubuntu 24.04 packages |
| libghostty-vt embedded code (licence review) | simdutf (Apache-2.0 OR MIT), highway 1.2.0 (Apache-2.0 OR BSD-3-Clause), uucode (MIT) | read from `pkg/*/build.zig.zon` in vt-1.0.2 (573c4a2) |
| Windows cross-device client | Windows 11 Pro 10.0.26300, Python SDK over Tailscale SSH; Microsoft Edge 158.0.4370.45 headless through `ssh -L` | this workstation |
| GitHub Actions used by workflows | actions/checkout@v5, actions/upload-artifact@v4, actions/download-artifact@v4, mlugg/setup-zig@v2 | not yet run |

## R3 (2026-12-04)

Reference repositories, shallow clones in `~/atermon-lab/r3/refs` (outside the repo), read for
`research/notes/interface-automation.md`. No code was copied.

| repository | commit | date | licence (from its licence file) |
|---|---|---|---|
| microsoft/playwright (sparse: injected, playwright-core tools, aria snapshot) | 2b9f878491699cbf85272fa8a36959174c2b4911 | 2026-12-03 | Apache-2.0 |
| microsoft/playwright-mcp | 1c3292069e5e04b6f206734eaa64464c6fc10cea | 2026-12-01 | Apache-2.0 |
| vercel-labs/agent-browser | d4dff9dfdb2656785d3e3ede9ae89f28c06b8c7d | 2026-12-03 | Apache-2.0 |
| browser-use/browser-use | f109c3840bbbc707277928d5ffc0b3d3626f261b | 2026-12-02 | MIT |
| browserbase/stagehand | 7720c3fdac596943b9cc6acc421848c5e2004a0e | 2026-12-03 | MIT |
| ChromeDevTools/chrome-devtools-mcp | dff6128a7aca57ad2b8655285adeacd00a1b4d5f | 2026-12-03 | Apache-2.0 |
| ServiceNow/BrowserGym | 62a678feefaff0f93e9bab03f51c5402a1e1db00 | 2026-11-18 | Apache-2.0 |
| microsoft/OmniParser | a25511420c0785b4d1b92c0809aabf29cbb01285 | 2026-11-24 | CC-BY-4.0 |
| appium/appium | a9ea365fe16a50ea51984186a784fca7ae313eec | 2026-12-03 | Apache-2.0 |
| brltty/brltty | ebd191bca8b76f3ca069265c47d15c044796ad61 | 2026-12-03 | LGPL-2.1 |
| microsoft/tui-test | 9d65d67af34e9055efdacad7a56f41b5f0d9208a | 2026-11-27 | MIT |
| ConductorOne/agent-tui | 08930072341f5f128fb2ed18fb3df0579dd59ed6 | 2026-07-29 | Apache-2.0 (R0 had it as unclear) |
| computer-agent-labs/terminal-use | 6ba70d3a91c391aa1f0aa107037f467d19628e99 | 2026-10-21 | MIT |
| anomalyco/terminal-control | 6c255aa4816d48fad78b45c9700235f3b7b71bc5 | 2026-11-11 | MIT |
| coder/agent-tty | 681bc58ec804e3e0ed5b90350ec05fd07d5dd182 | 2026-11-10 | Apache-2.0 |
| beorn/termless | 3ace861dbc73a6db51e3a8fe88ba47a0c268d62b | 2026-11-27 | MIT |
| provide-io/provide-uterm | 89791294c4f8e67414d192b7158a4ce117c5da5f | 2026-10-31 | AGPL-3.0-or-later (`LICENSES/`; R0 had it as unclear) |
| lox/tmux-mcp-server | ee1465d47ee8eb4380ca72a540653872539796f2 | 2025-06-16 | none found (read only) |
| sst/opentui | 81983f305f5300dbd906ccdb05cd4161128acfbe | 2026-12-03 | MIT |
| Textualize/textual | 5e5b7ef58b8c5572c13a3ff9027d756623661495 | 2026-10-09 | MIT |
| nicholasgasior/tmux-mcp | (clone failed: repository not found) | | |

| What | Revision | Notes |
|---|---|---|
| tiktoken (token counts in E8) | 0.8.0, encodings o200k_base and cl100k_base | installed outside the repo (`~/atermon-lab/r1/.pylib`); proxies for "a modern LLM tokenizer", not any agent's own |
| E8 apps (atermon-dev:r2) | fzf 0.44.1, dialog 1.3-20240101, whiptail 0.52.24, htop 3.3.0, mc 4.8.30, vim.basic, nvim 0.9.5, lazygit 0.44.1, yazi 0.4.2, helix 24.07, btop 1.3.0, w3m 0.5.3, opencode 1.19.6, bash 5.2, Python 3.12 | Ubuntu 24.04 packages / image build |
| E9 models (local, lab GPU) | Qwen3-Coder-30B-A3B-Instruct-FP8, HF snapshot dcaee4d4dfc5ee71ad501f01f530e5652438fde0, served by our `atermon-vllm` (image `vllm/vllm-openai:qwen4`, sha256:63a160daa7b2…, loopback port 8015, tool parser qwen3_coder); Qwen4-35B-A3B from the lab's existing shared Qwen4 server (same image; another project's container, used read-only) | local models only, by decision; no hosted model was called |
| E9 models (local, lab GPU), round 2 | DeepSeek V4.1 Flash Coder, `ISTA-DASLab/DeepSeek-V4.1-Flash-1017-GSQ-RCO-Coder-GGUF` rev 54229d38d588a66d1c6cff08af7b281b9326c656, IQ2_XXS, served by a separately installed llama.cpp build 7d7f0287530b (`research/experiments/e9-agent-eval/ds-server.sh`: GPU 0 only, loopback port 8042, ctx 65536; that installation's own config untouched) | local models only, by decision |
| E9 apps (atermon-dev:r2) | as E8, plus ncdu 1.19, tig 2.5.8, nano 7.2, less 590, vim 9.1.0016 (vim.basic) | Ubuntu 24.04 packages |
| E9 MCP clients | Claude Code 2.1.336, opencode 1.19.6, gemini-cli 0.72.0, codex-cli 0.173.0 | `research/experiments/e9-agent-eval/mcp_clients.sh` |

## R6 (2026-12-06)

Cloned shallow to `~/atermon-lab/r6-repos` (outside the repo) for `research/notes/r6-operations.md`. Read only;
no code copied.

| Repository | Revision | Date | Licence |
|---|---|---|---|
| anomalyco/terminal-control | 6c255aa4816d48fad78b45c9700235f3b7b71bc5 | 2026-11-11 | MIT |
| microsoft/tui-test | 4a34352a7507335b293c725b7f063b9a75e75fb2 | 2026-12-04 | MIT |
| coder/agent-tty | 681bc58ec804e3e0ed5b90350ec05fd07d5dd182 | 2026-11-10 | Apache-2.0 |
| computer-agent-labs/terminal-use | 6ba70d3a91c391aa1f0aa107037f467d19628e99 | 2026-10-21 | MIT |
| beorn/termless | 3ace861dbc73a6db51e3a8fe88ba47a0c268d62b | 2026-11-27 | MIT |
| microsoft/playwright-mcp | 1c3292069e5e04b6f206734eaa64464c6fc10cea | 2026-12-01 | Apache-2.0 |
| vercel-labs/agent-browser | f5457eab66a1f086deb6a0052bad0df7003a9b96 | 2026-12-05 | Apache-2.0 |
| browser-use/browser-use | 30dffbb9285e7bd8d2c81698d8a4712d5953ada5 | 2026-12-05 | MIT |
| browserbase/stagehand | e9c01b35120b944ed9fd92c5b86d1797ec577c87 | 2026-12-04 | MIT |
| ChromeDevTools/chrome-devtools-mcp | dff6128a7aca57ad2b8655285adeacd00a1b4d5f | 2026-12-03 | Apache-2.0 |
| AccessKit/accesskit | 9f4f4fffb930a295a9d73fcd0562d1ba2a7ade47 | 2026-12-05 | Apache-2.0 |
| carapace-sh/carapace-spec | 39a40172149c09cf721a8ddaece0d002cfd426e1 | 2026-12-04 | MIT |
| withfig/autocomplete-tools | 104377c19a91ca8a312cb38c115a74468f6227cb | 2025-01-07 | MIT |
| OpenAdaptAI/OpenAdapt | 07879521814325f4633ea6f1d311897c6166b526 | 2026-12-05 | MIT |
| DES-Lab/AALpy | b3ed2fb48cb77840fb4cfa6bf7d8aab50c70d18a | 2026-11-19 | none found in the root (read only) |
| honeynet/droidbot | cc4cc93cc53941ccc188c59ef45ab173e2347113 | 2026-08-29 | MIT |
| Textualize/textual | 5e5b7ef58b8c5572c13a3ff9027d756623661495 | 2026-10-09 | MIT |
| anomalyco/opentui | 7a04471bebac0fb6be29cad2243a88d6d28690e3 | 2026-12-04 | MIT |
| charmbracelet/bubbletea | f1c10be822359ffdfe10c369bd33caaad9dbb0d4 | 2026-12-04 | MIT |
| ratatui/ratatui | 9ecdde77b658b899a447c076c264f9011df2d8a6 | 2026-11-30 | MIT |
| prompt-toolkit/python-prompt-toolkit | 6c7fbc1080dd331a031a2be1f96d4ebc0421f7ea | 2026-10-20 | MIT |
| zju-zrl/AgentWorkflowMemory | (clone failed: repository not found) | | |
| zorazrw/agent-workflow-memory | 8c0ff8cd11d648c8fceb99e4e42f37e3b75381b1 | 2025-12-22 | Apache-2.0 |
| MineDojo/Voyager | 55e45a880755d0c8c66ca7fb5fe7962ac8974f89 | 2023-07-27 | MIT |
| brltty/brltty | efcd7108962c182d02e858cc87fb54f33d1b77ea | 2026-12-05 | MIT |
| microsoft/playwright (sparse: injected code) | 2cfa0bc6777a4b385a39d02c398738c850f03602 | 2026-12-04 | Apache-2.0 |

| What | Revision | Notes |
|---|---|---|
| Claude Code (the application taught and reused in E10) | 2.1.336 | in `atermon-dev:r2`; backend: our vLLM on an internal network (`ANTHROPIC_BASE_URL`), no internet route |
| E10 models (local) | Qwen3-Coder-30B-A3B-Instruct-FP8 (as E9) in `atermon-vllm-r6` (GPU 0, internal network, API key); Qwen4-35B-A3B from the lab's shared server (use only) | no hosted model was called |
| E10 apps (atermon-dev:r2) | as E8/E9: fzf, gum 0.14.5, dialog, whiptail, mc, ranger, nnn, htop, lazygit 0.44.1, tig 2.5.8, ncdu 1.19, yazi 0.4.2, vim.basic 9.1, nvim 0.9.5 | Ubuntu 24.04 packages / image build |
