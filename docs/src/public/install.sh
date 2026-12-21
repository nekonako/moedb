#!/bin/sh
# moedb installer — grabs the matching binary from the latest GitHub release.
#
# Usage:
#   curl -fsSL https://nekonako.github.io/moedb/install.sh | sh
#
# Env vars:
#   MOEDB_VERSION      install a specific tag (e.g. v0.1.0); default: latest
#   MOEDB_INSTALL_DIR  where to put the binary; default: ~/.local/bin
#   DRY_RUN=1        print what would happen without downloading

set -eu

REPO="nekonako/moedb"
API="https://api.github.com/repos/${REPO}/releases"
INSTALL_DIR="${MOEDB_INSTALL_DIR:-$HOME/.local/bin}"

say() { printf '%s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

command -v curl  >/dev/null 2>&1 || die "curl is required"
command -v tar   >/dev/null 2>&1 || die "tar is required"
command -v uname >/dev/null 2>&1 || die "uname is required"

OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)

case "$OS:$ARCH" in
  linux:x86_64)                TARGET="x86_64-unknown-linux-gnu" ;;
  darwin:arm64|darwin:aarch64) TARGET="aarch64-apple-darwin" ;;
  darwin:x86_64)               TARGET="x86_64-apple-darwin" ;;
  *)                           die "unsupported platform: $OS/$ARCH (build from source instead)" ;;
esac

TAG="${MOEDB_VERSION:-}"
if [ -z "$TAG" ]; then
  TAG=$(curl -fsSL "$API/latest" \
    | grep -m1 '"tag_name"' \
    | sed -E 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/')
fi
[ -n "$TAG" ] || die "could not determine release tag (is github.com reachable?)"

URL="https://github.com/${REPO}/releases/download/${TAG}/moedb-${TAG}-${TARGET}.tar.gz"

say "moedb ${TAG} (${TARGET})"

if [ "${DRY_RUN:-0}" = "1" ]; then
  say "dry-run: would download $URL"
  exit 0
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

say "downloading ${URL}"
curl -fsSL -o "$TMP/moedb.tar.gz" "$URL"

# best-effort checksum verification (skipped when no sha256 tool exists)
if command -v sha256sum >/dev/null 2>&1; then
  SUM="sha256sum"
elif command -v shasum >/dev/null 2>&1; then
  SUM="shasum -a 256"
else
  SUM=""
fi
if [ -n "$SUM" ] && curl -fsSL -o "$TMP/sums" "${URL}.sha256" 2>/dev/null; then
  WANT=$(awk '{print $1; exit}' "$TMP/sums")
  GOT=$($SUM "$TMP/moedb.tar.gz" | awk '{print $1; exit}')
  [ "$WANT" = "$GOT" ] || die "checksum mismatch for $URL"
fi

tar xzf "$TMP/moedb.tar.gz" -C "$TMP"

mkdir -p "$INSTALL_DIR"
if install -m 0755 "$TMP/moedb" "$INSTALL_DIR/moedb" 2>/dev/null; then
  :
else
  cp "$TMP/moedb" "$INSTALL_DIR/moedb" && chmod 0755 "$INSTALL_DIR/moedb"
fi

say "installed: ${INSTALL_DIR}/moedb"
case ":$PATH:" in
  *":${INSTALL_DIR}:"*) ;;
  *) say "note: ${INSTALL_DIR} is not on your PATH — add it to run moedb directly" ;;
esac
