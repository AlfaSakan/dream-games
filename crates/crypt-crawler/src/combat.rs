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
mod tests {
    use super::*;
    use crate::dungeon::generate_level;
    use crate::game::{
        ENEMY_STARTING_HP, PLAYER_STARTING_HIT_CHANCE, PLAYER_STARTING_HP,
        PLAYER_STARTING_MAX_DAMAGE, PLAYER_STARTING_MIN_DAMAGE, Tile,
    };
    use crate::rewards::{
        OwnedSkill, RarityTier, RewardCardOffer, RewardCardTemplate, SkillCard, StatModifierCard,
    };
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    /// A tiny hand-built 5x1 corridor, independent of procedural generation,
    /// with the enemy placed two tiles right of the player and no wall
    /// between them — used to exercise movement/combat in isolation.
    fn corridor_state() -> GameState {
        GameState {
            width: 5,
            height: 1,
            tiles: vec![Tile::Floor; 5],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 4, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        }
    }

    #[test]
    fn step_moves_player_into_open_floor() {
        let state = generate_level(0);
        let start = state.player;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(
            next.player,
            Position {
                x: start.x + 1,
                y: start.y
            }
        );
    }

    #[test]
    fn step_blocks_movement_into_a_wall() {
        // A tiny hand-built room, independent of procedural generation, to
        // exercise the wall-collision rule in isolation.
        let state = GameState {
            width: 3,
            height: 3,
            tiles: vec![
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Floor,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
                Tile::Wall,
            ],
            player: Position { x: 1, y: 1 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 1, y: 1 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 1, y: 1 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        let before = state.player;
        let mut rng = StdRng::seed_from_u64(0);
        let after = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(after.player, before);
    }

    #[test]
    fn step_blocks_movement_out_of_bounds() {
        // A degenerate 1x1 floor state with no valid moves in any direction.
        let state = GameState {
            width: 1,
            height: 1,
            tiles: vec![Tile::Floor],
            player: Position { x: 0, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 0, y: 0 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        for direction in [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ] {
            let mut rng = StdRng::seed_from_u64(0);
            let after = step(&state, PlayerAction::Move(direction), &mut rng);
            assert_eq!(after.player, state.player);
        }
    }

    #[test]
    fn step_moves_enemy_one_tile_toward_the_player() {
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(0);
        // Move the player away from the enemy so this turn's enemy phase is
        // a plain chase step, not a bump-attack.
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.enemies[0].position, Position { x: 2, y: 0 });
    }

    #[test]
    fn moving_into_the_enemy_triggers_combat_instead_of_movement() {
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        let mut rng = StdRng::seed_from_u64(1);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        // The player never occupies the enemy's tile: either the enemy took
        // damage (hit) or it didn't (miss), but the player stayed put.
        assert_eq!(next.player, state.player);
        assert!(next.enemies[0].hp <= state.enemies[0].hp);
    }

    #[test]
    fn dead_enemy_does_not_act_or_block_movement() {
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 0;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.enemies[0].position, state.enemies[0].position);
        assert_eq!(next.enemies[0].hp, 0);
    }

    #[test]
    fn enemy_bump_attacking_the_player_never_moves_the_enemy_onto_the_player() {
        // Default corridor: player at x=1, enemy at x=3. Moving right steps
        // the player to x=2 (not onto the enemy), leaving the enemy exactly
        // one tile away — its chase step would land on the player, so it
        // must resolve as a bump-attack rather than a move.
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(2);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemy must not move onto the player"
        );
        assert!(next.player_hp <= state.player_hp);
    }

    #[test]
    fn combat_resolution_never_damages_on_a_miss_and_stays_within_damage_bounds() {
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut hp = 100;
            let damage = resolve_attack(&mut hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, &mut rng);
            assert_eq!(
                damage,
                100 - hp,
                "seed {seed} reported damage inconsistent with the HP it removed"
            );
            assert!(
                damage == 0 || (MIN_DAMAGE..=MAX_DAMAGE).contains(&damage),
                "seed {seed} produced out-of-range damage {damage}"
            );
        }
    }

