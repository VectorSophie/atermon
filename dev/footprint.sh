#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Experiment F: footprint of a release build. Usage (in atermon-dev): sh dev/footprint.sh LABEL "CARGO_FEATURE_FLAGS"
# Prints one JSON line: binary size, dependency count, incremental build time, daemon start latency, idle RSS, listeners.
set -e
label=$1; flags=$2
t0=$(date +%s.%N); cargo build -q --release -p atermon $flags; t1=$(date +%s.%N)
bin=target/release/atermon; size=$(stat -c %s $bin)
deps=$(cargo tree -q -p atermon -e normal --prefix none $flags | sed 's/ (\*)//' | sort -u | wc -l)
export ATERMON_SOCKET=/tmp/fp-$$/s; mkdir -p /tmp/fp-$$
s0=$(date +%s%N); $bin ls >/dev/null; s1=$(date +%s%N)
s2=$(date +%s%N); $bin ls >/dev/null; s3=$(date +%s%N)
pid=$(pgrep -n -f "atermon daemon" || pgrep -n atermon)
rss=$(awk '/VmRSS/{print $2}' /proc/$pid/status)
$bin run -d -n sh -- sh >/dev/null; sleep 0.3
rss1=$(awk '/VmRSS/{print $2}' /proc/$pid/status)
tcp=$(cat /proc/$pid/net/tcp /proc/$pid/net/tcp6 2>/dev/null | awk 'NR>1 && $4=="0A"' | wc -l)
$bin shutdown >/dev/null 2>&1 || true
printf '{"label":"%s","flags":"%s","build_s":%.1f,"binary_bytes":%s,"deps":%s,"cold_start_ms":%d,"warm_call_ms":%d,"daemon_rss_kb":%s,"rss_one_session_kb":%s,"tcp_listeners":%s}\n' \
  "$label" "$flags" $(awk "BEGIN{print $t1 - $t0}") $size $deps $(( (s1-s0)/1000000 )) $(( (s3-s2)/1000000 )) $rss $rss1 $tcp
