#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Teach Atermon an operation by doing it once, then reuse it with other values, without a model.
# Needs fzf. Runs in a throwaway directory with its own daemon and profile store; prints each command.
set -e
exec 2>&1
A=${ATERMON_BIN:-atermon}
W=$(mktemp -d)
export ATERMON_SOCKET="$W/socket" ATERMON_APPS="$W/apps" FZF_DEFAULT_OPTS="--reverse --height 12" FZF_DEFAULT_COMMAND=ls
cd "$W" && mkdir files && cd files && touch alpha.txt bravo.md charlie.py delta.log echo.json foxtrot.csv
run() { printf '\n$ %s\n' "$*"; "$@"; }

run $A run -d -n pick -- fzf
$A wait pick --text "6/6" >/dev/null
run $A observe pick --detail outline
run $A learn pick                                 # start recording
run $A send pick down down up down down           # the demonstration: wander to delta.log, then Enter
run $A send pick enter
run $A learn pick --stop --app fzf --op pick --param item=delta.log --description "pick a file"
run $A profile trust fzf --yes
run $A run -d -n again -- fzf                     # a new session; the list is the same
$A wait again --text "6/6" >/dev/null
run $A fzf pick bravo.md --session again          # another value: the op navigates, it does not replay
run $A show again                                 # fzf printed the choice as it exited
run $A run -d -n third -- fzf
$A wait third --text "6/6" >/dev/null
run $A fzf pick zulu.txt --session third || true  # not in the list: fails, and says whether anything was sent
$A shutdown >/dev/null
