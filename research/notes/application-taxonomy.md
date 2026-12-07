# Application taxonomy

**Machine-readable corpus:** `benchmarks/corpus/apps.json`. It has 77 apps: 15 in the immediate experiment set (`r0: "set"`), 26 traced in E1, and the rest catalogued.

**Per-app evidence:** `research/results/e1-traces/<id>.census.json`. Each file records the queries the app sent, the DECSET modes and OSC numbers it used, and pyte parse failures.

## The axes that matter to a runtime

These are the properties that change what Atermon must do. Taxonomy by product category alone doesn't predict behaviour.

| axis | values | why it matters |
|---|---|---|
| screen | inline / alt / mixed | Inline apps share scrollback with the shell, so a snapshot needs scrollback context. Alt-screen apps are fully described by the visible grid. |
| input | line (canonical or readline) / keys (raw) / keys+mouse | Line input can be sent as text plus Enter. Raw input needs a mode-aware key encoder. Mouse input needs the app's negotiated mouse protocol. |
| probes | none / DA+CPR / heavy (kitty, XTVERSION, DECRQM, DECRQSS, OSC 10/11) | Unanswered probes cause hangs, timeouts or degraded mode (E1). |
| readiness | prompt mark / tty-read wait / never quiet / opaque | Decides which wait strategy can work (E3). |
| nesting | none / multiplexer / remote | tmux, screen and ssh hide the real app from kernel heuristics. |

## Categories

| category | examples (corpus) | screen | input | readiness | special needs |
|---|---|---|---|---|---|
| ordinary CLI | git, rg, jq, curl | inline | line | exit (`waitpid`) | behaviour changes when stdout is a tty: colour, pagers, progress bars drawn with CR. Often better run *without* a PTY. |
| shell | bash, zsh, fish, nushell, pwsh | inline | line | OSC 133 when integrated; otherwise foreground pgrp is the shell | prompt marks; command completion and exit status from OSC 133 D |
| line REPL | python, ipython, node, sqlite3, psql, gdb, ghci, irb | inline | line or keys | tty read wait (H3/H4 correct in E3) | prompt_toolkit/reline issue CPR; continuation prompts |
| editor | vim, nvim, helix, emacs, nano, micro, kakoune | alt | keys+mouse | tty read wait | kitty keyboard (nvim, helix); OSC 10/11; sometimes an RPC side channel (nvim) |
| pager | less, man, bat | alt | keys | tty read wait | the end-of-file prompt is the ready signal |
| monitor | htop, btop, bottom, top, glances, k9s | alt | keys+mouse | **never quiet** | waits must be content-based, not idle-based; box and braille glyphs (vterm U+FFFD on btop) |
| picker / dialog | fzf, skim, whiptail, dialog, gum | inline or alt | keys | tty read wait; fzf reads `/dev/tty`, not fd 0 | DEC special graphics (dialog); CPR (gum) |
| wizard / secret prompt | npm init, ssh password, sudo, dpkg-reconfigure | inline or alt | line | echo-off plus canonical = secret | **redact** input from logs; never auto-answer |
| file manager | mc, ranger, nnn, yazi, lf, broot | alt | keys+mouse | tty read wait | yazi is the heaviest prober: kitty graphics, sync 2026, DECRQSS, XTWINOPS |
| dev TUI | lazygit, tig, gitui, lazydocker, k9s | alt | keys+mouse | tty read wait or never quiet | needs disposable repos and clusters |
| multiplexer | tmux, screen, zellij | alt | keys+mouse | **opaque** | tmux control mode is the structured route; otherwise treat as one app |
| remote | ssh, mosh | mixed | keys | **opaque** | readiness is unknowable locally |
| framework demo | textual, bubbletea, ratatui, ink, opentui | varies | keys+mouse | varies | covers toolkit-level behaviour: Textual's DECRQM probe, 1003 any-motion mouse, focus 1004 |
| agent CLI | claude-code, codex, gemini-cli, opencode, aider | inline or alt | keys | input-box idle | catalogued only: needs accounts or paid APIs (excluded from R0 by the brief) |
| game / legacy | nethack, vttest | alt | keys | tty read wait | setgid score files; DEC graphics |
| extended graphics | chafa, timg, kitty icat, yazi previews | inline | line | exit | kitty graphics / sixel / iTerm2 images: the grid holds placeholders. Image data must be carried as a side channel (libghostty exposes kitty graphics state). Out of R0 scope. |

