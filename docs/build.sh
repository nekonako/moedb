#!/bin/sh
# Format + regenerate the project map, build, then build the docs site.
# Preview locally with:  mdbook serve docs
set -eu
cd "$(dirname "$0")/.."

cargo fmt 2>/dev/null || echo "note: cargo fmt unavailable here (rustup toolchain?); skipped" >&2
python3 .tools/gen_map.py

if [ -z "${MDBOOK:-}" ]; then
  if command -v mdbook >/dev/null 2>&1; then MDBOOK=mdbook
  elif [ -x .cargo/bin/mdbook ]; then MDBOOK=.cargo/bin/mdbook
  elif [ -x .clanker/.cargo/bin/mdbook ]; then MDBOOK=.clanker/.cargo/bin/mdbook
  elif [ -x "$HOME/.cargo/bin/mdbook" ]; then MDBOOK="$HOME/.cargo/bin/mdbook"
  else echo "mdbook not found (install: cargo install mdbook, or drop the binary in .cargo/bin/)" >&2; exit 1; fi
fi
"$MDBOOK" build docs
echo "done -> docs/book/index.html"
