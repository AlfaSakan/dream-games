use super::*;
use crate::dungeon::generate_level;
use crate::game::{
    ENEMY_STARTING_HP, EnemyArchetype, MAX_DAMAGE, MIN_DAMAGE, PLAYER_STARTING_HIT_CHANCE,
    PLAYER_STARTING_HP, PLAYER_STARTING_MAX_DAMAGE, PLAYER_STARTING_MIN_DAMAGE,
    STALKER_RANGED_COOLDOWN, STALKER_RANGED_RANGE, Tile, WARLORD_DAMAGE_REDUCTION,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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

/// Builds a hand-drawn `GameState` from an ASCII map, `rows[0]` being y = 0 so
/// the map reads bottom-up, matching `Direction::Up`'s +y. `#` is a wall, `.`
/// floor, `>` the staircase, `@` the player, and any `EnemyArchetype::glyph`
/// character an enemy of that archetype at its `base_max_hp`. With no `>` in
/// the map the staircase sits off-grid, so the player can never reach it and
/// the run stays `Playing` — which is what the pathfinding and archetype
/// tests want. Used where the exact geometry matters and `corridor_state`
/// can't express it.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)] // hand-written maps are a handful of tiles across
fn grid_state(rows: &[&str]) -> GameState {
    let height = rows.len() as i32;
    let width = rows[0].len() as i32;
    let mut tiles = Vec::with_capacity((width * height) as usize);
    let mut player = None;
    let mut staircase = Position { x: -1, y: -1 };
    let mut enemies = Vec::new();

    for (y, row) in rows.iter().enumerate() {
        assert_eq!(
            row.len() as i32,
            width,
            "every map row must be equal length"
        );
        for (x, glyph) in row.chars().enumerate() {
            let position = Position {
                x: x as i32,
                y: y as i32,
            };
            tiles.push(match glyph {
                '#' => Tile::Wall,
                '>' => Tile::Staircase,
                _ => Tile::Floor,
            });
            match glyph {
                '#' | '.' => {}
                '>' => staircase = position,
                '@' => player = Some(position),
                _ => {
                    let archetype = EnemyArchetype::ALL
                        .into_iter()
                        .find(|archetype| archetype.glyph() == glyph.to_string())
                        .unwrap_or_else(|| panic!("unknown map character {glyph:?}"));
                    enemies.push(Enemy {
                        position,
                        hp: archetype.base_max_hp(),
                        max_hp: archetype.base_max_hp(),
                        damage_taken: 0,
                        archetype,
                        ranged_cooldown: 0,
                    });
                }
            }
        }
    }

    GameState {
        width,
        height,
        tiles,
        player: player.expect("map must contain a player '@'"),
        player_hp: PLAYER_STARTING_HP,
        player_max_hp: PLAYER_STARTING_HP,
        player_min_damage: PLAYER_STARTING_MIN_DAMAGE,
        player_max_damage: PLAYER_STARTING_MAX_DAMAGE,
        player_hit_chance: PLAYER_STARTING_HIT_CHANCE,
        enemies,
        player_damage_taken: 0,
        staircase,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
fn bfs_step_toward_prefers_the_x_axis_among_equally_short_paths() {
    // Open 4x3 room: the enemy is 3 tiles left and 2 down from the player, so
    // a horizontal and a vertical first step are equally short. x wins,
    // matching the tie-break the old greedy chase had.
    let state = grid_state(&["e...", "....", "...@"]);
    assert_eq!(
        bfs_step_toward(&state, state.enemies[0].position, state.player),
        Some(Position { x: 1, y: 0 })
    );
}

#[test]
fn bfs_step_toward_stands_still_when_already_on_the_target() {
    let state = grid_state(&["@"]);
    assert_eq!(bfs_step_toward(&state, state.player, state.player), None);
}

#[test]
fn bfs_step_toward_finds_no_path_when_the_player_is_walled_off() {
    let state = grid_state(&["e#@"]);
    assert_eq!(
        bfs_step_toward(&state, state.enemies[0].position, state.player),
        None
    );
}

#[test]
fn enemy_walled_off_from_the_player_stays_put() {
    let state = grid_state(&["e#@"]);
    let mut rng = StdRng::seed_from_u64(0);
    // Right is out of bounds for the player, so nothing moves but the enemy.
    let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
    assert_eq!(next.enemies[0].position, state.enemies[0].position);
    assert_eq!(next.player_hp, state.player_hp);
}

#[test]
fn enemy_blocked_by_a_wall_paths_around_it_instead_of_freezing() {
    // The old greedy `step_toward` proposed exactly one tile — the one along
    // the larger axis delta — and simply didn't move if it was blocked. Here
    // that tile is the wall at (2, 1), so the enemy froze forever. BFS routes
    // it through the open row at y = 0 instead.
    let state = grid_state(&[".....", "#e#@#", "#####"]);
    let mut rng = StdRng::seed_from_u64(0);
    // Left is a wall for the player, so it stays at (3, 1) all turn.
    let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
    assert_eq!(next.player, state.player);
    assert_eq!(next.enemies[0].position, Position { x: 1, y: 0 });
}

#[test]
fn enemy_pathing_around_a_wall_eventually_reaches_the_player() {
    let mut state = grid_state(&[".....", "#e#@#", "#####"]);
    // Enough HP that the enemy's own bump-attacks can't end the run first.
    state.player_hp = 1000;
    state.player_max_hp = 1000;
    for turn in 0..6 {
        let mut rng = StdRng::seed_from_u64(turn);
        state = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
    }
    let enemy = state.enemies[0].position;
    let manhattan = (enemy.x - state.player.x).abs() + (enemy.y - state.player.y).abs();
    assert_eq!(
        manhattan, 1,
        "enemy should have walked around the wall and closed to melee range"
    );
}

#[test]
fn enemy_blocked_by_another_enemy_takes_an_equally_short_detour() {
    // Both enemies chase from the left along an open 2-row room. The old
    // greedy chase gave enemy 0 the tile enemy 1 was already standing on and
    // then refused the move, freezing it; an equally-short step through the
    // other row keeps it advancing.
    let state = grid_state(&["ee..", "...@"]);
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
    assert_ne!(
        next.enemies[0].position, state.enemies[0].position,
        "enemy 0 must not freeze behind enemy 1"
    );
    assert_ne!(
        next.enemies[0].position, next.enemies[1].position,
        "two living enemies must never share a tile"
    );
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
                archetype: EnemyArchetype::Crawler,
                ranged_cooldown: 0,
            },
            Enemy {
                position: Position { x: 2, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
                archetype: EnemyArchetype::Crawler,
                ranged_cooldown: 0,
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
                archetype: EnemyArchetype::Crawler,
                ranged_cooldown: 0,
            },
            Enemy {
                position: Position { x: 1, y: 0 },
                hp: ENEMY_STARTING_HP,
                max_hp: ENEMY_STARTING_HP,
                damage_taken: 0,
                archetype: EnemyArchetype::Crawler,
                ranged_cooldown: 0,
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
    let expected_reflected = scale_damage(damage_taken, THORNS_MAGNITUDE[RarityTier::Rare.index()]);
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
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
        },
        Enemy {
            position: Position { x: 5, y: 0 },
            hp: 100,
            max_hp: 100,
            damage_taken: 0,
            archetype: EnemyArchetype::Crawler,
            ranged_cooldown: 0,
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
        archetype: EnemyArchetype::Crawler,
        ranged_cooldown: 0,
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
    let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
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
    let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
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
        archetype: EnemyArchetype::Crawler,
        ranged_cooldown: 0,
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
        archetype: EnemyArchetype::Crawler,
        ranged_cooldown: 0,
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
    let mut state = corridor_state_with_ready_active_skill(SkillCard::Dash, RarityTier::Legendary); // distance 3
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
        archetype: EnemyArchetype::Crawler,
        ranged_cooldown: 0,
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

#[test]
fn every_archetype_rolls_damage_in_its_own_band() {
    // The pre-archetype baseline (`MIN_DAMAGE`..=`MAX_DAMAGE`) is Crawler's
    // band; the others sit either side of it, ordered by how hard they hit.
    assert_eq!(
        EnemyArchetype::Crawler.damage_range(),
        (MIN_DAMAGE, MAX_DAMAGE)
    );
    let mut previous_max = 0;
    for archetype in EnemyArchetype::ALL {
        let (min, max) = archetype.damage_range();
        assert!(min >= 1 && min <= max, "{archetype:?} has an empty band");
        assert!(
            max >= previous_max,
            "{archetype:?} should hit at least as hard as the archetype above it"
        );
        previous_max = max;
    }
}

#[test]
fn enemy_bump_attack_uses_its_own_archetype_damage_band() {
    // A Brute's band starts at 2, above the shared baseline's 1 — so a turn
    // where it lands a hit can never deal less than 2.
    let state = grid_state(&["@B"]);
    for seed in 0..500u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        // Left is out of bounds, so the player stays adjacent all turn.
        let next = step(&state, PlayerAction::Move(Direction::Left), &mut rng);
        let (min, max) = EnemyArchetype::Brute.damage_range();
        assert!(
            next.player_damage_taken == 0 || (min..=max).contains(&next.player_damage_taken),
            "seed {seed} dealt {} damage, outside the Brute band",
            next.player_damage_taken
        );
    }
}

#[test]
fn stalker_fires_a_ranged_attack_when_aligned_in_range_and_off_cooldown() {
    // Exactly `STALKER_RANGED_RANGE` tiles of clear floor between them.
    let state = grid_state(&["@...k"]);
    assert_eq!(
        state.player.x.abs_diff(state.enemies[0].position.x),
        u32::try_from(STALKER_RANGED_RANGE).unwrap()
    );
    let mut rng = StdRng::seed_from_u64(0);
    // Down is out of bounds, so the player stays aligned all turn.
    let next = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
    assert_eq!(
        next.enemies[0].ranged_cooldown, STALKER_RANGED_COOLDOWN,
        "firing must put the ranged attack on cooldown"
    );
    assert_eq!(
        next.enemies[0].position, state.enemies[0].position,
        "a shot replaces the Stalker's move for the turn"
    );
}

#[test]
fn stalker_ranged_attack_can_damage_the_player_from_range() {
    let state = grid_state(&["@...k"]);
    let landed = (0..200u64).any(|seed| {
        let mut rng = StdRng::seed_from_u64(seed);
        step(&state, PlayerAction::Move(Direction::Down), &mut rng).player_damage_taken > 0
    });
    assert!(landed, "a Stalker's shot must be able to hit");
}

#[test]
fn stalker_chases_instead_of_firing_when_out_of_range() {
    let state = grid_state(&["@....k"]);
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
    assert_eq!(next.enemies[0].ranged_cooldown, 0, "nothing was fired");
    assert_eq!(next.enemies[0].position, Position { x: 4, y: 0 });
    assert_eq!(next.player_damage_taken, 0);
}

#[test]
fn stalker_chases_instead_of_firing_when_not_cardinally_aligned() {
    let state = grid_state(&["@.....", "....k."]);
    let mut rng = StdRng::seed_from_u64(0);
    // Right would break the alignment test, so keep the player still: Down is
    // out of bounds from y = 0.
    let next = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
    assert_eq!(next.enemies[0].ranged_cooldown, 0, "nothing was fired");
    assert_ne!(next.enemies[0].position, state.enemies[0].position);
    assert_eq!(next.player_damage_taken, 0);
}

#[test]
fn stalker_chases_instead_of_firing_when_a_wall_blocks_the_line() {
    // Aligned and within range, but the wall at (2, 0) breaks the scan — the
    // Stalker has to walk around through y = 1.
    let state = grid_state(&["@.#.k", "....."]);
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
    assert_eq!(next.enemies[0].ranged_cooldown, 0, "nothing was fired");
    assert_ne!(next.enemies[0].position, state.enemies[0].position);
    assert_eq!(next.player_damage_taken, 0);
}

#[test]
fn stalker_chases_instead_of_firing_while_still_on_cooldown() {
    let mut state = grid_state(&["@...k"]);
    state.enemies[0].ranged_cooldown = STALKER_RANGED_COOLDOWN;
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
    assert_eq!(
        next.enemies[0].ranged_cooldown,
        STALKER_RANGED_COOLDOWN - 1,
        "the cooldown ticks down once per turn"
    );
    assert_eq!(next.enemies[0].position, Position { x: 3, y: 0 });
    assert_eq!(next.player_damage_taken, 0);
}

#[test]
fn stalker_can_fire_again_once_its_cooldown_expires() {
    let mut state = grid_state(&["@...k"]);
    state.player_hp = 1000;
    state.player_max_hp = 1000;
    let mut fired_on = Vec::new();
    for turn in 0..8u64 {
        let mut rng = StdRng::seed_from_u64(turn);
        state = step(&state, PlayerAction::Move(Direction::Down), &mut rng);
        if state.enemies[0].ranged_cooldown == STALKER_RANGED_COOLDOWN {
            fired_on.push(turn);
        }
    }
    // Fires on turn 0, then every `STALKER_RANGED_COOLDOWN`-th turn after.
    assert_eq!(fired_on, vec![0, 3, 6]);
}

#[test]
fn warlord_reduces_incoming_melee_damage() {
    let mut state = grid_state(&["@W"]);
    state.enemies[0].hp = 100;
    state.enemies[0].max_hp = 100;
    state.player_min_damage = 10;
    state.player_max_damage = 10;
    state.player_hit_chance = 1.0;
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);

    #[allow(clippy::cast_possible_truncation)]
    // a fixed 10-damage hit, exactly as the game rounds it
    let expected = 10 - (10.0 * WARLORD_DAMAGE_REDUCTION).round() as i32;
    assert_eq!(next.enemies[0].damage_taken, expected);
    assert_eq!(next.enemies[0].hp, 100 - expected);
}

#[test]
fn non_warlord_archetypes_take_full_melee_damage() {
    let mut state = grid_state(&["@e"]);
    state.enemies[0].hp = 100;
    state.enemies[0].max_hp = 100;
    state.player_min_damage = 10;
    state.player_max_damage = 10;
    state.player_hit_chance = 1.0;
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(&state, PlayerAction::Move(Direction::Right), &mut rng);
    assert_eq!(next.enemies[0].damage_taken, 10);
    assert_eq!(next.enemies[0].hp, 90);
}

#[test]
fn warlord_reduces_incoming_ranged_attack_damage() {
    // Common Ranged Attack reaches 3 tiles — exactly the gap here.
    let mut state = grid_state(&["@..W"]);
    state.enemies[0].hp = 100;
    state.enemies[0].max_hp = 100;
    state.player_min_damage = 10;
    state.player_max_damage = 10;
    state.player_hit_chance = 1.0;
    state.owned_skills = vec![OwnedSkill {
        skill: SkillCard::RangedAttack,
        rarity: RarityTier::Common,
    }];
    state.active_skill_cooldowns = vec![(SkillCard::RangedAttack, 0)];
    let mut rng = StdRng::seed_from_u64(0);
    let next = step(
        &state,
        PlayerAction::UseSkill(SkillCard::RangedAttack, Direction::Right),
        &mut rng,
    );

    #[allow(clippy::cast_possible_truncation)]
    // a fixed 10-damage hit, exactly as the game rounds it
    let expected = 10 - (10.0 * WARLORD_DAMAGE_REDUCTION).round() as i32;
    assert_eq!(next.enemies[0].damage_taken, expected);
    assert_eq!(next.enemies[0].hp, 100 - expected);
}
