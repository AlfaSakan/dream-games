# crypt-crawler is a classic roguelike, not a roguelite

`crypt-crawler` (the first Standalone Game built on the `just new-game` scaffolding from issue #1) implements the traditional/classic roguelike model: strictly turn-based movement and combat, permadeath with no persistence, and procedurally-generated dungeon levels — deliberately not the modern "roguelite" model (real-time action, run-based structure, meta-progression that survives death), which is what "roguelike" more often means in current usage.

This was a deliberate choice, not the default reading of the word: a roguelite would need real-time movement/animation systems, a meta-progression/unlock system, and a persistent save across runs — all substantially more architecture than the turn-based, single-run, no-persistence model chosen here. Switching from one to the other later is a rewrite of the core loop and save model, not a tweak, so this is recorded to stop a future contributor from "fixing" `crypt-crawler` into a roguelite on the assumption that's what was intended.

## Consequences

- No real-time input handling, animation interpolation, or timing-based systems are needed — input is fully synchronous with turn resolution.
- No meta-progression, unlock, or persistent-save system exists or is planned; death always returns to a fresh run.
- If a roguelite is wanted later, it should be a new Game Crate, not a rework of `crypt-crawler`.
