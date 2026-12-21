# Architecture

> How moedb is wired internally. Not needed to use the app — see the
> [User Guide](../intro.md) for that.

## The Elm / TEA loop

State transitions flow in one direction:

```text
KeyEvent / Tick / Async Result
  -> keymap::map(&State, KeyEvent) -> Vec<Action>
  -> update::update(&mut State, Action) -> Vec<Effect>   (pure, sync, testable)
  -> effect::spawn(Effect, ...)                          (ONLY async boundary)
  -> mpsc::UnboundedSender<Action> -> back to update()
```

`update` is pure and fully unit-testable: given a state and an action it
returns the next state plus effects; nothing I/O-related happens there.
`effect::spawn` is the single async boundary — everything that touches
the network, the filesystem, or a database goes through it, and results
come back as `Action`s on the channel.

## Layers

| Layer            | Responsibility                                            | Rule                                |
|------------------|-----------------------------------------------------------|-------------------------------------|
| `src/database/`  | connection traits, errors, values, export, driver adapters | **no UI dependency**                |
| `src/state/`     | pure application state                                    | no I/O                              |
| `src/update/`    | pure state transitions (the Elm `update` function)         | no I/O, fully tested                |
| `src/ui/`        | stateless rendering with ratatui                          | reads state, never mutates it       |
| `src/effect.rs`, `src/action.rs`, `src/keymap.rs` | async boundary, input actions, key mappings | —                          |

Driver adapters live under `src/database/adapters/` (`postgres/`,
`redis/`) behind the shared connection traits — that is what makes more
drivers pluggable.

## Where to look next

- [Project Map](../generated/project_map.md) — every module, type, and
  function with line ranges and a dependency tree.
- [Contributing](./contributing.md) — conventions, building, testing.