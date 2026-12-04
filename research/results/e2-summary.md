## Screen agreement with cross-engine majority (visible rows, right-trimmed)

| engine | rows match | cursor match | VT round-trip ok | throughput MB/s (all traces) |
|---|---|---|---|---|
| ghostty | 75/75 | 75/75 | 75/75 | 79.9 |
| alacritty | 75/75 | 74/75 | n/a | 92.7 |
| wezterm | 75/75 | 74/75 | n/a | 23.9 |
| xterm | 73/75 | 73/75 | 63/75 | 3.0 |
| xterm11 | 75/75 | 73/75 | 63/75 | 2.9 |
| vterm | 73/75 | 75/75 | n/a | 54.1 |
| avt | 75/75 | 75/75 | 75/75 | 128.4 |
| vt100 | 72/75 | 73/75 | 75/75 | 92.7 |
| pyte | 57/75 | 60/75 | n/a | 1.5 |

## Divergences from majority (voters only)

- **btop/running** `vterm`: 1 rows differ; e.g. row 19: majority `'│             ⢀⣀│▼ 0 Byte/s       │││                                 '` vs `'│             ⢀⣀�▼ 0 Byte/s       │││                                 '`
- **btop/updated** `vterm`: 1 rows differ; e.g. row 19: majority `'│             ⣀⣀│▼ 0 Byte/s       │││                                 '` vs `'│             ⣀⣀�▼ 0 Byte/s       │││                                 '`
- **dialog/menu** `vt100`: 15 rows differ; e.g. row 4: majority `'              ┌────────────────────────────────────────────────┐'` vs `'              lqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqk'`
- **dialog/toggled** `vt100`: 15 rows differ; e.g. row 4: majority `'              ┌────────────────────────────────────────────────┐'` vs `'              lqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqk'`
- **dialog/final** `vt100`: 15 rows differ; e.g. row 4: majority `'              ┌────────────────────────────────────────────────┐'` vs `'              lqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqk'`

## Snapshot sizes per checkpoint (bytes)

