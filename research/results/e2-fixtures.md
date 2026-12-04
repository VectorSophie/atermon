## Spec fixtures: pass counts

| engine | pass |
|---|---|
| ghostty | 18/18 |
| alacritty | 17/18 |
| wezterm | 15/18 |
| xterm | 18/18 |
| xterm11 | 18/18 |
| vterm | 16/18 |
| avt | 17/18 |
| vt100 | 15/18 |
| pyte | 11/18 |

## Failures

- **fx-alt-1049-active** expected rows=['    ALT', ''] cursor=[0, 7] alt=True
  - ✗ wezterm: rows=['ALT', ''] cur=[0, 3] alt=True
  - ✗ vt100: rows=['ALT', ''] cur=[0, 3] alt=True
  - ✗ pyte: rows=['mainALT', ''] cur=[0, 7] alt=False
- **fx-alt-1049-restore** expected rows=['main', ''] cursor=[0, 4] alt=False
  - ✗ pyte: rows=['mainALT', ''] cur=[0, 7] alt=False
- **fx-alt-47-legacy** expected rows=['    ALT', ''] cursor=[0, 7] alt=True
  - ✗ alacritty: rows=['mainALT', ''] cur=[0, 7] alt=False
  - ✗ vterm: rows=['mainALT', ''] cur=[0, 7] alt=False
  - ✗ vt100: rows=['ALT', ''] cur=[0, 3] alt=True
  - ✗ pyte: rows=['mainALT', ''] cur=[0, 7] alt=False
- **fx-autowrap** expected rows=['0123456789', 'AB'] cursor=[1, 2] alt=False — all engines pass
- **fx-combining-acute** expected rows=['éx', ''] cursor=[0, 2] alt=False
  - ✗ avt: rows=['éx', ''] cur=[0, 3] alt=False
  - ✗ pyte: rows=['éx', ''] cur=[0, 2] alt=False
- **fx-cup-clamp** expected rows=['', ''] cursor=None alt=False
  - ✗ wezterm: rows=['', ''] cur=[3, 10] alt=False
- **fx-dec-graphics** expected rows=['┌──┐', ''] cursor=[0, 4] alt=False
  - ✗ vt100: rows=['lqqk', ''] cur=[0, 4] alt=False
  - ✗ pyte: rows=['lqqk', ''] cur=[0, 4] alt=False
- **fx-decsc-decrc** expected rows=['abXd', ''] cursor=[0, 3] alt=False — all engines pass
- **fx-decstbm-scroll** expected rows=['A', 'C'] cursor=[2, 1] alt=False — all engines pass
- **fx-dl** expected rows=['2', '3'] cursor=[0, 0] alt=False — all engines pass
- **fx-erase-line-right** expected rows=['ab', ''] cursor=[0, 2] alt=False — all engines pass
- **fx-ich** expected rows=['  abc', ''] cursor=[0, 0] alt=False — all engines pass
- **fx-il** expected rows=['1', ''] cursor=[1, 0] alt=False — all engines pass
- **fx-pending-wrap-then-cr** expected rows=['X123456789', ''] cursor=[0, 1] alt=False — all engines pass
- **fx-rep** expected rows=['aaaa', ''] cursor=[0, 4] alt=False
  - ✗ pyte: rows=['a', ''] cur=[0, 1] alt=False
- **fx-ris** expected rows=['', ''] cursor=[0, 0] alt=False
  - ✗ vterm: rows=['', ''] cur=[0, 0] alt=True
- **fx-tab** expected rows=['a       b', ''] cursor=[0, 9] alt=False — all engines pass
- **fx-wide-at-last-col-wraps** expected rows=['123456789', '한'] cursor=[1, 2] alt=False
  - ✗ wezterm: rows=['123456789한', ''] cur=[0, 9] alt=False
  - ✗ pyte: rows=['123456789한', ''] cur=[0, 10] alt=False

## Unicode clusters (no single correct answer): first row and cursor after `<cluster>X`

- **fx-emoji-skin-tone**
  - ghostty: '👍🏽X' cursor=[0, 5]
  - alacritty: '👍🏽X' cursor=[0, 5]
  - wezterm: '👍🏽X' cursor=[0, 3]
  - xterm: '👍🏽X' cursor=[0, 3]
  - xterm11: '👍🏽X' cursor=[0, 5]
  - vterm: '👍🏽X' cursor=[0, 5]
  - avt: '👍🏽X' cursor=[0, 5]
  - vt100: '👍🏽X' cursor=[0, 5]
  - pyte: '👍🏽X' cursor=[0, 5]
- **fx-emoji-vs16**
  - ghostty: '❤️X' cursor=[0, 2]
  - alacritty: '❤️X' cursor=[0, 2]
  - wezterm: '❤️X' cursor=[0, 2]
  - xterm: '❤️X' cursor=[0, 2]
  - xterm11: '❤️X' cursor=[0, 2]
  - vterm: '❤️X' cursor=[0, 2]
  - avt: '❤️X' cursor=[0, 3]
  - vt100: '❤️X' cursor=[0, 3]
  - pyte: '❤' cursor=[0, 1]
- **fx-emoji-zwj-family**
  - ghostty: '👨\u200d👩\u200d👧X' cursor=[0, 7]
  - alacritty: '👨\u200d👩\u200d👧X' cursor=[0, 7]
  - wezterm: '👨\u200d👩\u200d👧X' cursor=[0, 3]
  - xterm: '👨\u200d👩\u200d👧X' cursor=[0, 4]
  - xterm11: '👨\u200d👩\u200d👧X' cursor=[0, 7]
  - vterm: '👨\u200d👩\u200d👧X' cursor=[0, 7]
  - avt: '👨\u200d👩\u200d👧X' cursor=[0, 9]
  - vt100: '👨\u200d👩\u200d👧X' cursor=[0, 7]
  - pyte: '👨' cursor=[0, 2]
- **fx-flag**
  - ghostty: '🇰🇷X' cursor=[0, 5]
  - alacritty: '🇰🇷X' cursor=[0, 3]
  - wezterm: '🇰🇷X' cursor=[0, 3]
  - xterm: '🇰🇷X' cursor=[0, 3]
  - xterm11: '🇰🇷X' cursor=[0, 3]
  - vterm: '🇰🇷X' cursor=[0, 3]
  - avt: '🇰🇷X' cursor=[0, 3]
  - vt100: '🇰🇷X' cursor=[0, 3]
  - pyte: '🇰🇷X' cursor=[0, 3]
- **fx-keycap**
  - ghostty: '1⃣X' cursor=[0, 2]
  - alacritty: '1️⃣X' cursor=[0, 2]
  - wezterm: '1️⃣X' cursor=[0, 2]
  - xterm: '1️⃣X' cursor=[0, 2]
  - xterm11: '1️⃣X' cursor=[0, 2]
  - vterm: '1️⃣X' cursor=[0, 2]
  - avt: '1️⃣X' cursor=[0, 4]
  - vt100: '1️⃣X' cursor=[0, 3]
  - pyte: '1' cursor=[0, 1]
