# E8 summary

tokenizers: o200k_base, cl100k_base (tiktoken 0.8.0); engine ghostty

## ghostty: 17/17 scenarios ran

### Size of one observation, o200k_base tokens (bytes in parentheses for text and vt)

| scenario | text | view | observe_json | styled_text | spans_json | vt | elements | view/text |
|---|---|---|---|---|---|---|---|---|
| fzf | 32 (351) | 111 | 278 | 113 | 247 | 403 (3587) | highlight 1, region 1 | 3.47 |
| dialog-radiolist | 142 (1451) | 361 | 745 | 828 | 1595 | 3527 (4669) | box 2, highlight 2, radio 3, region 2 | 2.54 |
| whiptail-menu | 101 (1217) | 232 | 458 | 457 | 846 | 1857 (2876) | box 1, highlight 1, region 2 | 2.30 |
| htop | 803 (1375) | 1251 | 1849 | 2162 | 5165 | 6353 (7118) | bar 1, highlight 5, key 10 | 1.56 |
| mc | 774 (3584) | 1071 | 1338 | 846 | 1251 | 1545 (3120) | bar 1, box 2, highlight 3 | 1.38 |
| mc-color | 774 (3584) | 1148 | 1526 | 1379 | 2253 | 4374 (7565) | bar 2, box 2, highlight 5 | 1.48 |
| vim-visual | 42 (106) | 153 | 236 | 218 | 367 | 694 (3232) | highlight 1 | 3.64 |
| nvim-visual | 54 (278) | 188 | 307 | 186 | 347 | 646 (880) | highlight 2 | 3.48 |
| lazygit | 465 (4129) | 724 | 1083 | 691 | 1290 | 1255 (5005) | box 7, highlight 1, radio 1 | 1.56 |
| yazi | 298 (2134) | 523 | 759 | 702 | 1736 | 1745 (2273) | highlight 6 | 1.76 |
| helix | 51 (210) | 141 | 312 | 440 | 781 | 1779 (5088) | highlight 2 | 2.76 |
| btop | 896 (4575) | 987 | 1041 | 2797 | 4728 | 11517 (17562) |  | 1.10 |
| w3m | 24 (97) | 96 | 225 | 57 | 141 | 228 (340) | highlight 1 | 4.00 |
| opencode-palette | 114 (821) | 343 | 644 | 831 | 1468 | 3855 (7784) | highlight 1, key 3, region 3 | 3.01 |
| bash-ls | 537 (1237) | 614 | 685 | 540 | 741 | 636 (1377) |  | 1.14 |
| python-repl | 84 (191) | 119 | 228 | 87 | 157 | 177 (321) |  | 1.42 |
| adversarial-text | 49 (201) | 182 | 444 | 59 | 137 | 155 (342) | checkbox 2, highlight 1, key 2 | 3.71 |

median ratio to plain text (o200k): text 1.00, view 2.30, observe_json 4.53, styled_text 2.69, spans_json 5.88, vt 9.50

cl100k_base / o200k_base for the view: median 1.01

### Ground truth: the known selected item

| scenario | label | in a highlight | rarest-bg rule picks it | highlights | after key: moved to expected | old ref reported gone | plain text shows selection |
|---|---|---|---|---|---|---|---|
| fzf | apple | yes | yes | 1 | yes | yes | yes |
| dialog-radiolist | Apple | yes | no | 2 | yes | yes | no |
| whiptail-menu | First | yes | yes | 1 | yes | yes | no |
| htop | 52 | yes | no | 5 | yes | yes | no |
| mc | /.. | yes | no | 3 | yes | yes | no |
| mc-color | /.. | yes | no | 5 | yes | yes | no |
| vim-visual | line one | yes | yes | 1 | yes | kept (selection extends) | no |
| nvim-visual | line one | yes | no | 2 | yes | kept (selection extends) | no |
| lazygit | a.txt | yes | yes | 1 | yes | yes | yes |
| yazi | repo | yes | no | 6 | yes | yes | yes |

in a highlight 10/10; rule picks it 4/10; highlight moved (or extended) as expected after the key 10/10; plain text shows the selection 3/10

### After one key: what the agent reads (o200k tokens)

| scenario | key | full text again | text-row diff | view since_last | raw PTY bytes (tokens) |
|---|---|---|---|---|---|
| fzf | down | 32 | 5 | 65 | 2670 (386) |
| dialog-radiolist | down | 142 | 0 | 54 | 184 (146) |
| whiptail-menu | down | 101 | 0 | 55 | 60 (35) |
| htop | down | 803 | 0 | 92 | 298 (223) |
| mc | down | 773 | 11 | 110 | 162 (81) |
| mc-color | down | 773 | 11 | 110 | 187 (102) |
| vim-visual | j | 42 | 0 | 51 | 38 (25) |
| nvim-visual | j | 54 | 18 | 101 | 94 (74) |
| lazygit | down | 464 | 94 | 165 | 10954 (3383) |
| yazi | down | 282 | 96 | 244 | 477 (276) |
| w3m | tab | 24 | 0 | 29 | 120 (91) |

### Latency (median per scenario, then median over scenarios)

