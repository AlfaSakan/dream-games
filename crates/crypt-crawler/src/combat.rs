use std::collections::VecDeque;

use rand::Rng;

use crate::game::{Enemy, GameState, HIT_CHANCE, Position, Status, reset_flash_fields};
use crate::rewards::{
    DASH_COOLDOWN, DASH_DISTANCE, LIFESTEAL_MAGNITUDE, OwnedSkill, RANGED_ATTACK_COOLDOWN,
    RANGED_ATTACK_RANGE, RarityTier, SkillCard, THORNS_MAGNITUDE, apply_reward_pick,
    generate_reward_offer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    Move(Direction),
    /// Picks the offered `GameState::reward_offer` slot at this index (0/1/2,
    /// matching the 1/2/3 keys). Only meaningful while `status` is
    /// `Status::ChoosingReward` — a no-op otherwise, and a no-op for an
    /// out-of-range index.
    PickReward(usize),
    /// Uses an owned active skill (`SkillCard::RangedAttack`/`Dash`) in
    /// `Direction`, consuming a turn exactly like `Move` does. A no-op if
    /// `skill` isn't owned, or if its cooldown hasn't reached zero yet — no
    /// turn is consumed, no cooldown ticks, and enemies don't act. "Arming"
    /// which skill a subsequent direction key triggers is Bevy-side input
    /// state, not represented here — see `main.rs`'s `ArmedSkill` resource.
    UseSkill(SkillCard, Direction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Every direction, in the order pathfinding and line-scans iterate them.
    /// x-axis first preserves the old `step_toward`'s tie-break toward x, so a
    /// chase down a wide-open room looks the same as it always did.
    pub(crate) const ALL: [Direction; 4] = [
        Direction::Right,
        Direction::Left,
        Direction::Up,
        Direction::Down,
    ];

    pub(crate) fn delta(self) -> (i32, i32) {
        match self {
            Direction::Up => (0, 1),
            Direction::Down => (0, -1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        }
    }
}

/// Rolls a hit-chance check, then a damage-range roll on hit. Returns the
/// damage rolled — 0 on a miss — without applying it anywhere, so callers can
/// mitigate it first (see `damage_enemy`).
fn roll_attack(min_damage: i32, max_damage: i32, hit_chance: f64, rng: &mut impl Rng) -> i32 {
    if rng.gen_bool(hit_chance) {
        rng.gen_range(min_damage..=max_damage)
    } else {
        0
    }
}

/// Rolls an attack (see `roll_attack`) and applies it to `target_hp`. Only
/// used against the player — every hit an *enemy* takes goes through
/// `damage_enemy` instead, so archetype damage reduction can never be skipped.
fn resolve_attack(
    target_hp: &mut i32,
    min_damage: i32,
    max_damage: i32,
    hit_chance: f64,
    rng: &mut impl Rng,
) -> i32 {
    let damage = roll_attack(min_damage, max_damage, hit_chance, rng);
    *target_hp -= damage;
    damage
}

/// The single funnel through which an enemy's `hp` is ever reduced by an
/// attack: applies `EnemyArchetype::damage_reduction` (Warlord's 30%, 0% for
/// everyone else) and returns the damage that actually landed. Every incoming
/// hit routes through here — the player's melee bump, their Ranged Attack, and
/// a Thorns reflect — so "flat reduction on all incoming hits" can't be
/// silently bypassed by a future fourth damage source.
fn damage_enemy(enemy: &mut Enemy, rolled_damage: i32) -> i32 {
    let mitigated = rolled_damage - scale_damage(rolled_damage, enemy.archetype.damage_reduction());
    enemy.hp -= mitigated;
    mitigated
}

/// Resolves the player's attack against `enemy` using the player's own
/// damage/hit-chance stats, then applies Lifesteal (if owned) to `player_hp`,
/// capped at `state.player_max_hp`. Shared by the melee bump-attack in
/// `resolve_turn` and `apply_ranged_attack`, so both attack paths stay in
/// sync with any future change to on-hit effects.
fn apply_player_attack_on_enemy(
    state: &GameState,
    enemy: &mut Enemy,
    player_hp: &mut i32,
    player_healed: &mut i32,
    rng: &mut impl Rng,
) {
    let rolled = roll_attack(
        state.player_min_damage,
        state.player_max_damage,
        state.player_hit_chance,
        rng,
    );
    enemy.damage_taken = damage_enemy(enemy, rolled);
    if let Some(rarity) = owned_skill_rarity(&state.owned_skills, SkillCard::Lifesteal) {
        let healed = scale_damage(enemy.damage_taken, LIFESTEAL_MAGNITUDE[rarity.index()]);
        let before = *player_hp;
        *player_hp = (*player_hp + healed).min(state.player_max_hp);
        *player_healed += *player_hp - before;
    }
}

/// Rarity of `skill` in `owned_skills`, or `None` if not owned.
fn owned_skill_rarity(owned_skills: &[OwnedSkill], skill: SkillCard) -> Option<RarityTier> {
    owned_skills
        .iter()
        .find(|owned| owned.skill == skill)
        .map(|owned| owned.rarity)
}

/// Rounds `damage * percentage` to the nearest whole HP amount.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // damage is a small counter, far below f64's mantissa
fn scale_damage(damage: i32, percentage: f64) -> i32 {
    (f64::from(damage) * percentage).round() as i32
}

/// The first tile of a shortest orthogonal path from `from` to `to` over
/// walkable terrain, or `None` when no such path exists (or `from == to`).
///
/// This replaced a greedy one-axis `step_toward`, which proposed exactly one
/// tile per turn and gave up if it was blocked — so an enemy wedged into a
/// wall corner, or nose-to-nose with another enemy, froze forever instead of
/// going around. BFS always finds a way around terrain if one exists.
///
/// Only terrain blocks the search: other enemies are ignored here, because
/// they move every turn and a shared corridor would otherwise read as a dead
/// end. The caller re-checks occupancy before committing to the step, so two
/// enemies still never stack (see `resolve_enemy_phase_and_end_of_turn`).
///
/// Recomputed from scratch every turn, deliberately: this runs once per
/// keypress over a grid of ~1.3k tiles, so caching would only add a staleness
/// bug surface.
fn bfs_step_toward(state: &GameState, from: Position, to: Position) -> Option<Position> {
    if from == to {
        return None;
    }

    #[allow(clippy::cast_sign_loss)] // grid positions are bounds-checked before indexing
    let index_of = |pos: Position| (pos.y * state.width + pos.x) as usize;

    // Flooding outward from the *target* rather than the enemy means the
    // distances are already "steps remaining to the player", so the next step
    // is just the neighbour one closer — no path to reconstruct.
    let mut steps_to_target = vec![u32::MAX; state.tiles.len()];
    steps_to_target[index_of(to)] = 0;
    let mut queue = VecDeque::from([to]);
    let mut reached_from = false;

    while let Some(pos) = queue.pop_front() {
        if pos == from {
            reached_from = true;
            break;
        }
        let distance = steps_to_target[index_of(pos)];
        for direction in Direction::ALL {
            let (dx, dy) = direction.delta();
            let neighbour = Position {
                x: pos.x + dx,
                y: pos.y + dy,
            };
            if !state.is_walkable(neighbour) {
                continue;
            }
            let idx = index_of(neighbour);
            if steps_to_target[idx] == u32::MAX {
                steps_to_target[idx] = distance + 1;
                queue.push_back(neighbour);
            }
        }
    }

    if !reached_from {
        return None;
    }

    // A neighbour exactly one step closer to the target is on a shortest path.
    // BFS layering guarantees every such tile was finalized before `from` was
    // popped, so the search can stop at `from` rather than flooding the grid.
    let distance = steps_to_target[index_of(from)];
    let shortest_steps: Vec<Position> = Direction::ALL
        .into_iter()
        .filter_map(|direction| {
            let (dx, dy) = direction.delta();
            let neighbour = Position {
                x: from.x + dx,
                y: from.y + dy,
            };
            (state.is_walkable(neighbour)
                && steps_to_target[index_of(neighbour)].saturating_add(1) == distance)
                .then_some(neighbour)
        })
        .collect();

    // Several tiles can be equally close; prefer one no living enemy is
    // standing on, so two enemies converging across open ground peel apart
    // instead of the later-indexed one stalling behind the earlier one every
    // turn. Falls back to the first shortest step when they're all occupied
    // (a single-file corridor, where there genuinely is no way around) — the
    // caller's occupancy check then leaves that enemy in place, as before.
    let is_occupied = |tile: Position| {
        state
            .enemies
            .iter()
            .any(|enemy| enemy.hp > 0 && enemy.position == tile)
    };
    shortest_steps
        .iter()
        .copied()
        .find(|step| !is_occupied(*step))
        .or_else(|| shortest_steps.first().copied())
}

/// Dispatches one player action against the current `status`: a `Move`
/// while `Playing` resolves a full turn (see `resolve_turn`); a `PickReward`
/// while `ChoosingReward` resolves the offer (see `apply_reward_pick`); a
/// `UseSkill` while `Playing` resolves a skill-use turn (see
/// `resolve_skill_turn`). Any other combination — including every action
/// once the run has ended (`Died`) — is a no-op, returned unchanged aside
/// from resetting the per-turn flash fields (`player_damage_taken`,
/// `Enemy::damage_taken`).
pub fn step(state: &GameState, action: PlayerAction, rng: &mut impl Rng) -> GameState {
    match (state.status, action) {
        (Status::ChoosingReward, PlayerAction::PickReward(slot)) => apply_reward_pick(state, slot),
        (Status::Playing, PlayerAction::Move(direction)) => resolve_turn(state, direction, rng),
        (Status::Playing, PlayerAction::UseSkill(skill, direction)) => {
            resolve_skill_turn(state, skill, direction, rng)
        }
        _ => {
            let mut unchanged = state.clone();
            reset_flash_fields(&mut unchanged);
            unchanged
        }
    }
}

/// Decrements every owned active skill's remaining cooldown by 1, floored at
/// 0. Called exactly once per resolved turn — from both `resolve_turn` and
/// `resolve_skill_turn` — so cooldowns tick down regardless of which action
/// the player took.
fn tick_active_skill_cooldowns(state: &mut GameState) {
    for (_, remaining) in &mut state.active_skill_cooldowns {
        *remaining = remaining.saturating_sub(1);
    }
}

/// Resolves one full turn: the player attempts to move one tile — moving
/// into the (living) enemy's tile bump-attacks it instead of moving — then,
/// if still alive, the enemy takes its turn: it moves one tile toward the
/// player, or bump-attacks the player if that step would land on them.
/// Movement into a wall or out of bounds leaves the mover in place.
///
/// Once the player's HP reaches zero or below, `status` becomes `Died`; if
/// the player reaches the staircase, `status` becomes `ChoosingReward` and a
/// fresh `reward_offer` is rolled for the current `depth`. A same-turn kill
/// takes precedence over reaching the staircase — permadeath is terminal
/// even if the player reached the stairs before the enemy's counterattack
/// landed.
fn resolve_turn(state: &GameState, direction: Direction, rng: &mut impl Rng) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);
    tick_active_skill_cooldowns(&mut next);

    let (dx, dy) = direction.delta();
    let candidate = Position {
        x: state.player.x + dx,
        y: state.player.y + dy,
    };

    // Positions are kept distinct by placement/movement rules, so at most
    // one living enemy can occupy `candidate`.
    if let Some(enemy) = next
        .enemies
        .iter_mut()
        .find(|enemy| enemy.hp > 0 && enemy.position == candidate)
    {
        apply_player_attack_on_enemy(
            state,
            enemy,
            &mut next.player_hp,
            &mut next.player_healed,
            rng,
        );
    } else if state.is_walkable(candidate) {
        next.player = candidate;
    }

    resolve_enemy_phase_and_end_of_turn(state, &mut next, rng);
    next
}

