# dream-games

A Cargo workspace monorepo hosting multiple independent 2D games, built under two distinct architectural patterns.

## Language

**Authoritative Game**:
A game whose simulation state (physics, rules, turn order) is owned and computed by a Rust server; a separate, non-Rust frontend only renders that state and sends player input over the wire. Example: air-hockey, blackjack.
_Avoid_: game (when the kind matters), backend game, server game

**Standalone Game**:
A game whose simulation state and rendering both live in a single Rust client built with Bevy, compiled to WebAssembly for the browser. Has no server dependency; single-player only until networking is deliberately added as a separate concern.
_Avoid_: game (when the kind matters), client game, rendering game

**Game Crate**:
A crate under `crates/` implementing exactly one Authoritative Game or Standalone Game. Distinguished from other game crates by its dependencies (axum vs. Bevy), not by its location in the workspace.

**Protocol Crate**:
`crates/shared` — holds wire-format types shared between an Authoritative Game's server and its external frontend (e.g. `Vec2`, `PuckState`). Scoped permanently to Authoritative Games; a Standalone Game must not depend on it, even after it gains networking.
_Avoid_: shared crate (ambiguous once Game Common Crate exists)

**Game Common Crate**:
`crates/game-common` (not yet created) — code shared across two or more Standalone Games (common Bevy components, systems, camera setup). Created only once a second Standalone Game actually needs to share code with the first; not built speculatively.
_Avoid_: shared crate (ambiguous with Protocol Crate)

**Classic Roguelike** (as opposed to a roguelite):
A Standalone Game with a strictly turn-based core loop (movement and combat both advance one discrete step at a time, not real-time), permadeath, and procedurally-generated dungeon levels on a grid. Distinguished from a roguelite (real-time action, run-based structure, meta-progression that persists across deaths) — this project is the former, never the latter.
_Avoid_: roguelike (ambiguous — always qualify as "classic" when the distinction from roguelite matters)
