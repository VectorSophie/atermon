#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Install atermon from GitHub releases into ~/.local/bin, verifying the SHA-256 checksum.
#   curl -fsSL https://github.com/VectorSophie/atermon/releases/download/TAG/install.sh | sh
# env: ATERMON_VERSION (tag; default: the release this script came from, or `latest` from a checkout),
#      ATERMON_BIN_DIR, ATERMON_BASE_URL (mirror)
set -eu
REPO=VectorSophie/atermon
VERSION=${ATERMON_VERSION:-latest}
BIN_DIR=${ATERMON_BIN_DIR:-$HOME/.local/bin}
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) t=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) t=aarch64-unknown-linux-musl ;;
  Darwin-arm64) t=aarch64-apple-darwin ;;
  Darwin-x86_64) t=x86_64-apple-darwin ;;
  *) echo "atermon: no prebuilt binary for $(uname -s) $(uname -m); see README for building from source" >&2; exit 1 ;;
esac
if [ -n "${ATERMON_BASE_URL:-}" ]; then base=$ATERMON_BASE_URL
elif [ "$VERSION" = latest ]; then base=https://github.com/$REPO/releases/latest/download
else base=https://github.com/$REPO/releases/download/$VERSION
fi
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
for f in "atermon-$t.tar.gz" SHA256SUMS; do curl -fsSL -o "$tmp/$f" "$base/$f"; done
cd "$tmp"
grep " atermon-$t.tar.gz\$" SHA256SUMS >want
if command -v sha256sum >/dev/null; then sha256sum -c want >/dev/null; else shasum -a 256 -c want >/dev/null; fi ||
  { echo "atermon: checksum mismatch for atermon-$t.tar.gz" >&2; exit 1; }
tar xzf "atermon-$t.tar.gz"
mkdir -p "$BIN_DIR"
cp atermon "$BIN_DIR/atermon.new" && chmod 755 "$BIN_DIR/atermon.new" && mv "$BIN_DIR/atermon.new" "$BIN_DIR/atermon"
echo "installed $("$BIN_DIR/atermon" --version) to $BIN_DIR/atermon"
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) echo "note: $BIN_DIR is not on your PATH" ;; esac