| trace/mark | plain text | ghostty VT | ghostty native | xterm.js serialize | avt dump | vt100 formatted |
|---|---|---|---|---|---|---|
| bash/sgr | 76 | 5732 | 1234 | 91 | 153 | 113 |
| bash/unicode | 234 | 5890 | 2170 | 253 | 327 | 275 |
| bash/scrolled | 50 | 6101 | 2423 | 105 | 286 | 127 |
| bash/wrapped | 210 | 6273 | 2598 | 263 | 438 | 285 |
| bash/final | 215 | 6277 | 2612 | 265 | 429 | 289 |
| bottom/running | 3462 | 9770 | 9172 | 3380 | 1884 | 3397 |
| bottom/final | 0 | 5647 | 9172 | 0 | 72 | 30 |
| btop/running | 3078 | 18717 | 9856 | 8131 | 6702 | 8127 |
| btop/updated | 3078 | 18717 | 9856 | 8131 | 6702 | 8127 |
| btop/final | 0 | 5647 | 9064 | 0 | 72 | 30 |
| dialog/menu | 1524 | 10430 | 9208 | 2351 | 1512 | 1653 |
| dialog/toggled | 1524 | 10430 | 9208 | 2351 | 1512 | 1653 |
| dialog/final | 1524 | 10428 | 9208 | 2347 | 1519 | 1645 |
| emacs/opened | 340 | 6281 | 2996 | 599 | 767 | 550 |
| emacs/final | 0 | 5647 | 2718 | 0 | 72 | 30 |
| fzf/list | 372 | 8288 | 9154 | 2544 | 845 | 2548 |
| fzf/filtered | 947 | 9014 | 9190 | 3108 | 1474 | 3081 |
| fzf/picked | 11 | 5658 | 9219 | 21 | 99 | 45 |
| fzf/final | 11 | 5658 | 9219 | 21 | 99 | 45 |
| gdb/output | 159 | 5849 | 1581 | 194 | 264 | 214 |
| gdb/final | 164 | 5845 | 1585 | 199 | 261 | 220 |
| gum-choose/menu | 96 | 6070 | 1595 | 380 | 427 | 388 |
| gum-choose/moved | 76 | 6055 | 1535 | 365 | 407 | 373 |
| gum-choose/final | 4 | 5651 | 1161 | 12 | 49 | 36 |
| gum-input/empty | 37 | 5889 | 1401 | 237 | 154 | 250 |
| gum-input/typed | 46 | 5889 | 1401 | 237 | 163 | 250 |
| gum-input/final | 32 | 5679 | 1189 | 41 | 77 | 64 |
| helix/opened | 103 | 8505 | 9154 | 2197 | 556 | 2203 |
| helix/space-menu | 2200 | 10699 | 9190 | 3757 | 2832 | 3764 |
| helix/final | 0 | 5647 | 9172 | 0 | 72 | 35 |
| htop/running | 1391 | 11452 | 7224 | 4020 | 4300 | 3913 |
| htop/moved | 1391 | 11452 | 7224 | 4020 | 4300 | 3913 |
| htop/final | 0 | 5647 | 6904 | 0 | 72 | 30 |
| ipython/evaluated | 96 | 6126 | 1703 | 380 | 429 | 374 |
| ipython/completion-menu | 201 | 6339 | 2233 | 563 | 629 | 518 |
| ipython/final | 348 | 6607 | 2747 | 732 | 792 | 746 |
| lazygit/opened | 2644 | 9323 | 8692 | 3222 | 1835 | 3189 |
| lazygit/files-panel | 2756 | 9249 | 8426 | 3264 | 1613 | 3230 |
| lazygit/final | 0 | 5647 | 1366 | 0 | 72 | 30 |
| less/opened | 853 | 6533 | 2276 | 927 | 1042 | 937 |
| less/searched | 867 | 6738 | 4165 | 1071 | 1088 | 1062 |
| less/final | 0 | 5647 | 4164 | 0 | 72 | 30 |
| mc/opened | 2373 | 9862 | 8594 | 2835 | 1944 | 2842 |
| mc/moved | 2373 | 9862 | 8594 | 2835 | 1944 | 2842 |
| mc/final | 2373 | 9862 | 8594 | 2835 | 1944 | 2842 |
| nethack/intro | 253 | 5910 | 1620 | 279 | 420 | 298 |
| nethack/after-pick | 392 | 5904 | 1802 | 273 | 409 | 292 |
| nethack/map | 643 | 5937 | 2201 | 336 | 575 | 340 |
| nethack/final | 643 | 5936 | 2201 | 336 | 574 | 339 |
| node-repl/evaluated | 97 | 5796 | 1306 | 133 | 204 | 160 |
| node-repl/final | 103 | 5801 | 1311 | 146 | 210 | 167 |
| nvim/opened | 101 | 6211 | 1806 | 221 | 371 | 276 |
| nvim/help | 1198 | 7134 | 4790 | 1450 | 1321 | 1444 |
| nvim/final | 0 | 5647 | 4789 | 0 | 72 | 35 |
| python-repl/evaluated | 88 | 5737 | 1247 | 104 | 189 | 134 |
| python-repl/final | 88 | 5737 | 1247 | 112 | 189 | 136 |
| ranger/opened | 178 | 6150 | 1978 | 330 | 588 | 320 |
| ranger/final | 0 | 5647 | 1978 | 0 | 72 | 30 |
| sqlite3/box-table | 405 | 6062 | 2003 | 438 | 513 | 460 |
| sqlite3/final | 411 | 6059 | 2008 | 444 | 511 | 467 |
| textual-demo/opened | 1884 | 14271 | 9852 | 5530 | 4065 | 5483 |
| textual-demo/final | 1884 | 14271 | 9852 | 5530 | 4065 | 5483 |
| tmux-nested/single | 114 | 5818 | 1739 | 213 | 401 | 173 |
| tmux-nested/split | 1097 | 6219 | 4568 | 431 | 745 | 441 |
| tmux-nested/final | 15 | 5662 | 1381 | 24 | 95 | 47 |
| vim/opened | 116 | 7805 | 8199 | 1841 | 404 | 1825 |
| vim/inserted | 139 | 7712 | 8055 | 1765 | 405 | 1753 |
| vim/vsplit | 1050 | 8225 | 8723 | 2145 | 1001 | 2124 |
| vim/final | 0 | 5647 | 8549 | 0 | 72 | 30 |
| whiptail/menu | 1112 | 8285 | 9100 | 1590 | 1031 | 1530 |
| whiptail/moved | 1112 | 8284 | 9100 | 1590 | 1032 | 1533 |
| whiptail/final | 1 | 5648 | 8781 | 1 | 81 | 31 |
| yazi/opened | 1360 | 7242 | 6553 | 1070 | 1620 | 1054 |
| yazi/moved | 1360 | 7242 | 6553 | 1070 | 1620 | 1054 |
| yazi/final | 49 | 5697 | 6553 | 49 | 131 | 84 |
