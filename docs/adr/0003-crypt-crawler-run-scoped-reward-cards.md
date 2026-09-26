# crypt-crawler reward cards are run-scoped, not persistent meta-progression

Reaching the staircase now offers the player 3 random Reward Cards (stat buffs or new active/passive skills), one of which they pick before descending. These effects reset completely on death along with the rest of the run.

The alternative — letting some or all rewards persist across deaths — was rejected because it would reclassify crypt-crawler as a roguelite under this repo's own definition (see ADR 0002 and `CONTEXT.md`'s Classic Roguelike / roguelite distinction), which explicitly turns on the presence or absence of cross-death meta-progression. Reversing this later means either breaking that classification or building a separate persistence layer, so it's recorded here rather than left implicit.

Each Reward Card slot also rolls its Rarity Tier independently at offer time and scales that roll's effect magnitude, rather than rarity being a fixed property of the card template. This was chosen so every template (e.g. "+damage", "Dash") can appear at any power level instead of needing near-duplicate templates per tier.
