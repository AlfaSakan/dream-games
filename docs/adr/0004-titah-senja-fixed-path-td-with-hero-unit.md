# Titah Senja is a fixed-path tower defense with an active hero unit, not a pure tower defense

`titah-senja` (a new Standalone Game) commits to the traditional fixed-path/grid-placement tower defense model — enemies follow a level-authored path, towers occupy discrete grid cells beside it — deliberately not the maze/open-placement model where tower placement blocks and reroutes the path. On top of that, Wira (the protagonist) is also a player-directed hero unit on the map with active, cooldown-based skills that scale with his Rank, alongside the passive Tower Archetypes.

This was a deliberate choice, not the default reading of "tower defense": a maze-placement model would need pathfinding recomputed on every tower placement/removal, which is substantially more simulation complexity than a level-authored fixed path. The hero unit is likewise an addition beyond a "pure" tower defense (where the player only ever places/upgrades structures) — added specifically so the game's narrative throughline (a commoner's rise through Rank to the Titah Senja) has a direct gameplay expression, not just cutscene framing. Switching either model later (to maze-placement, or removing the hero unit) is a core-loop rework, not a tweak, so this is recorded to stop a future contributor from "simplifying" `titah-senja` into a pure fixed-path-only tower defense on the assumption that's what was intended, or reintroducing maze-placement on the assumption it's the more "standard" TD model.

## Consequences

- No dynamic pathfinding/path-blocking logic is needed for towers; enemy paths are level data, not computed from tower placement.
- Wira needs his own ECS representation (position, active skill state/cooldowns, Rank-gated skill unlocks) distinct from and interacting with Tower Archetype entities (e.g. buffing them, as with Menara Gamelan's role) — this is not optional scope, it's load-bearing for the game's premise.
- If a maze-placement mode or a purely passive (hero-less) mode is wanted later, it should be a new Game Crate or a clearly separate mode, not a rework of `titah-senja`'s core loop.
