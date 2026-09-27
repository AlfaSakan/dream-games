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

**Reward Card**:
One of three randomly offered, mutually exclusive choices presented to the player on reaching the staircase, before descending to the next depth. Its effect is run-scoped: it resets on death along with the rest of the run, consistent with Classic Roguelike permadeath (never carries across deaths — that would make this a roguelite).
_Avoid_: card (alone, ambiguous outside this context), perk, loot

**Rarity Tier**:
One of Common, Rare, Super Rare, or Legendary, rolled independently for each Reward Card slot when the offer is generated. Scales that card's effect magnitude (a Legendary roll of the same card is stronger than a Common roll). Its odds also shift toward higher tiers as dungeon depth increases, so both "how strong" and "how often" grow with depth.
_Avoid_: tier or level alone (ambiguous with dungeon depth), rank

**Stat-Modifier Card**:
A Reward Card that permanently raises one of the player's existing combat stats (max HP, damage range, or hit chance) for the rest of the run. Repeated picks of the same stat stack.
_Avoid_: buff card, upgrade

**Skill Card**:
A Reward Card that grants a new Active Skill (must be manually invoked; has a cooldown) or Passive Skill (triggers automatically on a condition, e.g. taking or dealing damage). Unique per run — once owned, a Skill Card is excluded from future offers rather than stacking.
_Avoid_: ability card, perk card

**Enemy Archetype**:
A category of enemy distinguished by stats (HP, damage), glyph, name, and the dungeon depth at which it starts appearing. Named "Archetype" rather than "Type" because some Enemy Archetypes also diverge in combat behavior (e.g. a ranged attack, or damage reduction), not just stats — the movement algorithm (pathfinding chase) is shared by all of them.
_Avoid_: enemy type, enemy species, monster
