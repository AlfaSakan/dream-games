use rand::Rng;

use crate::game::{
    Enemy, GameState, HIT_CHANCE, MAX_DAMAGE, MIN_DAMAGE, Position, Status, reset_flash_fields,
};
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
    pub(crate) fn delta(self) -> (i32, i32) {
        match self {
            Direction::Up => (0, 1),
            Direction::Down => (0, -1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        }
    }
}

/// Rolls a hit-chance check, then a damage-range roll on hit, applying
/// damage to `target_hp`. Applies no damage on a miss. Returns the damage
/// dealt — 0 on a miss.
fn resolve_attack(
    target_hp: &mut i32,
    min_damage: i32,
    max_damage: i32,
    hit_chance: f64,
    rng: &mut impl Rng,
) -> i32 {
    if rng.gen_bool(hit_chance) {
        let damage = rng.gen_range(min_damage..=max_damage);
        *target_hp -= damage;
        damage
    } else {
        0
    }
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
    enemy.damage_taken = resolve_attack(
        &mut enemy.hp,
        state.player_min_damage,
        state.player_max_damage,
        state.player_hit_chance,
        rng,
    );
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

/// Moves one tile from `from` toward `to`, along whichever axis has the
/// greater remaining distance (ties broken toward the x axis). Never moves
/// diagonally, matching the player's own orthogonal movement.
fn step_toward(from: Position, to: Position) -> Position {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dx.abs() >= dy.abs() && dx != 0 {
        Position {
            x: from.x + dx.signum(),
            y: from.y,
        }
    } else if dy != 0 {
        Position {
            x: from.x,
            y: from.y + dy.signum(),
        }
    } else {
        from
    }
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
        apply_player_attack_on_enemy(state, enemy, &mut next.player_hp, &mut next.player_healed, rng);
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
            apply_player_attack_on_enemy(state, enemy, &mut next.player_hp, &mut next.player_healed, rng);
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

/// Runs the enemy phase and end-of-turn checks shared by every turn
/// regardless of which `PlayerAction` resolved it: each living enemy either
/// bump-attacks the player or takes one step toward them, in vector order
/// (an enemy won't step onto a tile another living enemy already occupies
/// this turn, checked against the in-progress `next.enemies`, not the
/// pre-turn snapshot); then checks death (`Status::Died`) and staircase
/// arrival (`Status::ChoosingReward` + a fresh `reward_offer`), with death
/// taking precedence over a same-turn staircase arrival.
fn resolve_enemy_phase_and_end_of_turn(
    state: &GameState,
    next: &mut GameState,
    rng: &mut impl Rng,
) {
    for i in 0..next.enemies.len() {
        if next.enemies[i].hp <= 0 {
            continue;
        }
        let from = next.enemies[i].position;
        let enemy_move = step_toward(from, next.player);
        if enemy_move == next.player {
            let damage =
                resolve_attack(&mut next.player_hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, rng);
            next.player_damage_taken += damage;
            if let Some(rarity) = owned_skill_rarity(&state.owned_skills, SkillCard::Thorns) {
                let reflected = scale_damage(damage, THORNS_MAGNITUDE[rarity.index()]);
                next.enemies[i].hp -= reflected;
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
