#!/bin/sh
# Format + regenerate the project map, build, then build the docs site.
# Preview locally with:  cd docs && npm run dev
set -eu
cd "$(dirname "$0")/.."

cargo fmt 2>/dev/null || echo "note: cargo fmt unavailable here (rustup toolchain?); skipped" >&2
python3 tools/gen_map.py

if ! command -v npm >/dev/null 2>&1; then
  echo "npm not found — install Node.js (>= 18) to build the docs site" >&2
  exit 1
fi
if [ ! -d docs/node_modules ]; then
  echo "installing docs dependencies…" >&2
  npm --prefix docs ci --no-fund --no-audit
fi
npm --prefix docs run build
echo "done -> docs/.vitepress/dist/index.html"
