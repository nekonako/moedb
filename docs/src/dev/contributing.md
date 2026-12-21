# Contributing

> Practical notes for working on the moedb codebase and this docs site.

## Source layout

- `src/database/` — connection traits, errors, values, export,
  driver adapters (`adapters/postgres/`, `adapters/redis/`).
- `src/state/` — pure application state.
- `src/update/` — pure state transitions (the Elm `update` function).
- `src/ui/` — stateless rendering (screens, views, dialogs).
- `src/effect.rs`, `src/action.rs`, `src/keymap.rs` — the async
  boundary, input actions, and key mappings.

See [Architecture](./architecture.md) for the rules each layer follows.

## Conventions

- **Zero warnings.** `cargo build` and `cargo test` must be clean before
  finishing any change.
- **Pure update core.** Keep `update/` free of I/O; anything async goes
  through `effect.rs` and returns as an `Action`.
- **Fail-closed SQL classification.** The safety modes must never allow
  a write through in a mode that forbids it — when in doubt, reject.
- **Honest degradation.** Adapters without a capability (e.g. Redis
  transactions) must surface that to the user instead of faking it.

## Build & test

```sh
cargo build
cargo test
cargo fmt
```

## Project map & docs site

The [Project Map](../generated/project_map.md) is generated — never edit
it by hand:

```sh
python3 tools/gen_map.py        # regenerates docs/src/generated/project_map.md
./docs/build.sh                  # cargo fmt + regenerate map + vitepress build
```

The site is [VitePress](https://vitepress.dev/) (needs Node.js >= 18).
User-facing chapters live in `docs/src/`; developer chapters in
`docs/src/dev/`. Nav and sidebar are defined in
`docs/.vitepress/config.mts`; the site palette (derived from the sayuri
neovim colorscheme) lives in `docs/.vitepress/theme/custom.css`.
Build output goes to `docs/.vitepress/dist/` (gitignored).
Preview while writing with:

```sh
cd docs && npm install   # first time only
npm run dev             # hot reload at http://localhost:5173/moedb/
```

We don't ship a pre-commit hook — every developer wires theirs up
however they like. If you want the map to stay fresh automatically,
your hook just needs to run the generator and stage the result, e.g.:

```sh
python3 tools/gen_map.py && git add docs/src/generated/project_map.md
```