# R2 additions: a real browser for client tests, musl/cross targets for release builds, more corpus apps.
#   docker build -t atermon-dev:r2 -f dev/Dockerfile.r2 dev
FROM atermon-dev:r1
USER root
# Test image only: writable passwd so b.sh can name the host uid (screen calls getpwuid()).
# Apps that exercise mouse (w3m, mc), nested multiplexing (screen), Unicode-heavy TUIs (ncdu).
RUN chmod a+w /etc/passwd && apt-get update && apt-get install -y --no-install-recommends screen w3m ncdu musl-tools \
 && rm -rf /var/lib/apt/lists/*
# Static Linux release targets.
RUN RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo /opt/cargo/bin/rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl \
 && chmod -R a+rwX /opt/rustup /opt/cargo
# Headless Chromium for browser-client tests (Playwright pins the browser build).
ENV PLAYWRIGHT_BROWSERS_PATH=/opt/ms-playwright
RUN mkdir -p /opt/pw && cd /opt/pw && npm init -y >/dev/null && npm install playwright@1.57.0 2>&1 | tail -2 \
 && npx playwright install --with-deps chromium 2>&1 | tail -2 && chmod -R a+rX /opt/ms-playwright /opt/pw
ENV NODE_PATH=/opt/pw/node_modules
USER lab