/// Resolves an active-skill-use turn: applies the skill's direct effect
/// (Ranged Attack's line-scan attack, or Dash's move-with-passthrough),
/// resets that skill's cooldown to its rarity-scaled value, ticks every
/// owned active skill's cooldown by 1, then runs the same enemy phase and
/// end-of-turn checks as a `Move` turn (see `resolve_enemy_phase_and_end_of_turn`).
///
/// A no-op — state cloned with flash fields reset, but no cooldown tick and
/// no enemy phase — if `skill` isn't owned, or if it's still on cooldown:
/// using a skill before it's ready has no effect at all rather than
/// double-triggering or wasting the player's turn.
fn resolve_skill_turn(
    state: &GameState,
    skill: SkillCard,
    direction: Direction,
    rng: &mut impl Rng,
) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);

    let Some(rarity) = owned_skill_rarity(&state.owned_skills, skill) else {
        return next;
    };
    let ready = state
        .active_skill_cooldowns
        .iter()
        .find(|(owned_skill, _)| *owned_skill == skill)
        .is_some_and(|(_, remaining)| *remaining == 0);
    if !ready {
        return next;
    }

    tick_active_skill_cooldowns(&mut next);

    match skill {
        SkillCard::RangedAttack => apply_ranged_attack(state, &mut next, direction, rarity, rng),
        SkillCard::Dash => apply_dash(&mut next, direction, rarity),
        SkillCard::Thorns | SkillCard::Lifesteal => {
            unreachable!("passive skills are never armed/used via UseSkill")
        }
    }

    if let Some(entry) = next
        .active_skill_cooldowns
        .iter_mut()
        .find(|(owned_skill, _)| *owned_skill == skill)
    {
        entry.1 = match skill {
            SkillCard::RangedAttack => RANGED_ATTACK_COOLDOWN[rarity.index()],
            SkillCard::Dash => DASH_COOLDOWN[rarity.index()],
            SkillCard::Thorns | SkillCard::Lifesteal => unreachable!(),
        };
    }

    resolve_enemy_phase_and_end_of_turn(state, &mut next, rng);
    next
}