    #[test]
    fn combat_resolution_hits_and_misses_across_seeds() {
        let (mut hits, mut misses) = (0, 0);
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut hp = 100;
            if resolve_attack(&mut hp, MIN_DAMAGE, MAX_DAMAGE, HIT_CHANCE, &mut rng) > 0 {
                hits += 1;
            } else {
                misses += 1;
            }
        }
        assert!(hits > 0, "expected at least one hit across 2000 seeds");
        assert!(misses > 0, "expected at least one miss across 2000 seeds");
    }

    #[test]
    fn step_reports_damage_dealt_to_the_correct_side() {
        // Player at x=1 with the enemy adjacent at x=2: moving right
        // bump-attacks the enemy, and the enemy's own chase step then lands
        // on the player, so a single turn can damage either side, both, or
        // neither depending on the rolls. Across seeds, every reported
        // damage figure must equal the HP that side actually lost.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 };

        let (mut player_hits, mut enemy_hits) = (0, 0);
        for seed in 0..1000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
            assert_eq!(
                next.enemies[0].damage_taken,
                state.enemies[0].hp - next.enemies[0].hp,
                "seed {seed} misreported enemy damage"
            );
            assert_eq!(
                next.player_damage_taken,
                state.player_hp - next.player_hp,
                "seed {seed} misreported player damage"
            );
            if next.player_damage_taken > 0 {
                player_hits += 1;
            }
            if next.enemies[0].damage_taken > 0 {
                enemy_hits += 1;
            }
        }
        assert!(
            player_hits > 0,
            "expected the player to be hit at least once"
        );
        assert!(enemy_hits > 0, "expected the enemy to be hit at least once");
    }

    #[test]
    fn step_reports_no_damage_once_the_run_has_ended() {
        let mut state = corridor_state();
        state.status = Status::Died;
        state.player_damage_taken = 3;
        state.enemies[0].damage_taken = 2;
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player_damage_taken, 0);
        assert_eq!(next.enemies[0].damage_taken, 0);
    }

    #[test]
    fn step_toward_moves_along_the_axis_with_greater_distance() {
        let from = Position { x: 0, y: 0 };
        assert_eq!(
            step_toward(from, Position { x: 5, y: 1 }),
            Position { x: 1, y: 0 }
        );
        assert_eq!(
            step_toward(from, Position { x: 1, y: 5 }),
            Position { x: 0, y: 1 }
        );
    }

    #[test]
    fn step_toward_stands_still_when_already_at_the_target() {
        let pos = Position { x: 2, y: 2 };
        assert_eq!(step_toward(pos, pos), pos);
    }

    #[test]
    fn step_sets_died_when_player_hp_reaches_zero() {
        // A 4-tile corridor: player one HP from death, enemy two tiles away.
        // Moving right leaves the enemy exactly one tile from the player's
        // new position, so its chase step lands on the player — a
        // bump-attack. Search for a seed that rolls a hit, isolating "enemy
        // attack kills player" from any other path.
        let state = GameState {
            width: 4,
            height: 1,
            tiles: vec![Tile::Floor; 4],
            player: Position { x: 1, y: 0 },
            player_hp: 1,
            player_max_hp: 1,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.status == Status::Died
            })
            .expect("expected at least one seed in range to produce a killing hit");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.status, Status::Died);
        assert!(next.player_hp <= 0);
    }

    /// A tiny hand-built 3x1 corridor with the player one tile from the
    /// staircase and its only enemy already defeated, so combat is fully
    /// bypassed — isolates the staircase transition from any rng-dependent
    /// combat outcome. Used by the reward-offer tests below too.
    fn staircase_adjacent_state() -> GameState {
        GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 0, y: 0 },
                hp: 0,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        }
    }

    #[test]
    fn step_sets_choosing_reward_when_player_reaches_the_staircase() {
        let state = staircase_adjacent_state();
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.player, Position { x: 2, y: 0 });
        assert_eq!(next.status, Status::ChoosingReward);
        assert!(
            next.reward_offer.is_some(),
            "reaching the staircase must roll a reward offer"
        );
    }

    #[test]
    fn died_takes_precedence_over_descended_in_the_same_turn() {
        // Player steps onto the staircase; a separate, still-living enemy
        // one tile further along then bump-attacks the player on its chase
        // step. When that attack is a killing hit, status must resolve to
        // Died, not ChoosingReward, even though the player reached the
        // stairs this same turn.
        let state = GameState {
            width: 4,
            height: 1,
            tiles: vec![Tile::Floor, Tile::Floor, Tile::Staircase, Tile::Floor],
            player: Position { x: 1, y: 0 },
            player_hp: 1,
            player_max_hp: 1,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 3, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 2, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.player == Position { x: 2, y: 0 } && next.status == Status::Died
            })
            .expect("expected at least one seed to produce a killing hit after descending");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(
            next.player,
            Position { x: 2, y: 0 },
            "player should have reached the staircase tile"
        );
        assert_eq!(
            next.status,
            Status::Died,
            "a same-turn kill must take precedence over reaching the staircase"
        );
    }

    #[test]
    fn step_is_a_no_op_once_the_run_has_ended() {
        let state = GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor; 3],
            player: Position { x: 1, y: 0 },
            player_hp: 0,
            player_max_hp: 0,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![Enemy {
                position: Position { x: 2, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
            }],
            player_damage_taken: 0,
            staircase: Position { x: 0, y: 0 },
            status: Status::Died,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player, state.player);
        assert_eq!(next.enemies[0].position, state.enemies[0].position);
        assert_eq!(next.status, Status::Died);
    }

    #[test]
    fn player_bump_attack_uses_player_combat_stats_not_enemy_constants() {
        // A guaranteed hit (hit_chance 1.0) with a fixed damage range distinct
        // from MIN_DAMAGE/MAX_DAMAGE: if the player's own fields are being
        // read, every hit lands for exactly 7 damage, which is out of the
        // enemy-facing MIN_DAMAGE..=MAX_DAMAGE range.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state.player_hit_chance = 1.0;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert!(!(MIN_DAMAGE..=MAX_DAMAGE).contains(&7));
    }

    #[test]
    fn enemy_attack_still_uses_shared_constants_regardless_of_player_combat_stats() {
        // The player's own fields are set to an impossible hit chance so any
        // damage taken by the player must have come from the enemy's
        // constant-driven roll, not the player's fields leaking into it.
        let mut state = corridor_state();
        state.player_min_damage = 999;
        state.player_max_damage = 999;
        state.player_hit_chance = 0.0;

        let mut rng = StdRng::seed_from_u64(2);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        let damage_taken = state.player_hp - next.player_hp;
        assert!(
            damage_taken == 0 || (MIN_DAMAGE..=MAX_DAMAGE).contains(&damage_taken),
            "enemy attack damage {damage_taken} must stay within the shared MIN_DAMAGE..=MAX_DAMAGE range"
        );
    }

    #[test]
    fn step_sums_damage_from_multiple_attacking_enemies_in_one_turn() {
        // Player boxed in by two enemies already adjacent on both sides —
        // both bump-attack on their turn, so player_damage_taken must equal
        // the actual combined HP loss, not just one attacker's contribution.
        let state = GameState {
            width: 3,
            height: 1,
            tiles: vec![Tile::Floor; 3],
            player: Position { x: 1, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![
                Enemy {
                    position: Position { x: 0, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
                Enemy {
                    position: Position { x: 2, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
            ],
            player_damage_taken: 0,
            staircase: Position { x: 1, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        let mut both_hit_in_one_turn = false;
        for seed in 0..2000u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let next = step(&state, PlayerAction::Move(Direction::Up), &mut rng);
            assert_eq!(
                next.player_damage_taken,
                state.player_hp - next.player_hp,
                "seed {seed} misreported combined player damage"
            );
            if next.player_damage_taken > MAX_DAMAGE {
                both_hit_in_one_turn = true;
            }
        }
        assert!(
            both_hit_in_one_turn,
            "expected at least one seed where both enemies landed a hit in the same turn"
        );
    }

    #[test]
    fn step_enemies_do_not_stack_on_the_same_tile() {
        // Two enemies adjacent to each other, both chasing the far-away
        // player: the trailing enemy (index 0) would naively step onto the
        // leading enemy's (index 1) tile before it has had a chance to move
        // away this turn.
        let state = GameState {
            width: 5,
            height: 1,
            tiles: vec![Tile::Floor; 5],
            player: Position { x: 4, y: 0 },
            player_hp: PLAYER_STARTING_HP,
            player_max_hp: PLAYER_STARTING_HP,
            player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
            player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
            player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
            enemies: vec![
                Enemy {
                    position: Position { x: 0, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
                Enemy {
                    position: Position { x: 1, y: 0 },
                    hp: ENEMY_STARTING_HP,
                    max_hp: ENEMY_STARTING_HP,
                    damage_taken: 0,
                },
            ],
            player_damage_taken: 0,
            staircase: Position { x: 4, y: 0 },
            status: Status::Playing,
            reward_offer: None,
            depth: 1,
            owned_skills: Vec::new(),
            active_skill_cooldowns: Vec::new(),
            ranged_attack_target: None,
            dash_trail: None,
            player_healed: 0,
            thorns_triggered: Vec::new(),
        };
        // Player can't move (blocked by the wall boundary above), isolating
        // the enemy chase phase from any player-movement side effect.
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Up), &mut rng);
        assert_ne!(
            next.enemies[0].position, next.enemies[1].position,
            "enemies must not occupy the same tile after chasing"
        );
    }

    #[test]
    fn thorns_reflects_the_rarity_scaled_percentage_of_damage_taken() {
        // Default corridor: player at x=1, enemy at x=3 (distance 2). Moving
        // right leaves the enemy exactly one tile from the player's new
        // position, so its chase step resolves as a bump-attack rather than
        // a move — isolating enemy-to-player damage with no player-dealt
        // damage this turn (see `enemy_bump_attacking_the_player_never_moves_the_enemy_onto_the_player`).
        let mut state = corridor_state();
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::Thorns,
            rarity: RarityTier::Rare, // 25%
        }];

        let seed = (0..1000u64)
            .find(|&seed| {
                let mut rng = StdRng::seed_from_u64(seed);
                let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
                next.player_damage_taken > 0
            })
            .expect("expected at least one seed to land an enemy hit");

        let mut rng = StdRng::seed_from_u64(seed);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        let damage_taken = next.player_damage_taken;
        assert!(damage_taken > 0);
        let expected_reflected =
            scale_damage(damage_taken, THORNS_MAGNITUDE[RarityTier::Rare.index()]);
        assert_eq!(next.enemies[0].hp, 100 - expected_reflected);
        assert_eq!(
            next.enemies[0].damage_taken, expected_reflected,
            "reflected damage must be reported as damage_taken too, so the enemy's hit-feedback (flash/floating number) fires"
        );
        assert_eq!(
            next.thorns_triggered,
            vec![(0, expected_reflected)],
            "thorns_triggered must record which enemy was reflected onto, and how much"
        );
    }

    #[test]
    fn thorns_triggered_is_empty_on_a_turn_with_no_reflection() {
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert!(next.thorns_triggered.is_empty());
    }

    #[test]
    fn lifesteal_heals_the_rarity_scaled_percentage_of_damage_dealt_capped_at_max_hp() {
        // The enemy's HP exactly equals the player's guaranteed hit damage,
        // so it dies on this bump-attack and never retaliates — isolating
        // player-to-enemy damage (and the lifesteal heal it triggers) from
        // any enemy counter-attack the same turn.
        let mut state = corridor_state();
        state.enemies[0].position = Position { x: 2, y: 0 }; // adjacent to the player
        state.enemies[0].hp = 10;
        state.enemies[0].max_hp = 100;
        state.player_hp = 5;
        state.player_max_hp = PLAYER_STARTING_HP;
        state.player_min_damage = 10;
        state.player_max_damage = 10;
        state.player_hit_chance = 1.0;
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::Lifesteal,
            rarity: RarityTier::Rare, // 20%
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(next.enemies[0].damage_taken, 10);
        assert_eq!(next.enemies[0].hp, 0);
        let expected_heal = scale_damage(10, LIFESTEAL_MAGNITUDE[RarityTier::Rare.index()]);
        assert_eq!(next.player_hp, (5 + expected_heal).min(PLAYER_STARTING_HP));
        assert_eq!(
            next.player_healed, expected_heal,
            "player_healed must report the actual HP gained this turn"
        );

        // Now with the player already near full HP, healing must not exceed max_hp.
        let mut near_full = state;
        near_full.player_hp = PLAYER_STARTING_HP - 1;
        let mut rng = StdRng::seed_from_u64(0);
        let capped = step(&near_full, PlayerAction::Move(Direction::Right), &mut rng);
        assert_eq!(capped.player_hp, PLAYER_STARTING_HP);
        assert_eq!(
            capped.player_healed, 1,
            "player_healed must be clamped to the actual HP gained, not the raw lifesteal percentage, when close to max_hp"
        );
    }

    #[test]
    fn player_healed_is_zero_on_a_turn_with_no_lifesteal() {
        let state = corridor_state();
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player_healed, 0);
    }

    /// `corridor_state()` with the enemy owning a `RangedAttack`/`Dash` slot
    /// set up as ready (cooldown 0) at the given rarity, and a guaranteed-hit
    /// player so Ranged Attack tests don't need seed-searching.
    fn corridor_state_with_ready_active_skill(skill: SkillCard, rarity: RarityTier) -> GameState {
        let mut state = corridor_state();
        state.owned_skills = vec![OwnedSkill { skill, rarity }];
        state.active_skill_cooldowns = vec![(skill, 0)];
        state.player_hit_chance = 1.0;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state
    }

    #[test]
    fn using_ranged_attack_hits_the_first_living_enemy_within_range() {
        // corridor_state(): player at x=1, enemy at x=3 — 2 tiles away, well
        // within even the Common rarity's range of 3.
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert_eq!(next.enemies[0].hp, 93);
        assert_eq!(
            next.ranged_attack_target,
            Some(state.enemies[0].position),
            "ranged_attack_target must report the hit enemy's tile"
        );
    }

    #[test]
    fn ranged_attack_does_nothing_if_no_enemy_within_range() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.enemies[0].position = Position { x: 5, y: 0 }; // 4 tiles away, past Common's range of 3
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;
        state.staircase = Position { x: 0, y: 0 }; // avoid the enemy's new spot coinciding with the staircase

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.enemies[0].damage_taken, 0);
        assert_eq!(next.player, state.player);
        assert_eq!(
            next.ranged_attack_target,
            Some(Position { x: 4, y: 0 }),
            "a miss must still report the furthest tile the beam reached, for its travel animation"
        );
    }

    #[test]
    fn ranged_attack_hits_the_closest_enemy_when_multiple_are_in_line() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Legendary);
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![
            Enemy {
                position: Position { x: 3, y: 0 },
                hp: 100,
                max_hp: 100,
                damage_taken: 0,
            },
            Enemy {
                position: Position { x: 5, y: 0 },
                hp: 100,
                max_hp: 100,
                damage_taken: 0,
            },
        ];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].damage_taken, 7);
        assert_eq!(next.enemies[0].hp, 93);
        assert_eq!(next.enemies[1].damage_taken, 0);
        assert_eq!(next.enemies[1].hp, 100);
    }

    #[test]
    fn ranged_attack_is_blocked_by_a_wall_before_reaching_a_farther_enemy() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Legendary);
        state.width = 6;
        state.height = 1;
        state.tiles = vec![
            Tile::Floor,
            Tile::Floor,
            Tile::Wall,
            Tile::Floor,
            Tile::Floor,
            Tile::Floor,
        ];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 5, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 4, y: 0 },
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.enemies[0].damage_taken, 0);
        assert_eq!(
            next.ranged_attack_target, None,
            "a beam blocked by a wall on its very first tile has nowhere to travel, so no animation should fire"
        );
    }

    #[test]
    fn using_ranged_attack_before_cooldown_reaches_zero_is_fully_inert() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::RangedAttack, RarityTier::Common);
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 3)];
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.enemies[0].hp, 100,
            "no-op skill use must not deal damage"
        );
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 3)],
            "cooldown must not tick further on a blocked use"
        );
        assert_eq!(
            next.player, state.player,
            "no turn consumed means the player doesn't move either"
        );
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemies must not act on a fully-inert blocked skill use"
        );
    }

    #[test]
    fn using_ranged_attack_resets_cooldown_to_the_rarity_scaled_value() {
        for rarity in RarityTier::ALL {
            let state = corridor_state_with_ready_active_skill(SkillCard::RangedAttack, rarity);
            let mut rng = StdRng::seed_from_u64(0);
            let next = step(
                &state,
                PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
                &mut rng,
            );
            assert_eq!(
                next.active_skill_cooldowns,
                vec![(
                    SkillCard::RangedAttack,
                    RANGED_ATTACK_COOLDOWN[rarity.index()]
                )]
            );
        }
    }

    #[test]
    fn active_skill_cooldowns_tick_down_once_per_move_turn() {
        let mut state = corridor_state();
        state.owned_skills = vec![OwnedSkill {
            skill: SkillCard::RangedAttack,
            rarity: RarityTier::Common,
        }];
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 2)];
        // Player boxed against the left wall so `Move(Left)` never actually
        // moves — isolating the cooldown tick from any combat side effect.
        state.player = Position { x: 0, y: 0 };
        state.enemies[0].position = Position { x: 3, y: 0 };

        let mut rng = StdRng::seed_from_u64(0);
        let after_one = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(
            after_one.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 1)]
        );

        let mut rng = StdRng::seed_from_u64(0);
        let after_two = step(&after_one, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(
            after_two.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 0)]
        );

        // Saturates at 0 rather than underflowing.
        let mut rng = StdRng::seed_from_u64(0);
        let after_three = step(&after_two, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(
            after_three.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 0)]
        );
    }

    #[test]
    fn each_owned_active_skill_has_an_independent_cooldown() {
        let mut state = corridor_state();
        state.owned_skills = vec![
            OwnedSkill {
                skill: SkillCard::RangedAttack,
                rarity: RarityTier::Common,
            },
            OwnedSkill {
                skill: SkillCard::Dash,
                rarity: RarityTier::Common,
            },
        ];
        state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 0), (SkillCard::Dash, 3)];
        state.player_hit_chance = 1.0;
        state.player_min_damage = 7;
        state.player_max_damage = 7;
        state.enemies[0].hp = 100;
        state.enemies[0].max_hp = 100;

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.active_skill_cooldowns,
            vec![
                (
                    SkillCard::RangedAttack,
                    RANGED_ATTACK_COOLDOWN[RarityTier::Common.index()]
                ),
                (SkillCard::Dash, 2),
            ]
        );
    }

    #[test]
    fn dash_moves_the_rarity_scaled_distance_in_the_chosen_direction() {
        for rarity in RarityTier::ALL {
            let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, rarity);
            state.width = 10;
            state.height = 1;
            state.tiles = vec![Tile::Floor; 10];
            state.player = Position { x: 1, y: 0 };
            state.staircase = Position { x: 9, y: 0 };
            state.enemies = vec![];

            let mut rng = StdRng::seed_from_u64(0);
            let next = step(
                &state,
                PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
                &mut rng,
            );
            assert_eq!(next.player.x, 1 + DASH_DISTANCE[rarity.index()]);
            assert_eq!(
                next.dash_trail,
                Some((Position { x: 1, y: 0 }, next.player)),
                "dash_trail must report the pre/post-dash positions for rarity {rarity:?}"
            );
        }
    }

    #[test]
    fn dash_stops_at_the_first_wall() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 6;
        state.height = 1;
        state.tiles = vec![
            Tile::Floor,
            Tile::Floor,
            Tile::Floor,
            Tile::Wall,
            Tile::Floor,
            Tile::Floor,
        ];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 5, y: 0 };
        state.enemies = vec![];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.player,
            Position { x: 2, y: 0 },
            "must stop at the last floor tile before the wall"
        );
    }

    #[test]
    fn dash_passes_through_a_living_enemy_without_dealing_or_taking_damage() {
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 3, y: 0 }, // one tile into the dash path
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.enemies[0].hp, 100,
            "the enemy must take no damage from the dash"
        );
        assert_eq!(next.enemies[0].damage_taken, 0);
        // The enemy's tile doesn't count against the distance budget, so the
        // player travels the full rarity-scaled distance of genuine floor
        // tiles *plus* the one free pass over the enemy's tile.
        assert_eq!(
            next.player.x,
            1 + DASH_DISTANCE[RarityTier::Legendary.index()] + 1,
            "dash must not stop at the enemy's tile, and passing through it must be free"
        );
        assert_eq!(
            next.player_hp, state.player_hp,
            "the player must take no damage from passing through"
        );
    }

    #[test]
    fn dash_lands_exactly_on_the_far_side_of_an_enemy_at_the_end_of_its_distance() {
        // Regression test: the enemy sits exactly `DASH_DISTANCE` tiles away
        // with open floor beyond it — before the lookahead fix, the dash
        // loop's distance budget ran out exactly on the enemy's tile,
        // letting that enemy bump-attack the player in the very same turn's
        // enemy phase, contradicting Dash's "no damage" guarantee.
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Common); // distance 2
        state.width = 8;
        state.height = 1;
        state.tiles = vec![Tile::Floor; 8];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 7, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 3, y: 0 }, // exactly DASH_DISTANCE[Common] = 2 tiles away
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_ne!(
            next.player, next.enemies[0].position,
            "the player must never rest on a living enemy's tile after a dash"
        );
        assert_eq!(
            next.player_hp, state.player_hp,
            "no same-turn bump-attack from a dash-adjacent overlap"
        );
    }

    #[test]
    fn dash_stops_short_of_an_enemy_with_no_room_to_land_beyond_it() {
        // The enemy sits one tile into the dash path with a wall immediately
        // behind it, leaving no tile to land on past it — the dash must stop
        // just short of the enemy rather than resting on its tile.
        let mut state =
            corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
        state.width = 5;
        state.height = 1;
        state.tiles = vec![
            Tile::Floor,
            Tile::Floor,
            Tile::Floor,
            Tile::Wall,
            Tile::Wall,
        ];
        state.player = Position { x: 1, y: 0 };
        state.staircase = Position { x: 0, y: 0 };
        state.enemies = vec![Enemy {
            position: Position { x: 2, y: 0 },
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
        }];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.player,
            Position { x: 1, y: 0 },
            "must stop short, never resting on the enemy's tile"
        );
        assert_eq!(next.enemies[0].hp, 100);
        assert_eq!(next.player_hp, state.player_hp);
    }

    #[test]
    fn using_dash_before_cooldown_reaches_zero_is_fully_inert() {
        let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Common);
        state.active_skill_cooldowns = vec![(SkillCard::Dash, 4)];

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(
            &state,
            PlayerAction::UseSkill(SkillCard::Dash, Direction::Right),
            &mut rng,
        );
        assert_eq!(
            next.player, state.player,
            "no-op skill use must not move the player"
        );
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::Dash, 4)],
            "cooldown must not tick further on a blocked use"
        );
        assert_eq!(
            next.enemies[0].position, state.enemies[0].position,
            "enemies must not act on a fully-inert blocked skill use"
        );
    }

    #[test]
    fn move_actions_are_a_no_op_while_choosing_a_reward() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        assert_eq!(next.player, state.player);
        assert_eq!(next.status, Status::ChoosingReward);
        assert_eq!(next.reward_offer, state.reward_offer);
    }
}
