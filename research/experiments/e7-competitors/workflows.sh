#!/bin/bash
# E7: same workflows through terminal-control 1.2.1 (termctrl) and agent-tty 0.5.0. Lab container, host uid.
# W1 python REPL round-trip (correctness + wall time per step)
# W2 htop + idle wait: result depends on redraw period (1.5 s) vs idle window, says nothing about readiness
# W3 bash running `sleep 3` silently (truth: busy -> "ready/idle" before 3 s is a false positive)
export PATH=/work/research/tools/bin:/work/research/tools/node/bin:$PATH HOME=/tmp/h TERM=xterm-256color
mkdir -p $HOME
ms() { date +%s%3N; }
step() { local t0=$(ms); "$@" >/tmp/out 2>&1; local rc=$?; echo "  $(( $(ms) - t0 ))ms rc=$rc :: $*"; }

echo "## termctrl $(termctrl --version 2>/dev/null)"
echo "W1"
step termctrl start py --cols 80 --rows 24 -- python3 -q
step termctrl wait py ">>>"  # rows are right-trimmed: a trailing space never matches (first run timed out)
step termctrl send py "text:6*7" enter
step termctrl wait py "42"
termctrl show py | grep -v '^\s*$' | head -5 | sed 's/^/    | /'
step termctrl stop py
echo "W2 (termctrl CLI has text waits only; driver mode has waitForIdle)"
echo "W3 bash sleep 3: text wait for the next prompt is the only CLI option"
step termctrl start sh --cols 80 --rows 24 -- bash --norc -i
step termctrl wait sh "$"
t0=$(ms); termctrl send sh "text:sleep 3; echo done" enter >/dev/null
step termctrl wait sh "done" --timeout 6000
echo "  ^ naive text wait: 'done' is in the ECHOED command line -> returns before the sleep ends ($(( $(ms) - t0 ))ms after send)"
termctrl send sh "text:sleep 3; echo \$((40+2))x" enter >/dev/null; t0=$(ms)
step termctrl wait sh "42x" --timeout 6000
echo "  ^ output-only marker: returned $(( $(ms) - t0 ))ms after send (truth >= 3000)"
step termctrl stop sh

echo "## agent-tty $(agent-tty --version 2>/dev/null)"
sid() { agent-tty create --json --cols 80 --rows 24 -- "$@" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['result']['sessionId'])"; }
echo "W1"
t0=$(ms); S=$(sid python3 -q); echo "  $(( $(ms) - t0 ))ms create -> $S"
step agent-tty wait "$S" --text ">>>" --timeout 5000
step agent-tty type "$S" "6*7" --append-newline
step agent-tty wait "$S" --text "42" --timeout 5000
agent-tty snapshot "$S" --format text | grep -v '^\s*$' | head -5 | sed 's/^/    | /'
step agent-tty destroy "$S"
echo "W2 htop (redraws every 1.5 s), --idle-ms 1000: shows idle waits depend on redraw period vs window, not readiness"
S=$(sid htop)
step agent-tty wait "$S" --idle-ms 1000 --timeout 5000
step agent-tty wait "$S" --screen-stable-ms 1000 --timeout 5000
step agent-tty destroy "$S"
echo "W3 bash sleep 3, --idle-ms 500 (truth: busy for 3 s; returning in <3 s is a false 'ready')"
S=$(sid bash --norc -i)
step agent-tty wait "$S" --idle-ms 300 --timeout 5000
agent-tty type "$S" "sleep 3; echo \$((40+2))x" --append-newline >/dev/null; t0=$(ms)
step agent-tty wait "$S" --idle-ms 500 --timeout 5000
echo "  ^ idle wait returned $(( $(ms) - t0 ))ms after send (truth: busy until >= 3000)"
step agent-tty wait "$S" --text "42x" --timeout 5000
echo "  ^ output-marker wait returned $(( $(ms) - t0 ))ms after send"
step agent-tty destroy "$S"