/// Scans from the player's position in `direction`, up to a rarity-scaled
/// range, for the first living enemy — stopping early at a wall or the grid
/// edge — and resolves an attack against it using the player's own
/// damage/hit-chance stats, exactly like the melee bump-attack in
/// `resolve_turn`. No effect if no enemy is found within range.
fn apply_ranged_attack(
    state: &GameState,
    next: &mut GameState,
    direction: Direction,
    rarity: RarityTier,
    rng: &mut impl Rng,
) {
    let (dx, dy) = direction.delta();
    let range = RANGED_ATTACK_RANGE[rarity.index()];
    let mut pos = state.player;
    let mut traveled = state.player;
    for _ in 0..range {
        pos = Position {
            x: pos.x + dx,
            y: pos.y + dy,
        };
        if !state.is_walkable(pos) {
            break;
        }
        traveled = pos;
        if let Some(enemy) = next
            .enemies
            .iter_mut()
            .find(|enemy| enemy.hp > 0 && enemy.position == pos)
        {
            apply_player_attack_on_enemy(
                state,
                enemy,
                &mut next.player_hp,
                &mut next.player_healed,
                rng,
            );
            next.ranged_attack_target = Some(pos);
            return;
        }
    }
    if traveled != state.player {
        next.ranged_attack_target = Some(traveled);
    }
}

