# Atermon dev/test image: build toolchain + the R0 app corpus.
# Base: research/experiments/lab/Dockerfile (build it first as atermon-lab:r0).
#   docker build -t atermon-lab:r0 research/experiments/lab
#   docker build -t atermon-dev:r1 dev
FROM atermon-lab:r0
USER root
# libghostty-vt crate needs Rust >= 1.96; pin the stable current at R1 start.
RUN RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo /opt/cargo/bin/rustup toolchain install 1.100.1 --profile minimal -c clippy,rustfmt \
 && RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo /opt/cargo/bin/rustup default 1.100.1 \
 && chmod -R a+rwX /opt/rustup /opt/cargo
# Ordinary CLIs and extra corpus apps used by R1 compatibility tests.
RUN apt-get update && apt-get install -y --no-install-recommends git ripgrep jq curl tig nnn bat man-db \
 && rm -rf /var/lib/apt/lists/*
# Coding-agent CLIs: only their offline start-up/login screens are exercised (no accounts, no paid calls).
RUN npm install -g --prefix /usr/local @openai/codex opencode-ai @google/gemini-cli @anthropic-ai/claude-code 2>&1 | tail -3 || true
USER lab
