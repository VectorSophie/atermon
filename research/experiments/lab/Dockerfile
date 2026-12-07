# Atermon R0 lab image: a disposable Linux box with a representative set of
# CLI/TUI applications plus the toolchains needed to build terminal engines.
# Build:  docker build -t atermon-lab:r0 research/experiments/lab
# Run:    docker run --rm -it -v "$PWD":/work atermon-lab:r0
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8 LC_ALL=C.UTF-8 TZ=UTC
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates curl wget git build-essential pkg-config cmake xz-utils unzip file \
      bash zsh fish tmux screen dtach expect asciinema ttyd \
      vim neovim emacs-nox nano \
      htop btop \
      fzf dialog whiptail \
      sqlite3 gdb lldb python3 python3-pip python3-venv ipython3 \
      mc ranger nnn \
      jq ripgrep less man-db \
      nethack-console vttest \
      libvterm-dev libvterm-bin \
      nodejs npm golang-go \
      procps psmisc strace time \
 && rm -rf /var/lib/apt/lists/*

# Rust toolchain (pinned) for alacritty_terminal / wezterm-term / vt100 / avt experiments.
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain 1.93.0

# Zig: 0.15.2 for the libghostty-vt Rust crate 0.2.x, 0.17.1 for libghostty-vt 1.0 (C ABI).
RUN for z in 0.15.2 0.17.1; do curl -sSfL https://ziglang.org/download/$z/zig-x86_64-linux-$z.tar.xz | tar -xJ -C /opt; done \
 && ln -s /opt/zig-x86_64-linux-0.15.2/zig /usr/local/bin/zig \
 && ln -s /opt/zig-x86_64-linux-0.17.1/zig /usr/local/bin/zig17

# Node 24 (agent-tty requires >=24; Ubuntu 24.04 ships 18).
ARG NODE=24.11.1
RUN curl -sSfL https://nodejs.org/dist/v${NODE}/node-v${NODE}-linux-x64.tar.xz | tar -xJ -C /opt \
 && for b in node npm npx; do ln -s /opt/node-v${NODE}-linux-x64/bin/$b /usr/local/bin/$b; done

# Release binaries not packaged in Ubuntu 24.04 (pinned versions).
ARG LAZYGIT=0.44.1 GUM=0.14.5 BOTTOM=0.10.2 HELIX=24.07 YAZI=0.4.2
RUN set -eux; cd /tmp; \
  curl -sSfL https://github.com/jesseduffield/lazygit/releases/download/v${LAZYGIT}/lazygit_${LAZYGIT}_Linux_x86_64.tar.gz | tar -xz lazygit && mv lazygit /usr/local/bin/; \
  curl -sSfL https://github.com/charmbracelet/gum/releases/download/v${GUM}/gum_${GUM}_Linux_x86_64.tar.gz | tar -xz && mv gum_*/gum /usr/local/bin/ && rm -rf gum_*; \
  curl -sSfL https://github.com/ClementTsang/bottom/releases/download/${BOTTOM}/bottom_x86_64-unknown-linux-gnu.tar.gz | tar -xz btm && mv btm /usr/local/bin/; \
  curl -sSfL https://github.com/helix-editor/helix/releases/download/${HELIX}/helix-${HELIX}-x86_64-linux.tar.xz | tar -xJ -C /opt && ln -s /opt/helix-${HELIX}-x86_64-linux/hx /usr/local/bin/hx; \
  curl -sSfL -o y.zip https://github.com/sxyazi/yazi/releases/download/v${YAZI}/yazi-x86_64-unknown-linux-gnu.zip && unzip -q y.zip && mv yazi-x86_64-unknown-linux-gnu/yazi /usr/local/bin/ && rm -rf y.zip yazi-*

RUN pip3 install --break-system-packages pyte==0.8.2 pexpect==4.9.0 textual==0.86.3 prompt_toolkit==3.0.48 rich==13.9.4

RUN useradd -m lab && mkdir /work && chown lab /work
USER lab
WORKDIR /work