/// Moves the player up to a rarity-scaled distance in `direction`, stopping
/// at the first wall (or grid edge). Passes through a living enemy's tile
/// without dealing or taking damage — that tile doesn't count against the
/// distance budget — but only when the tile beyond it is clear (walkable and
/// not itself occupied by another living enemy); otherwise the dash stops
/// just short of the enemy. Without this lookahead, an enemy sitting right
/// in front of a wall would strand the player on the enemy's own tile,
/// handing it a free, undodgeable bump-attack in the very same turn's enemy
/// phase — contradicting "without dealing or taking damage."
fn apply_dash(next: &mut GameState, direction: Direction, rarity: RarityTier) {
    let (dx, dy) = direction.delta();
    let mut distance_remaining = DASH_DISTANCE[rarity.index()];
    let from = next.player;
    let mut pos = next.player;
    while distance_remaining > 0 {
        let candidate = Position {
            x: pos.x + dx,
            y: pos.y + dy,
        };
        if !next.is_walkable(candidate) {
            break;
        }
        let is_enemy_tile = |tile: Position| {
            next.enemies
                .iter()
                .any(|enemy| enemy.hp > 0 && enemy.position == tile)
        };
        if is_enemy_tile(candidate) {
            let beyond = Position {
                x: candidate.x + dx,
                y: candidate.y + dy,
            };
            if !next.is_walkable(beyond) || is_enemy_tile(beyond) {
                break; // no room to land past the enemy: stop short of it
            }
            pos = candidate; // pass through without consuming the distance budget
            continue;
        }
        pos = candidate;
        distance_remaining -= 1;
    }
    next.player = pos;
    next.dash_trail = Some((from, pos));
}

/// Decrements every enemy's ranged-attack cooldown by 1, floored at 0. Called
/// once at the top of the enemy phase — i.e. once per resolved turn, exactly
/// like `tick_active_skill_cooldowns` does for the player — and before any
/// enemy acts, so an enemy that fires this turn still waits its full cooldown.
fn tick_enemy_ranged_cooldowns(next: &mut GameState) {
    for enemy in &mut next.enemies {
        enemy.ranged_cooldown = enemy.ranged_cooldown.saturating_sub(1);
    }
}

