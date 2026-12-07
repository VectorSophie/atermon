#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# usage: r1build.sh <cargo args...>   (runs inside ~/atermon-lab/r1 on the lab host)
cd "$HOME/atermon-lab/r1" || exit 1
exec docker run --rm --init --user "$(id -u):$(id -g)" -e HOME=/tmp/h \
  -e CARGO_HOME=/work/r1/.cargo-home -e CARGO_TARGET_DIR=/work/r1/target \
  -e GHOSTTY_SOURCE_DIR=/ghostty-src -e ZIG_GLOBAL_CACHE_DIR=/work/r1/.zig-cache \
  -e ATERMON_TEST_TMP=/tmp/w \
  -v "$HOME/atermon-lab/r1:/work/r1" \
  -v "$HOME/atermon-lab/experiments/e2-engines/c/ghostty-src:/ghostty-src" \
  -w /work/r1 atermon-dev:r2 sh -c 'id -un >/dev/null 2>&1 || echo "u:x:$(id -u):$(id -g)::/tmp/h:/bin/sh" >>/etc/passwd; mkdir -p /tmp/h/bin /tmp/w && ln -sf /usr/local/bin/zig17 /tmp/h/bin/zig && export PATH=/tmp/h/bin:$PATH && "$@"' sh "$@"
