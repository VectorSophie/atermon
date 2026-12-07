#!/bin/bash
# E7: install competitors into /work/research/tools (inside the lab container, as the host uid).
# Versions pinned to what R0 examined; see research/notes/competitor-analysis.md.
set -x
T=/work/research/tools; mkdir -p $T/bin; export HOME=/tmp/h; mkdir -p $HOME
export CARGO_HOME=/work/research/.cargo-home PATH=$T/bin:$T/node/bin:$PATH

# anomalyco/terminal-control 1.2.1 (needs Rust >=1.93, Zig 0.15.2 on PATH as `zig`)
[ -x $T/bin/termctrl ] || cargo install --locked --root $T terminal-control@1.2.1 2>&1 | tail -5

# coder/agent-tty 0.5.0 (Node >=24; optional native @coder/libghostty-vt-node)
[ -x $T/node/bin/agent-tty ] || npm install -g --prefix $T/node agent-tty@0.5.0 2>&1 | tail -5

# microsoft/tui-test 0.1.1 CLI release binary
if [ ! -x $T/bin/tui-test ]; then
  url=$(curl -sSf https://api.github.com/repos/microsoft/tui-test/releases/tags/0.1.1 | python3 -c "import json,sys; a=[x['browser_download_url'] for x in json.load(sys.stdin)['assets'] if 'linux' in x['name'] and ('x86_64' in x['name'] or 'amd64' in x['name']) and x['name'].endswith(('.tar.gz','.tgz','.zip'))]; print(a[0] if a else '')")
  echo "tui-test asset: $url"
  [ -n "$url" ] && (cd /tmp && curl -sSfL "$url" -o tt.pkg && (tar xzf tt.pkg 2>/dev/null || unzip -oq tt.pkg) && find /tmp -maxdepth 3 -type f -name tui-test -exec cp {} $T/bin/ \;)
fi

# montanaflynn/headless-terminal (Go + cgo libghostty via CMake FetchContent; upstream pins a ghostty needing zig 0.16)
if [ ! -x $T/bin/ht ]; then
  rm -rf /tmp/hlt && git clone -q https://github.com/montanaflynn/headless-terminal /tmp/hlt && cd /tmp/hlt && git checkout -q 92993b2cc09c3081af384ce5c683b2f448349d37
  (make build 2>&1 || true) | tail -8
  find /tmp/hlt -maxdepth 3 -type f -name ht -perm -u+x -exec cp {} $T/bin/ \;
fi
ls -la $T/bin $T/node/bin 2>/dev/null
termctrl --version; agent-tty --version; tui-test --version; ht --version 2>&1 | head -2