/// Fires the enemy at `index`'s ranged attack at the player, if it has one,
/// it's off cooldown, and the player is cardinally aligned within range with
/// a clear line. Returns whether it fired — a shot replaces that enemy's move
/// for the turn.
///
/// The scan mirrors the player's `apply_ranged_attack`: one tile at a time in
/// a cardinal direction, stopping at the first wall or grid edge. It also
/// stops on another living enemy, so an ally standing in the way blocks the
/// shot rather than the Stalker shooting through (or into) it — there is no
/// friendly fire.
fn try_enemy_ranged_attack(next: &mut GameState, index: usize, rng: &mut impl Rng) -> bool {
    let enemy = next.enemies[index];
    let Some((range, cooldown)) = enemy.archetype.ranged_attack() else {
        return false;
    };
    if enemy.ranged_cooldown > 0 {
        return false;
    }

    let has_line_to_player = Direction::ALL.into_iter().any(|direction| {
        let (dx, dy) = direction.delta();
        let mut pos = enemy.position;
        for _ in 0..range {
            pos = Position {
                x: pos.x + dx,
                y: pos.y + dy,
            };
            if !next.is_walkable(pos) {
                return false;
            }
            if pos == next.player {
                return true;
            }
            if next
                .enemies
                .iter()
                .any(|other| other.hp > 0 && other.position == pos)
            {
                return false;
            }
        }
        false
    });
    if !has_line_to_player {
        return false;
    }

    let (min_damage, max_damage) = enemy.archetype.damage_range();
    let damage = resolve_attack(&mut next.player_hp, min_damage, max_damage, HIT_CHANCE, rng);
    next.player_damage_taken += damage;
    next.enemies[index].ranged_cooldown = cooldown;
    // Deliberately no Thorns reflect: Thorns is a counter-attack against
    // whatever is in melee range, and a shot from four tiles away isn't that.
    true
}

/// Runs the enemy phase and end-of-turn checks shared by every turn
/// regardless of which `PlayerAction` resolved it: each living enemy either
/// fires a ranged attack (archetypes that have one — see
/// `try_enemy_ranged_attack`), bump-attacks the player, or takes one step
/// along the BFS path toward them, in vector order (an enemy won't step onto a
/// tile another living enemy already occupies this turn, checked against the
/// in-progress `next.enemies`, not the pre-turn snapshot — so earlier-indexed
/// enemies get de facto priority); then checks death (`Status::Died`) and
/// staircase arrival (`Status::ChoosingReward` + a fresh `reward_offer`), with
/// death taking precedence over a same-turn staircase arrival.
fn resolve_enemy_phase_and_end_of_turn(
    state: &GameState,
    next: &mut GameState,
    rng: &mut impl Rng,
) {
    tick_enemy_ranged_cooldowns(next);

    for i in 0..next.enemies.len() {
        if next.enemies[i].hp <= 0 {
            continue;
        }
        if try_enemy_ranged_attack(next, i, rng) {
            continue;
        }
        let from = next.enemies[i].position;
        // No path to the player at all (sealed off by terrain) means no move
        // this turn — the same outcome as a blocked step.
        let Some(enemy_move) = bfs_step_toward(next, from, next.player) else {
            continue;
        };
        if enemy_move == next.player {
            let (min_damage, max_damage) = next.enemies[i].archetype.damage_range();
            let damage =
                resolve_attack(&mut next.player_hp, min_damage, max_damage, HIT_CHANCE, rng);
            next.player_damage_taken += damage;
            if let Some(rarity) = owned_skill_rarity(&state.owned_skills, SkillCard::Thorns) {
                let rolled = scale_damage(damage, THORNS_MAGNITUDE[rarity.index()]);
                let reflected = damage_enemy(&mut next.enemies[i], rolled);
                // Accumulates rather than overwrites: this enemy may already
                // carry damage_taken from the player's own bump-attack
                // earlier this same turn.
                next.enemies[i].damage_taken += reflected;
                next.thorns_triggered.push((i, reflected));
            }
        } else if next.is_walkable(enemy_move)
            && !next
                .enemies
                .iter()
                .any(|enemy| enemy.hp > 0 && enemy.position == enemy_move)
        {
            next.enemies[i].position = enemy_move;
        }
    }

    if next.player_hp <= 0 {
        next.status = Status::Died;
    } else if next.player == next.staircase {
        next.status = Status::ChoosingReward;
        next.reward_offer = Some(generate_reward_offer(next.depth, &next.owned_skills, rng));
    }
}

#[cfg(test)]
#[path = "combat_tests.rs"]
mod tests;
