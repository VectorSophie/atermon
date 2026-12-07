#!/bin/bash
# Run inside the lab container from this directory.
set -e
[ -d ghostty-src ] || git clone -q --depth 1 --branch vt-1.0.2 https://github.com/ghostty-org/ghostty ghostty-src
gcc -O2 -o vterm vterm.c -lvterm
ZIG_GLOBAL_CACHE_DIR=/work/research/.zig-cache zig17 build -Doptimize=ReleaseFast
cp zig-out/bin/ghostty ./ghostty-bin
