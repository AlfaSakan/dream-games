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

### Titah Senja

**Titah Senja** (working title):
A Standalone Game — a fixed-path, grid-placement tower defense set in the fictional war-torn Nusantara-inspired kingdom of Suryanagari. Also names the in-story decree (see **Titah Senja (decree)**) that gives the game its narrative climax.
_Avoid_: the game (fine informally, but prefer the title when disambiguating from the in-story decree)

**Suryanagari**:
The fictional Nusantara-inspired kingdom defended by the player in Titah Senja. Not historically tied to a real Indonesian kingdom. Its era is defined by ongoing regional warfare between neighboring human kingdoms — the backdrop that lets Kerajaan Lembayung's early agents (Pasukan Bayangan) operate in Babak I unnoticed, indistinguishable from ordinary wartime raids.
_Avoid_: the kingdom (ambiguous once other kingdoms are mentioned in dialogue/lore)

**Wira**:
The player's protagonist in Titah Senja — a rakyat jelata (commoner) orphan of unknown parentage who rises through Rank and is ultimately granted the Titah Senja (decree), leading Suryanagari's defense against the Babak III coalition. His parentage is a deliberate, permanent mystery: never resolved in the story, so his rise reads as earned rather than owed to hidden lineage. Also the game's hero unit — placed and repositioned on the map by the player, with automatic, cooldown-based attacks that grow with his Rank, distinct from the passive, fixed Tower Archetypes.
_Avoid_: the hero, the player character (when Wira specifically is meant)

**Tower Archetype**:
A category of placeable, passive defense structure in Titah Senja, distinguished by combat role (DPS, status-effect, AoE/splash, support/buff, sniper, or ultimate/aura), the Rank at which it unlocks, and a 3-tier upgrade path. Distinct from Wira, who is player-directed and mobile rather than a fixed emplacement.
_Avoid_: tower type, turret

**Titah Senja (decree)**:
The Raja of Suryanagari's decree granting Wira command of the kingdom's defense, issued at the onset of Babak V under dual pressure: Panglima Baskara's death leaving the post vacant, and the Babak V reveal that Sang Kelam has allied Kerajaan Lembayung with Suryanagari's former human rivals. A narrative payoff layered on top of Wira's normal Rank progression (Prajurit → Kopral → Kapten → Komandan across Babak I–IV) rather than a replacement for it — Titah Senja marks the climax, not the start, of his rise, and is only possible because both his track record and the succession crisis line up at once.
_Avoid_: the decree (ambiguous outside context), the game (when the in-story object specifically is meant)

**Kerajaan Lembayung**:
The siluman (mythological) kingdom antagonist of Titah Senja — has coexisted alongside the human kingdoms for generations under an old truce keeping the two worlds separate. Exploits the chaos of Suryanagari-era regional warfare to break that truce: covert raids while disguised (Babak I–II), open attacks once revealed (Babak III–IV), then an alliance with Suryanagari's former human rivals — the Babak V twist — for the final coalition assault.
_Avoid_: the siluman kingdom (fine informally, but prefer the name once introduced)

**Sang Kelam**:
Raja of Kerajaan Lembayung and Titah Senja's final antagonist. Not a reawakened ancient evil — a ruler exploiting the human kingdoms' wartime weakness for territorial opportunity. Orchestrates the Babak V coalition (Kerajaan Lembayung plus Suryanagari's former human rivals) as the story's late twist, not a slow buildup — Babak II–IV escalation is Kerajaan Lembayung acting alone.
_Avoid_: the villain, the final boss (when Sang Kelam specifically is meant)

**Panglima Baskara**:
Suryanagari's veteran commander before Wira. Recruits Wira in Babak I and becomes his mentor through Babak III. Dies in Babak IV fighting Arwah Gentayangan, creating the succession vacancy that — combined with Wira's track record — leads to the Titah Senja in Babak V.
_Avoid_: the old panglima, the previous commander

**Pasukan Bayangan**:
Kerajaan Lembayung's disguised agents in Babak I–II — appear as ordinary human bandits/militia, indistinguishable from the era's routine wartime raiding. Revealed as Kerajaan Lembayung's forces at the Babak II→III turn, after which they are called Prajurit Lembayung.
_Avoid_: Pasukan Senja (retired term — clashed with Titah Senja's decree meaning), bandits/rebels (once their true allegiance is known in-story)

**Prajurit Lembayung**:
Kerajaan Lembayung's soldiers once their presence is no longer disguised, from Babak III onward — the same force previously operating as Pasukan Bayangan in Babak I–II.
_Avoid_: siluman soldiers (generic; prefer the name)

**Siluman Liar**:
Minor, feral siluman creatures fighting under Kerajaan Lembayung's banner from Babak III onward — distinct from Prajurit Lembayung (organized soldiers) by being fast/swarming rather than disciplined, giving Babak III–IV a second enemy archetype that isn't just a human-shaped unit.
_Avoid_: siluman soldiers, monsters

**Prajurit Rival**:
Ordinary human soldiers from a neighboring kingdom, fought in Babak I–II as part of the regional wartime backdrop — genuinely unrelated to Kerajaan Lembayung at that point in the story. The same unit returns in Babak V as Prajurit Koalisi, once that kingdom allies with Sang Kelam: a deliberate callback, not a new enemy introduced without setup.
_Avoid_: enemy soldiers (generic; prefer the name to preserve the Babak I–II vs. V distinction)

**Prajurit Koalisi**:
Prajurit Rival's identity from Babak V onward, once their kingdom joins Sang Kelam's coalition against Suryanagari. Same unit, recontextualized — not a new design.
_Avoid_: coalition soldiers, rival soldiers (once allied, "rival" no longer fits)

**Rank**:
Wira's meta-progression tier — Prajurit, Kopral, Kapten, Komandan, then Panglima — advanced once per Babak completed (5 Babak, 5 Rank). Each Rank unlocks new Tower Archetypes and/or upgrades to Wira's automatic attack, tying narrative progression and gameplay progression to the same axis. Distinct from the Titah Senja (decree), which is a separate narrative beat layered on top at Babak V rather than a sixth Rank.
_Avoid_: level (ambiguous with dungeon/stage level), title

**Babak**:
A campaign chapter/act in Titah Senja. Titah Senja ships 5: Babak I (Prajurit — disguised Pasukan Bayangan raids among ordinary wartime skirmishes), Babak II (Kopral — Pasukan Bayangan escalates, still disguised), Babak III (Kapten — Kerajaan Lembayung's presence revealed as Prajurit Lembayung, Siluman Liar introduced), Babak IV (Komandan — further escalation, Panglima Baskara dies fighting Arwah Gentayangan), Babak V (Panglima, then granted the Titah Senja — Sang Kelam's coalition of Kerajaan Lembayung and former human rivals, Sang Kelam as final boss).
_Avoid_: chapter, act, campaign stage