observe+render 1.66 ms (max 4.07), screen.get text 0.29 ms

## alacritty: 17/17 scenarios ran

### Size of one observation, o200k_base tokens (bytes in parentheses for text and vt)

| scenario | text | view | observe_json | styled_text | spans_json | vt | elements | view/text |
|---|---|---|---|---|---|---|---|---|
| fzf | 32 (351) | 111 | 279 | 113 | 247 | 379 (737) | highlight 1, region 1 | 3.47 |
| dialog-radiolist | 142 (1451) | 361 | 746 | 828 | 1595 | 1475 (4891) | box 2, highlight 2, radio 3, region 2 | 2.54 |
| whiptail-menu | 101 (1217) | 232 | 459 | 457 | 846 | 738 (3854) | box 1, highlight 1, region 2 | 2.30 |
| htop | 803 (1375) | 1249 | 1850 | 2158 | 5156 | 4252 (5125) | bar 1, highlight 5, key 10 | 1.56 |
| mc | 772 (3584) | 1065 | 1333 | 844 | 1249 | 1145 (4058) | bar 1, box 2, highlight 3 | 1.38 |
| mc-color | 772 (3584) | 1142 | 1521 | 1377 | 2251 | 2138 (5284) | bar 2, box 2, highlight 5 | 1.48 |
| vim-visual | 42 (106) | 153 | 237 | 218 | 367 | 274 (341) | highlight 1 | 3.64 |
| nvim-visual | 54 (278) | 188 | 308 | 186 | 347 | 312 (546) | highlight 2 | 3.48 |
| lazygit | 467 (4129) | 726 | 1086 | 693 | 1292 | 1071 (4794) | box 7, highlight 1, radio 1 | 1.55 |
| yazi | 297 (2134) | 522 | 759 | 701 | 1735 | 1761 (3728) | highlight 6 | 1.76 |
| helix | 51 (210) | 141 | 313 | 440 | 781 | 1149 (4323) | highlight 2 | 2.76 |
| btop | 902 (4575) | 993 | 1048 | 2803 | 4734 | 9702 (15660) |  | 1.10 |
| w3m | 24 (97) | 96 | 226 | 57 | 141 | 279 (355) | highlight 1 | 4.00 |
| opencode-palette | 113 (821) | 342 | 644 | 830 | 1467 | 2597 (6265) | highlight 1, key 3, region 3 | 3.03 |
| bash-ls | 537 (1237) | 614 | 686 | 540 | 741 | 718 (1436) |  | 1.14 |
| python-repl | 84 (191) | 119 | 229 | 87 | 157 | 276 (380) |  | 1.42 |
| adversarial-text | 49 (201) | 182 | 445 | 59 | 137 | 250 (400) | checkbox 2, highlight 1, key 2 | 3.71 |

median ratio to plain text (o200k): text 1.00, view 2.30, observe_json 4.54, styled_text 2.69, spans_json 5.88, vt 5.93

cl100k_base / o200k_base for the view: median 1.01

### Ground truth: the known selected item

| scenario | label | in a highlight | rarest-bg rule picks it | highlights | after key: moved to expected | old ref reported gone | plain text shows selection |
|---|---|---|---|---|---|---|---|
| fzf | apple | yes | yes | 1 | yes | yes | yes |
| dialog-radiolist | Apple | yes | no | 2 | yes | yes | no |
| whiptail-menu | First | yes | yes | 1 | yes | yes | no |
| htop | 589 | yes | no | 5 | yes | yes | no |
| mc | /.. | yes | no | 3 | yes | yes | no |
| mc-color | /.. | yes | no | 5 | yes | yes | no |
| vim-visual | line one | yes | yes | 1 | yes | kept (selection extends) | no |
| nvim-visual | line one | yes | no | 2 | yes | kept (selection extends) | no |
| lazygit | a.txt | yes | yes | 1 | yes | yes | yes |
| yazi | repo | yes | no | 6 | yes | yes | yes |

in a highlight 10/10; rule picks it 4/10; highlight moved (or extended) as expected after the key 10/10; plain text shows the selection 3/10

### After one key: what the agent reads (o200k tokens)

| scenario | key | full text again | text-row diff | view since_last | raw PTY bytes (tokens) |
|---|---|---|---|---|---|
| fzf | down | 32 | 5 | 65 | 2670 (386) |
| dialog-radiolist | down | 142 | 0 | 54 | 184 (146) |
| whiptail-menu | down | 101 | 0 | 55 | 60 (35) |
| htop | down | 803 | 0 | 90 | 296 (215) |
| mc | down | 771 | 11 | 109 | 162 (81) |
| mc-color | down | 771 | 11 | 109 | 187 (102) |
| vim-visual | j | 42 | 0 | 51 | 38 (25) |
| nvim-visual | j | 54 | 18 | 101 | 94 (74) |
| lazygit | down | 466 | 94 | 165 | 10954 (3387) |
| yazi | down | 281 | 96 | 244 | 477 (276) |
| w3m | tab | 24 | 0 | 29 | 120 (91) |

### Latency (median per scenario, then median over scenarios)

observe+render 1.24 ms (max 2.94), screen.get text 0.16 ms