## UI frameworks and what they demand

Evidence level: **A** (documentation and general knowledge) unless E1 traced an app built on the framework (**T**).

| framework | language | used by (corpus) | probes / modes | notes |
|---|---|---|---|---|
| ncurses | C | htop, nano, tig, dialog, nnn, nvtop | terminfo-driven; usually no runtime probes (T: htop, dialog) | trusts `TERM`, so a wrong `TERM` gives wrong output |
| S-Lang / newt | C | mc, whiptail | terminfo (T) | |
| Notcurses | C | (demos) | heavy probing: DA, XTVERSION, pixel geometry, sixel/kitty | the most demanding of terminal features |
| FTXUI | C++ | — | mouse, alt screen | |
| Ratatui + Crossterm | Rust | bottom, yazi, gitui, codex-cli | crossterm may query the kitty keyboard; yazi adds its own probes (T) | |
| Bubble Tea / Lip Gloss | Go | gum, bubbletea demos | CPR, OSC 11 background query (T: gum) | blocks briefly waiting for answers |
| tcell / tview | Go | micro, lf, k9s, fzf-like | terminfo + mouse | |
| gocui | Go | lazygit, lazydocker | mouse 1003 (T: lazygit) | |
| Textual / Rich | Python | textual-demo | DECRQM probe, mouse 1003/1006, focus, paste, kitty keyboard push (T) | Rich alone is inline output only |
| prompt_toolkit | Python | ipython, aider | CPR (T: ipython, 4×) | |
| Ink | JS (React) | claude-code, gemini-cli, ink-demo | inline redraw by cursor-up + erase | inline UI interleaved with scrollback |
| Inquirer | JS | npm-style wizards | readline + cursor movement | |
| OpenTUI | Zig/TS | opencode | alt screen, mouse; terminal-control ships a semantic adapter | the only framework with an existing cooperative semantic channel |
| Terminal.Gui | .NET | — | Windows console API / VT | the ConPTY-native case |
| Lanterna | Java | — | its own terminal abstraction | |

## Immediate experiment set (15)

bash, python-repl, sqlite3, vim, nvim, helix, htop, fzf, whiptail, gum-input, lazygit, less, yazi, tmux-nested, textual-demo.

This set was chosen to cover:
- every screen and input mode;
- every readiness class, including the two pathological ones (htop never goes quiet; tmux is opaque);
- every probe intensity;
- four UI toolkits (ncurses/newt, crossterm, bubbletea, Textual).

## What E1 observed (26 traced apps)

- **Queries are common.** 10 of 26 apps sent at least one query that needs an answer.
  - vim sends DA2, 2× CPR and OSC 10/11.
  - nvim sends DA1, OSC 11 and the kitty keyboard query.
  - helix sends DA1 and the kitty keyboard query.
  - emacs sends DA2.
  - ipython sends 4× CPR.
  - gum sends CPR and OSC 11.
  - tmux sends DA1, DA2, XTVERSION and OSC 10/11.
  - textual sends 2× DECRQM.
  - yazi sends 2× DA1, XTVERSION, OSC 11, XTWINOPS, a kitty graphics probe, DECRQM, the kitty keyboard query and DECRQSS.
- **Mouse:** 12 of 26 enable mouse reporting. textual, bottom, helix, lazygit and yazi use 1003 any-motion. Most use SGR 1006.
- **Synchronized output (2026)** is used by btop and yazi. The runtime should not publish frames in the middle of a synchronized update. libghostty tracks the mode, and the alacritty adapter flushes it with `sync_timeout`. textual pushes kitty keyboard flags (`CSI > u`).
- **Bracketed paste (2004)** is set by 15 of 26 apps, including bash, sqlite3, gdb, ipython, vim, nvim, helix, emacs, mc and textual. A `paste` operation must wrap text in the markers when the mode is set, and send plain text otherwise.
- **pyte** crashed on vim's `CSI > 4;2 m` (modifyOtherKeys). This is evidence that a weak emulator silently breaks real apps.

## Known gaps in the corpus

- No Windows-native apps were traced (ConPTY is an R1 item).
- No right-to-left or bidirectional text; no sixel or kitty graphics rendering.
- Agent CLIs are not traced because the brief excludes paid API calls in R0.
- Resize behaviour is not traced per app.
