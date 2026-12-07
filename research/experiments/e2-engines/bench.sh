#!/bin/bash
# Throughput + peak RSS: replay ~64 MiB of concatenated real-app output (all E1 traces, repeated) through each engine once.
# Scrollback defaults differ per engine (see report), so RSS is indicative only.
set -u
B=../../results/e2-bin; O=../../results/e2-bench; mkdir -p "$O"
[ -f $B/big.stream ] || python3 - "$B" <<'PY'
import glob, struct, sys
B = sys.argv[1]; data = b""
for f in sorted(glob.glob(B + "/*.bin")):
    b = open(f, "rb").read(); i = 0
    while i + 5 <= len(b):
        n = struct.unpack("<I", b[i+1:i+5])[0]
        if b[i:i+1] == b"o": data += b[i+5:i+5+n]
        i += 5 + n
reps = (64 << 20) // len(data) + 1
big = data * reps
with open(B + "/big.stream", "wb") as f:
    for k in range(0, len(big), 65536):
        c = big[k:k+65536]; f.write(b"o" + struct.pack("<I", len(c)) + c)
    f.write(b"m" + struct.pack("<I", 5) + b"final")
print("big.stream bytes:", len(big))
PY
# ENGINES env var selects a subset, e.g. ENGINES="xterm" bash bench.sh
for pair in "alacritty=rust/target/release/alacritty" "vt100=rust/target/release/vt100" "avt=rust/target/release/avt" "wezterm=rust/target/release/wezterm" "ghostty=c/ghostty-bin" "vterm=c/vterm" "xterm=node node/xterm.js" "pyte=python3 pyte_adapter.py"; do
  n=${pair%%=*}; e=${pair#*=}
  [ -n "${ENGINES:-}" ] && [[ " $ENGINES " != *" $n "* ]] && continue
  for i in 1 2 3; do /usr/bin/time -f "%M %e" -o "$O/$n.time.$i" $e $B/big.stream 120 40 1 > "$O/$n.out.$i" 2>/dev/null; done
  python3 -c "
import json,sys
r=[ (json.load(open('$O/$n.out.%d'%i))['feed_ns'], open('$O/$n.time.%d'%i).read().split()) for i in (1,2,3)]
ns=sorted(x[0] for x in r)[1]; rss=max(int(x[1][0]) for x in r)
print('$n', 'median_feed_s=%.2f'%(ns/1e9), 'MBps=%.1f'%(64*1.048576/(ns/1e9)), 'maxRSS_MiB=%.0f'%(rss/1024))"
done | tee -a "$O/summary.txt"
