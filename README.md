# dream-games

A Cargo workspace monorepo hosting multiple independent 2D games, built under two
distinct architectural patterns. See [CONTEXT.md](CONTEXT.md) for the project's
domain vocabulary and [docs/adr](docs/adr) for architectural decisions.

## Architectural patterns

- **Authoritative Game** — simulation state (physics, rules, turn order) is owned
  and computed by a Rust server (axum); a separate, non-Rust frontend only renders
  that state and sends player input over the wire. Examples: `air-hockey`, `blackjack`.
- **Standalone Game** — simulation and rendering both live in a single Rust client
  built with Bevy, compiled to WebAssembly for the browser. No server dependency.
  Example: `crypt-crawler`.

## Crates

| Crate | Kind | Description |
|---|---|---|
| `crates/shared` | Protocol | Wire-format types shared between an Authoritative Game's server and its frontend |
| `crates/air-hockey` | Authoritative Game | |
| `crates/blackjack` | Authoritative Game | |
| `crates/crypt-crawler` | Standalone Game | Classic turn-based roguelike |
| `crates/titah-senja` | Standalone Game | Fixed-path, grid-placement tower defense |
| `crates/_template-standalone-game` | Scaffold | Template for creating new Standalone Games via `just new-game` |

## Getting started

This project uses [`just`](https://github.com/casey/just) as its task runner.

```sh
# Run a game (dispatches to cargo run or a Trunk dev server based on the game's kind)
just run <game>

# Fast-iteration dev loop
just dev <game>

# Build a game for release
just build <game>

# Scaffold a new Standalone Game from the template
just new-game <name>
```

Standard Cargo commands also work against the workspace, e.g. `cargo check --workspace`,
`cargo test --workspace`.

## Issue tracking

Issues live as GitHub issues in this repo (via the `gh` CLI). See
[docs/agents/issue-tracker.md](docs/agents/issue-tracker.md).
