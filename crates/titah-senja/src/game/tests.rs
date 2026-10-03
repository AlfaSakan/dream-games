use super::*;

/// A minimal fixture: a 3x3 grid with a straight 3-cell path, mirroring
/// `crypt-crawler::combat_tests`'s hand-built minimal-state style rather
/// than exercising a full `levels::babak_1_levels` layout.
fn minimal_state() -> GameState {
    GameState {
        grid_width: 3,
        grid_height: 3,
        path: vec![
            GridPosition { x: 0, y: 1 },
            GridPosition { x: 1, y: 1 },
            GridPosition { x: 2, y: 1 },
        ],
        towers: Vec::new(),
        enemies: Vec::new(),
        next_enemy_id: 0,
        wira: WiraState {
            position: GridPosition { x: 0, y: 1 },
            skill_cooldown: 0,
        },
        wira_attack_targets: Vec::new(),
        tower_attack_targets: Vec::new(),
        melee_attack_targets: Vec::new(),
        waves: Vec::new(),
        wave_index: 0,
        wave_timer: 0.0,
        wave_phase: WavePhase::Finished,
        emas: 10,
        nyawa_rakyat: 5,
        max_nyawa_rakyat: 5,
        rank: Rank::Prajurit,
    }
}

/// `minimal_state()` plus a single two-entry wave, for wave/spawn/tick
/// tests. Countdown is short (2.0s) so tests don't need many ticks to
/// reach `Spawning`.
fn state_with_one_wave() -> GameState {
    let mut state = minimal_state();
    state.waves = vec![Wave {
        countdown: 2.0,
        entries: vec![
            WaveEntry {
                kind: EnemyKind::PrajuritRival,
                count: 2,
                spawn_interval: 1.0,
            },
            WaveEntry {
                kind: EnemyKind::PerampokBayangan,
                count: 1,
                spawn_interval: 1.0,
            },
        ],
    }];
    state.wave_timer = 2.0;
    state.wave_phase = WavePhase::Countdown;
    state
}

#[test]
fn minimal_fixture_has_no_towers_or_enemies_yet() {
    let state = minimal_state();
    assert!(state.towers.is_empty());
    assert!(state.enemies.is_empty());
}

#[test]
fn is_path_cell_true_for_path_and_false_for_off_path() {
    let state = minimal_state();
    assert!(state.is_path_cell(GridPosition { x: 1, y: 1 }));
    assert!(!state.is_path_cell(GridPosition { x: 1, y: 0 }));
}

#[test]
fn place_tower_puts_the_selected_archetype_on_an_open_cell() {
    let mut state = minimal_state();
    state.emas = 50;

    let position = GridPosition { x: 1, y: 0 };
    assert_eq!(
        state.place_tower(position, TowerKind::MenaraPemanah),
        Ok(())
    );

    assert_eq!(
        state.towers,
        vec![PlacedTower {
            position,
            kind: TowerKind::MenaraPemanah,
            tier: 1,
            emas_spent: 30,
            cooldown_secs: 0.0,
        }]
    );
    assert_eq!(state.emas, 20);
}

#[test]
fn place_tower_is_rejected_on_an_occupied_cell_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    let position = GridPosition { x: 1, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraTombak)
        .expect("first placement on an open cell should succeed");

    let before = state.clone();
    assert_eq!(
        state.place_tower(position, TowerKind::MenaraPemanah),
        Err(TowerActionError::CellOccupied)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_is_rejected_on_wiras_cell_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    // Wira starts on a path cell in `minimal_state()`, which is already
    // rejected as `CellOnPath` — move him to open ground first so this
    // test exercises the Wira-occupancy check specifically.
    state
        .move_wira(GridPosition { x: 1, y: 0 })
        .expect("move to an open cell should succeed");
    let before = state.clone();

    assert_eq!(
        state.place_tower(state.wira.position, TowerKind::MenaraTombak),
        Err(TowerActionError::CellOccupied)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_is_rejected_on_a_path_cell_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    let before = state.clone();

    assert_eq!(
        state.place_tower(GridPosition { x: 1, y: 1 }, TowerKind::MenaraTombak),
        Err(TowerActionError::CellOnPath)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_is_rejected_outside_the_grid_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    let before = state.clone();

    assert_eq!(
        state.place_tower(GridPosition { x: 3, y: 0 }, TowerKind::MenaraTombak),
        Err(TowerActionError::OutOfBounds)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_is_rejected_without_enough_emas_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 19;
    let before = state.clone();

    assert_eq!(
        state.place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak),
        Err(TowerActionError::NotEnoughEmas)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_is_rejected_below_the_archetypes_unlock_rank_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    assert_eq!(state.rank, Rank::Prajurit);
    let before = state.clone();

    assert_eq!(
        state.place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan),
        Err(TowerActionError::RankTooLow)
    );
    assert_eq!(state, before);
}

#[test]
fn place_tower_accepts_menara_sumpitan_once_rank_kopral_is_reached() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;

    let position = GridPosition { x: 1, y: 0 };
    assert_eq!(
        state.place_tower(position, TowerKind::MenaraSumpitan),
        Ok(())
    );
    assert_eq!(
        state.tower_at(position).unwrap().kind,
        TowerKind::MenaraSumpitan
    );
}

#[test]
fn place_tower_accepts_menara_lantaka_once_rank_kopral_is_reached() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;

    let position = GridPosition { x: 1, y: 0 };
    assert_eq!(
        state.place_tower(position, TowerKind::MenaraLantaka),
        Ok(())
    );
    assert_eq!(
        state.tower_at(position).unwrap().kind,
        TowerKind::MenaraLantaka
    );
}

#[test]
fn menara_lantaka_walks_through_exactly_three_tiers_and_sells_for_partial_refund() {
    let mut state = minimal_state();
    state.emas = 200;
    state.rank = Rank::Kopral;
    let position = GridPosition { x: 0, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraLantaka)
        .expect("placement on an open cell should succeed");
    assert_eq!(state.emas, 165);

    // tier 1 -> 2 costs base_place_cost * 1 == 35
    assert_eq!(state.upgrade_tower(position), Ok(2));
    assert_eq!(state.emas, 130);
    // tier 2 -> 3 costs base_place_cost * 2 == 70
    assert_eq!(state.upgrade_tower(position), Ok(3));
    assert_eq!(state.emas, 60);
    assert_eq!(
        state.upgrade_tower(position),
        Err(TowerActionError::AlreadyMaxTier)
    );

    // 50% of the 35 + 35 + 70 = 140 Emas spent on this tower.
    assert_eq!(state.sell_tower(position), Ok(70));
    assert_eq!(state.emas, 130);
    assert!(state.towers.is_empty());
}

#[test]
fn menara_lantaka_splash_hits_every_enemy_within_radius_and_excludes_enemies_outside() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower splash.
    state.wira.position = GridPosition { x: -10, y: -10 };
    let tower_position = GridPosition { x: 0, y: 0 };
    state
        .place_tower(tower_position, TowerKind::MenaraLantaka)
        .expect("placement on an open cell should succeed");
    // Primary target: nearest to the tower (Chebyshev distance 1).
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PerampokBayangan,
        hp: 30,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: None,
    });
    // Distance 1 from the *primary target*, so inside its splash radius.
    state.enemies.push(EnemyUnit {
        id: 2,
        kind: EnemyKind::PerampokBayangan,
        hp: 30,
        position: GridPosition { x: 2, y: 1 },
        path_index: 2,
        progress: 0.0,
        poison: None,
    });
    // Distance 2 from the primary target: in the tower's range, but
    // outside the splash radius.
    state.enemies.push(EnemyUnit {
        id: 3,
        kind: EnemyKind::PerampokBayangan,
        hp: 30,
        position: GridPosition { x: 3, y: 1 },
        path_index: 2,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    // Like every ranged tower, nothing is damaged yet just from
    // `advance_tick` — `resolve_tower_damage` only queues the shots for
    // the Bevy layer to fire visually (see `GameState::apply_ranged_hit`).
    let damage = i32::try_from(tower_stats(TowerKind::MenaraLantaka, 1).damage).unwrap();
    assert_eq!(state.enemies[0].hp, 30);
    assert_eq!(state.enemies[1].hp, 30);
    assert_eq!(state.enemies[2].hp, 30);
    // One `tower_attack_targets` entry per enemy actually hit (primary
    // plus the one in-radius splash victim, both from the same tower
    // cell), so `sync::spawn_attack_projectiles` fires a shot at each —
    // the out-of-radius enemy gets no entry at all. Splash never applies
    // poison, since no archetype has both.
    assert_eq!(
        state.tower_attack_targets,
        vec![
            TowerAttackTarget {
                origin: tower_position,
                target_id: 1,
                damage,
                poison: None,
            },
            TowerAttackTarget {
                origin: tower_position,
                target_id: 2,
                damage,
                poison: None,
            },
        ]
    );

    // The Bevy layer applies each recorded hit once its projectile
    // actually reaches its target — simulated here directly.
    for target in state.tower_attack_targets.clone() {
        state.apply_ranged_hit(target.target_id, target.damage, target.poison);
    }
    assert_eq!(state.enemies[0].hp, 30 - damage);
    assert_eq!(state.enemies[1].hp, 30 - damage);
    assert_eq!(state.enemies[2].hp, 30);
    assert!(state.enemies.iter().all(|enemy| enemy.poison.is_none()));
}

#[test]
fn menara_sumpitan_walks_through_exactly_three_tiers_and_sells_for_partial_refund() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;
    let position = GridPosition { x: 0, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraSumpitan)
        .expect("placement on an open cell should succeed");
    assert_eq!(state.emas, 75);

    // tier 1 -> 2 costs base_place_cost * 1 == 25
    assert_eq!(state.upgrade_tower(position), Ok(2));
    assert_eq!(state.emas, 50);
    // tier 2 -> 3 costs base_place_cost * 2 == 50
    assert_eq!(state.upgrade_tower(position), Ok(3));
    assert_eq!(state.emas, 0);
    assert_eq!(
        state.upgrade_tower(position),
        Err(TowerActionError::AlreadyMaxTier)
    );

    // 50% of the 25 + 25 + 50 = 100 Emas spent on this tower.
    assert_eq!(state.sell_tower(position), Ok(50));
    assert_eq!(state.emas, 50);
    assert!(state.towers.is_empty());
}

#[test]
fn upgrade_tower_walks_a_tombak_through_exactly_three_tiers() {
    let mut state = minimal_state();
    state.emas = 100;
    let position = GridPosition { x: 0, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    assert_eq!(state.emas, 80);

    // tier 1 -> 2 costs base_place_cost * 1 == 20
    assert_eq!(state.upgrade_tower(position), Ok(2));
    assert_eq!(state.emas, 60);
    // tier 2 -> 3 costs base_place_cost * 2 == 40
    assert_eq!(state.upgrade_tower(position), Ok(3));
    assert_eq!(state.emas, 20);

    // 3 is the cap: no fourth tier exists.
    assert_eq!(
        state.upgrade_tower(position),
        Err(TowerActionError::AlreadyMaxTier)
    );
    assert_eq!(state.emas, 20);

    let tower = state
        .tower_at(position)
        .expect("tower should still be there");
    assert_eq!(tower.tier, MAX_TOWER_TIER);
    assert_eq!(tower.emas_spent, 20 + 20 + 40);
}

#[test]
fn upgrade_tower_is_rejected_without_enough_emas_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 39;
    let position = GridPosition { x: 0, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraPemanah)
        .expect("placement on an open cell should succeed");
    assert_eq!(state.emas, 9);

    let before = state.clone();
    assert_eq!(
        state.upgrade_tower(position),
        Err(TowerActionError::NotEnoughEmas)
    );
    assert_eq!(state, before);
}

#[test]
fn upgrade_tower_is_rejected_on_an_empty_cell() {
    let mut state = minimal_state();
    let before = state.clone();

    assert_eq!(
        state.upgrade_tower(GridPosition { x: 2, y: 2 }),
        Err(TowerActionError::NoTowerAtCell)
    );
    assert_eq!(state, before);
}

#[test]
fn tower_stats_scale_damage_per_tier_but_never_range() {
    assert_eq!(
        tower_stats(TowerKind::MenaraTombak, 1),
        TowerStats {
            damage: 5,
            range: 1
        }
    );
    // 1.5x and 2.0x of 5, floored.
    assert_eq!(
        tower_stats(TowerKind::MenaraTombak, 2),
        TowerStats {
            damage: 7,
            range: 1
        }
    );
    assert_eq!(
        tower_stats(TowerKind::MenaraTombak, 3),
        TowerStats {
            damage: 10,
            range: 1
        }
    );

    // 1.0x/1.5x/2.0x of 4, floored; a ranged tower stays ranged.
    assert_eq!(
        tower_stats(TowerKind::MenaraPemanah, 1),
        TowerStats {
            damage: 4,
            range: 3
        }
    );
    assert_eq!(
        tower_stats(TowerKind::MenaraPemanah, 2),
        TowerStats {
            damage: 6,
            range: 3
        }
    );
    assert_eq!(
        tower_stats(TowerKind::MenaraPemanah, 3),
        TowerStats {
            damage: 8,
            range: 3
        }
    );
}

#[test]
fn sell_tower_refunds_half_the_placement_cost_and_clears_the_cell() {
    let mut state = minimal_state();
    state.emas = 30;
    let position = GridPosition { x: 1, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraPemanah)
        .expect("placement on an open cell should succeed");
    assert_eq!(state.emas, 0);

    assert_eq!(state.sell_tower(position), Ok(15));
    assert_eq!(state.emas, 15);
    assert!(state.towers.is_empty());
}

#[test]
fn sell_tower_refunds_half_of_placement_plus_upgrades() {
    let mut state = minimal_state();
    state.emas = 200;
    let position = GridPosition { x: 1, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    state.upgrade_tower(position).expect("tier 1 -> 2");
    state.upgrade_tower(position).expect("tier 2 -> 3");
    // 200 - (20 + 20 + 40)
    assert_eq!(state.emas, 120);

    // 50% of 80 Emas spent on this tower.
    assert_eq!(state.sell_tower(position), Ok(40));
    assert_eq!(state.emas, 160);
    assert!(state.towers.is_empty());
}

#[test]
fn sell_refund_floors_an_odd_total_spend() {
    let mut state = minimal_state();
    state.emas = 100;
    let position = GridPosition { x: 1, y: 0 };
    state.towers.push(PlacedTower {
        position,
        kind: TowerKind::MenaraTombak,
        tier: 1,
        emas_spent: 25,
        cooldown_secs: 0.0,
    });

    // 50% of 25 is 12.5 -> floored to 12.
    assert_eq!(state.sell_tower(position), Ok(12));
    assert_eq!(state.emas, 112);
}

#[test]
fn sell_tower_is_rejected_on_an_empty_cell() {
    let mut state = minimal_state();
    let before = state.clone();

    assert_eq!(
        state.sell_tower(GridPosition { x: 2, y: 2 }),
        Err(TowerActionError::NoTowerAtCell)
    );
    assert_eq!(state, before);
}

#[test]
fn sold_cell_can_be_built_on_again() {
    let mut state = minimal_state();
    state.emas = 100;
    let position = GridPosition { x: 1, y: 0 };
    state
        .place_tower(position, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    state.sell_tower(position).expect("sell should succeed");

    assert_eq!(
        state.place_tower(position, TowerKind::MenaraPemanah),
        Ok(())
    );
    assert_eq!(state.towers.len(), 1);
    assert_eq!(state.towers[0].kind, TowerKind::MenaraPemanah);
}

#[test]
fn enemy_takes_tower_damage_from_towers_in_range_each_tick() {
    let mut state = minimal_state();
    state.emas = 100;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower damage.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    // MenaraTombak tier 1 deals 5 damage; the enemy sits adjacent (in range 1).
    assert_eq!(state.enemies[0].hp, 15);
}

#[test]
fn enemy_out_of_tower_range_is_not_damaged() {
    let mut state = minimal_state();
    state.emas = 100;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower range.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: GridPosition { x: 2, y: 1 },
        path_index: 2,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    assert_eq!(state.enemies[0].hp, 20);
}

#[test]
fn tower_damage_applies_only_to_nearest_enemy_in_range() {
    let mut state = minimal_state();
    state.emas = 100;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower damage.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 10,
        position: GridPosition { x: 0, y: 1 },
        path_index: 0,
        progress: 0.0,
        poison: None,
    });
    state.enemies.push(EnemyUnit {
        id: 2,
        kind: EnemyKind::PrajuritRival,
        hp: 10,
        position: GridPosition { x: 2, y: 1 },
        path_index: 2,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    // MenaraPemanah is ranged: `resolve_tower_damage` only ever records
    // the shot for the Bevy layer to fire visually — `GameState` never
    // decides when it lands (see `GameState::apply_ranged_hit`), so
    // nothing is damaged yet just from `advance_tick`.
    assert_eq!(state.enemies[0].hp, 10);
    assert_eq!(state.enemies[1].hp, 10);
    // `tower_attack_targets` (which `sync::spawn_attack_projectiles`
    // reads to launch the projectile) must record only that same single
    // hit, not one entry per enemy in range.
    let pemanah_stats = tower_stats(TowerKind::MenaraPemanah, 1);
    assert_eq!(
        state.tower_attack_targets,
        vec![TowerAttackTarget {
            origin: GridPosition { x: 0, y: 0 },
            target_id: 1,
            damage: i32::try_from(pemanah_stats.damage).unwrap(),
            poison: None,
        }]
    );
    // Melee-only, so a ranged tower's shot never shows up here.
    assert!(state.melee_attack_targets.is_empty());

    // The Bevy layer applies the recorded hit once its projectile
    // actually reaches the target — simulated here directly.
    let target = state.tower_attack_targets[0];
    state.apply_ranged_hit(target.target_id, target.damage, target.poison);

    // MenaraPemanah tier 1 deals 4 damage at range 3; both enemies
    // (Chebyshev distance 1 and 2) are in range, but only the nearer
    // one (distance 1) is damaged — single-target, not AoE.
    assert_eq!(state.enemies[0].hp, 6);
    assert_eq!(state.enemies[1].hp, 10);
}

#[test]
fn ranged_tower_damage_lands_only_via_apply_ranged_hit_not_advance_tick() {
    let mut state = minimal_state();
    state.emas = 100;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about the hand-off to
    // `apply_ranged_hit`.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 10,
        position: GridPosition { x: 2, y: 1 },
        path_index: 2,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    // The firing tick: exactly one shot launched, no damage applied by
    // `advance_tick` itself.
    assert_eq!(state.enemies[0].hp, 10);
    let pemanah_stats = tower_stats(TowerKind::MenaraPemanah, 1);
    assert_eq!(
        state.tower_attack_targets,
        vec![TowerAttackTarget {
            origin: GridPosition { x: 0, y: 0 },
            target_id: 1,
            damage: i32::try_from(pemanah_stats.damage).unwrap(),
            poison: None,
        }]
    );

    // Repeated ticks still don't damage anything on their own: the
    // tower is on cooldown and `GameState` never applies a ranged hit
    // by itself.
    state.advance_tick(0.0);
    assert_eq!(state.enemies[0].hp, 10);
    assert!(state.tower_attack_targets.is_empty());

    // Only calling `apply_ranged_hit` — the Bevy layer's stand-in for
    // "the projectile just reached the enemy" — actually lands it.
    state.apply_ranged_hit(1, i32::try_from(pemanah_stats.damage).unwrap(), None);
    assert_eq!(state.enemies[0].hp, 6);
}

#[test]
fn apply_ranged_hit_is_a_no_op_once_the_target_is_gone() {
    let mut state = minimal_state();
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 10,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: None,
    });

    // The target already left `self.enemies` (killed by something
    // else, or through the gate) by the time its shot would have
    // arrived: the hit must simply evaporate, not panic or touch a
    // different enemy.
    state.apply_ranged_hit(999, 5, None);

    assert_eq!(state.enemies[0].hp, 10);
}

#[test]
fn fixed_cooldown_does_not_shrink_for_a_near_target_the_way_the_old_distance_based_one_would() {
    let mut state = minimal_state();
    state.emas = 100;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about cooldown timing.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 0, y: 0 }, TowerKind::MenaraPemanah)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        // Chebyshev distance 1: the closest possible in-range target, so
        // the old distance-derived cooldown would have been as short as
        // it ever gets (1 tick). The fixed cooldown must still take its
        // full 1.0s (3 calls, per `attack_cooldown_secs`'s
        // check-then-decrement pattern) regardless of distance.
        hp: 10,
        position: GridPosition { x: 1, y: 0 },
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0); // shot 1 fired
    assert_eq!(state.tower_attack_targets.len(), 1);
    assert_eq!(state.tower_attack_targets[0].target_id, 1);

    // Still on cooldown for the next two ticks, regardless of how close
    // the target was — cooldown and travel distance are independent.
    state.advance_tick(0.0);
    assert!(state.tower_attack_targets.is_empty());
    state.advance_tick(0.0);
    assert!(state.tower_attack_targets.is_empty());

    // Only now — 3 calls after the first shot — is the fixed cooldown
    // spent and the tower free to fire again.
    state.advance_tick(0.0);
    assert_eq!(state.tower_attack_targets.len(), 1);
    assert_eq!(state.tower_attack_targets[0].target_id, 1);
}

#[test]
fn enemy_dies_and_awards_emas_when_hp_reaches_zero() {
    let mut state = minimal_state();
    state.emas = 100;
    state
        .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 5,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: None,
    });
    let emas_before = state.emas;

    state.advance_tick(0.0);

    assert!(state.enemies.is_empty());
    assert_eq!(
        state.emas,
        emas_before + EnemyKind::PrajuritRival.emas_reward()
    );
}

#[test]
fn menara_sumpitan_hit_deals_instant_damage_and_applies_poison() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower damage/poison.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PerampokBayangan,
        hp: 30,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.0);

    // Ranged: `resolve_tower_damage` only records the shot — nothing is
    // damaged or poisoned until the Bevy layer's projectile actually
    // reaches the enemy and calls `apply_ranged_hit`.
    assert_eq!(state.enemies[0].hp, 30);
    assert_eq!(state.enemies[0].poison, None);
    let instant_damage = tower_stats(TowerKind::MenaraSumpitan, 1).damage;
    let poison_magnitude = TowerKind::MenaraSumpitan.poison_magnitude(1).unwrap();
    let target = state.tower_attack_targets[0];
    assert_eq!(target.damage, i32::try_from(instant_damage).unwrap());
    assert_eq!(
        target.poison,
        Some(PoisonStatus {
            magnitude: i32::try_from(poison_magnitude).unwrap(),
            remaining_ticks: POISON_DURATION_TICKS,
        })
    );

    // The dart "arrives": both its damage and its poison land at once.
    state.apply_ranged_hit(target.target_id, target.damage, target.poison);

    assert_eq!(
        state.enemies[0].hp,
        30 - i32::try_from(instant_damage).unwrap()
    );
    assert_eq!(
        state.enemies[0].poison,
        Some(PoisonStatus {
            magnitude: i32::try_from(poison_magnitude).unwrap(),
            remaining_ticks: POISON_DURATION_TICKS,
        })
    );
}

#[test]
fn poison_ticks_down_and_applies_damage_across_multiple_ticks_then_expires() {
    let mut state = minimal_state();
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about poison ticking.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PerampokBayangan,
        hp: 30,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: Some(PoisonStatus {
            magnitude: 3,
            remaining_ticks: 2,
        }),
    });

    state.advance_tick(0.0);
    assert_eq!(state.enemies[0].hp, 27);
    assert_eq!(
        state.enemies[0].poison,
        Some(PoisonStatus {
            magnitude: 3,
            remaining_ticks: 1
        })
    );

    state.advance_tick(0.0);
    assert_eq!(state.enemies[0].hp, 24);
    assert_eq!(state.enemies[0].poison, None);

    // Poison expired: a further tick deals no more damage.
    state.advance_tick(0.0);
    assert_eq!(state.enemies[0].hp, 24);
}

#[test]
fn repeat_hit_on_an_already_poisoned_enemy_refreshes_rather_than_stacks() {
    let mut state = minimal_state();
    state.emas = 100;
    state.rank = Rank::Kopral;
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // add unrelated damage — this test is only about tower damage/poison.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state
        .place_tower(GridPosition { x: 1, y: 0 }, TowerKind::MenaraSumpitan)
        .expect("placement on an open cell should succeed");
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::KomandanBayangan,
        hp: 200,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        // A stale application from some earlier, different source: a
        // much higher magnitude, and still running when the Sumpitan's
        // dart lands (it has to outlive the dart's travel time for this
        // to test refreshing rather than a natural expiry).
        poison: Some(PoisonStatus {
            magnitude: 50,
            remaining_ticks: 3,
        }),
    });

    // The dart is queued this tick — still just recorded, not landed —
    // while the stale poison keeps ticking down independently.
    state.advance_tick(0.0);
    assert_eq!(
        state.enemies[0].poison,
        Some(PoisonStatus {
            magnitude: 50,
            remaining_ticks: 2,
        }),
        "the stale application should still be ticking while the dart is in flight"
    );

    // The dart "arrives".
    let target = state.tower_attack_targets[0];
    state.apply_ranged_hit(target.target_id, target.damage, target.poison);

    let poison_magnitude = TowerKind::MenaraSumpitan.poison_magnitude(1).unwrap();
    // Refreshed to the new hit's magnitude/duration, not summed with
    // the stale 999-magnitude application.
    assert_eq!(
        state.enemies[0].poison,
        Some(PoisonStatus {
            magnitude: i32::try_from(poison_magnitude).unwrap(),
            remaining_ticks: POISON_DURATION_TICKS,
        })
    );
}

#[test]
fn enemy_killed_by_poison_damage_alone_is_removed_and_awards_emas() {
    let mut state = minimal_state();
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // also contribute damage — this test is only about poison alone.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PemanahBayangan,
        hp: 3,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: Some(PoisonStatus {
            magnitude: 3,
            remaining_ticks: 1,
        }),
    });
    let emas_before = state.emas;

    state.advance_tick(0.0);

    assert!(state.enemies.is_empty());
    assert_eq!(
        state.emas,
        emas_before + EnemyKind::PemanahBayangan.emas_reward()
    );
}

#[test]
fn enemy_reaching_the_gate_reduces_nyawa_rakyat_and_is_removed() {
    let mut state = minimal_state();
    let last_index = state.path.len() - 1;
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: state.path[last_index],
        path_index: last_index,
        progress: 0.0,
        poison: None,
    });
    let nyawa_before = state.nyawa_rakyat;

    state.advance_tick(1.0);

    assert!(state.enemies.is_empty());
    assert_eq!(
        state.nyawa_rakyat,
        nyawa_before - EnemyKind::PrajuritRival.gate_damage()
    );
}

#[test]
#[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
fn enemy_moves_along_the_path_according_to_its_speed() {
    let mut state = minimal_state();
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: state.path[0],
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(0.5);

    let expected_progress = EnemyKind::PrajuritRival.speed() * 0.5;
    assert_eq!(state.enemies[0].path_index, 0);
    assert_eq!(state.enemies[0].position, state.path[0]);
    assert_eq!(state.enemies[0].progress, expected_progress);
}

#[test]
#[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
fn pengintai_bayangan_moves_along_the_path_according_to_its_speed() {
    let mut state = minimal_state();
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack can't
    // kill the frail scout before movement is asserted.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PengintaiBayangan,
        hp: EnemyKind::PengintaiBayangan.max_hp(),
        position: state.path[0],
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    // speed 2.0 * dt 0.25 == 0.5: half a cell, so the scout stays on
    // its starting cell with sub-cell progress only.
    state.advance_tick(0.25);

    let expected_progress = EnemyKind::PengintaiBayangan.speed() * 0.25;
    assert_eq!(state.enemies[0].path_index, 0);
    assert_eq!(state.enemies[0].position, state.path[0]);
    assert_eq!(state.enemies[0].progress, expected_progress);
}

#[test]
fn pengintai_bayangan_killed_awards_its_emas_reward() {
    let mut state = minimal_state();
    // Out of Wira's `WIRA_ATTACK_RANGE` so his automatic attack doesn't
    // also contribute damage — this test is only about the reward.
    state.wira.position = GridPosition { x: -10, y: -10 };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PengintaiBayangan,
        hp: 3,
        position: GridPosition { x: 1, y: 1 },
        path_index: 1,
        progress: 0.0,
        poison: Some(PoisonStatus {
            magnitude: 3,
            remaining_ticks: 1,
        }),
    });
    let emas_before = state.emas;

    state.advance_tick(0.0);

    assert!(state.enemies.is_empty());
    assert_eq!(
        state.emas,
        emas_before + EnemyKind::PengintaiBayangan.emas_reward()
    );
}

#[test]
fn pengintai_bayangan_stats_differ_from_every_other_archetype() {
    let scout = EnemyKind::PengintaiBayangan;
    for other in [
        EnemyKind::PerampokBayangan,
        EnemyKind::PemanahBayangan,
        EnemyKind::PrajuritRival,
        EnemyKind::KomandanBayangan,
    ] {
        // The scout's defining read, as its variant doc claims:
        // strictly the frailest and strictly the fastest archetype.
        assert!(scout.max_hp() < other.max_hp());
        assert!(scout.speed() > other.speed());
    }
}

#[test]
fn enemy_moving_multiple_cells_in_one_tick_advances_path_index_correctly() {
    let mut state = minimal_state();
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: state.path[0],
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    // speed 1.2 * dt 2.0 == 2.4: crosses two full cells (path has 3
    // cells, so this lands exactly on the last one without reaching
    // the gate).
    state.advance_tick(2.0);

    assert_eq!(state.enemies.len(), 1);
    assert_eq!(state.enemies[0].path_index, 2);
    assert_eq!(state.enemies[0].position, state.path[2]);
}

#[test]
#[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
fn wave_countdown_ticks_down_each_tick() {
    let mut state = state_with_one_wave();

    state.advance_tick(TICK_DURATION_SECS);

    assert_eq!(state.wave_timer, 1.5);
    assert_eq!(state.wave_phase, WavePhase::Countdown);
}

#[test]
fn wave_auto_starts_and_spawns_its_first_enemy_once_the_countdown_elapses() {
    let mut state = state_with_one_wave();

    // countdown is 2.0s; 4 ticks of 0.5s exactly exhausts it.
    for _ in 0..4 {
        state.advance_tick(TICK_DURATION_SECS);
    }

    assert_eq!(state.enemies.len(), 1);
    assert_eq!(state.enemies[0].kind, EnemyKind::PrajuritRival);
    assert_eq!(
        state.wave_phase,
        WavePhase::Spawning {
            entry: 0,
            spawned: 1
        }
    );
}

#[test]
fn wave_spawns_are_staggered_by_spawn_interval() {
    let mut state = state_with_one_wave();

    // 4 ticks to clear the countdown and spawn the first enemy, then 2
    // more (spawn_interval == 1.0s) to spawn the second of the same
    // entry (count == 2).
    for _ in 0..6 {
        state.advance_tick(TICK_DURATION_SECS);
    }

    assert_eq!(state.enemies.len(), 2);
    assert!(
        state
            .enemies
            .iter()
            .all(|enemy| enemy.kind == EnemyKind::PrajuritRival)
    );
    assert_eq!(
        state.wave_phase,
        WavePhase::Spawning {
            entry: 1,
            spawned: 0
        }
    );
}

#[test]
#[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
fn wave_advances_to_the_next_wave_once_all_entries_have_spawned() {
    let mut state = minimal_state();
    state.waves = vec![
        Wave {
            countdown: 0.5,
            entries: vec![WaveEntry {
                kind: EnemyKind::PrajuritRival,
                count: 1,
                spawn_interval: 0.5,
            }],
        },
        Wave {
            countdown: 3.0,
            entries: vec![WaveEntry {
                kind: EnemyKind::PerampokBayangan,
                count: 1,
                spawn_interval: 0.5,
            }],
        },
    ];
    state.wave_timer = 0.5;
    state.wave_phase = WavePhase::Countdown;

    state.advance_tick(0.5);

    assert_eq!(state.enemies.len(), 1);
    assert_eq!(state.wave_index, 1);
    assert_eq!(state.wave_phase, WavePhase::Countdown);
    assert_eq!(state.wave_timer, 3.0);
}

#[test]
fn wave_phase_is_finished_once_the_last_wave_completes() {
    let mut state = minimal_state();
    state.waves = vec![Wave {
        countdown: 0.5,
        entries: vec![WaveEntry {
            kind: EnemyKind::PrajuritRival,
            count: 1,
            spawn_interval: 0.5,
        }],
    }];
    state.wave_timer = 0.5;
    state.wave_phase = WavePhase::Countdown;

    state.advance_tick(0.5);

    assert_eq!(state.enemies.len(), 1);
    assert_eq!(state.wave_index, 1);
    assert_eq!(state.wave_phase, WavePhase::Finished);
}

/// The Bevy layer keys one `Entity` per enemy off `EnemyUnit::id` and
/// holds it in an in-flight `Projectile`, so a reused id would silently
/// re-point a shot at a different enemy — ids must stay unique even
/// across deaths.
#[test]
fn spawned_enemies_get_unique_ids_that_are_never_reused_after_a_death() {
    let mut state = state_with_one_wave();
    state.wave_timer = 0.0;
    state.wave_phase = WavePhase::Spawning {
        entry: 0,
        spawned: 0,
    };

    state.advance_tick(0.0);
    state.advance_tick(1.0);
    let first_ids: Vec<u32> = state.enemies.iter().map(|enemy| enemy.id).collect();
    assert_eq!(first_ids, vec![0, 1]);

    // Kill everything, then spawn again: the next id continues past the
    // dead ones rather than restarting at the now-free 0.
    for enemy in &mut state.enemies {
        enemy.hp = 0;
    }
    state.advance_tick(1.0);
    assert!(state.enemies.iter().all(|enemy| enemy.id >= 2));
    assert_eq!(state.next_enemy_id, 3);
}

#[test]
#[allow(clippy::float_cmp)] // deterministic single-step arithmetic, not accumulated error
fn start_next_wave_ends_the_countdown_early_and_awards_the_bonus() {
    let mut state = state_with_one_wave();
    let emas_before = state.emas;

    assert_eq!(state.start_next_wave(), Ok(EARLY_WAVE_BONUS_EMAS));

    assert_eq!(state.emas, emas_before + EARLY_WAVE_BONUS_EMAS);
    assert_eq!(state.wave_timer, 0.0);
    assert_eq!(
        state.wave_phase,
        WavePhase::Spawning {
            entry: 0,
            spawned: 0
        }
    );
}

#[test]
fn start_next_wave_is_rejected_while_a_wave_is_already_spawning_leaving_state_unchanged() {
    let mut state = state_with_one_wave();
    state
        .start_next_wave()
        .expect("first call during Countdown should succeed");

    let before = state.clone();
    assert_eq!(
        state.start_next_wave(),
        Err(WaveActionError::WaveAlreadyInProgress)
    );
    assert_eq!(state, before);
}

#[test]
fn start_next_wave_is_rejected_once_all_waves_are_finished_leaving_state_unchanged() {
    let mut state = minimal_state();
    let before = state.clone();

    assert_eq!(state.start_next_wave(), Err(WaveActionError::NoMoreWaves));
    assert_eq!(state, before);
}

#[test]
fn outcome_is_defeat_once_nyawa_rakyat_reaches_zero_even_mid_wave() {
    let mut state = state_with_one_wave();
    state.nyawa_rakyat = 0;
    assert_eq!(state.outcome(), LevelOutcome::Defeat);
}

#[test]
fn outcome_is_victory_once_all_waves_finish_with_no_enemies_left() {
    let state = minimal_state();
    assert_eq!(state.wave_phase, WavePhase::Finished);
    assert!(state.enemies.is_empty());
    assert_eq!(state.outcome(), LevelOutcome::Victory);
}

#[test]
fn outcome_is_in_progress_when_finished_but_enemies_still_on_the_path() {
    let mut state = minimal_state();
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 20,
        position: state.path[0],
        path_index: 0,
        progress: 0.0,
        poison: None,
    });
    assert_eq!(state.outcome(), LevelOutcome::InProgress);
}

#[test]
fn outcome_is_in_progress_mid_wave_with_nyawa_rakyat_remaining() {
    let state = state_with_one_wave();
    assert_eq!(state.outcome(), LevelOutcome::InProgress);
}

#[test]
fn outcome_prefers_defeat_over_a_simultaneous_victory() {
    let mut state = minimal_state();
    state.nyawa_rakyat = 0;
    assert_eq!(state.wave_phase, WavePhase::Finished);
    assert!(state.enemies.is_empty());
    assert_eq!(state.outcome(), LevelOutcome::Defeat);
}

#[test]
fn komandan_bayangan_is_a_tougher_costlier_leak_than_a_regular_enemy() {
    // Mini-boss (#41) stats must be mechanically distinct from every
    // regular Babak I archetype: much higher HP (harder to kill by the
    // time it reaches the gate) and much higher gate damage (costlier
    // to let through), not just a relabeled regular enemy.
    for regular in [
        EnemyKind::PerampokBayangan,
        EnemyKind::PemanahBayangan,
        EnemyKind::PrajuritRival,
    ] {
        assert!(EnemyKind::KomandanBayangan.max_hp() > regular.max_hp());
        assert!(EnemyKind::KomandanBayangan.gate_damage() > regular.gate_damage());
    }
}

#[test]
fn a_leaked_komandan_bayangan_costs_far_more_nyawa_rakyat_than_a_leaked_regular_enemy() {
    // Distinguishes the mini-boss's *resolution* (its effect on state
    // once it reaches the gate) from a regular enemy's, per #41's
    // acceptance criteria.
    let mut boss_state = minimal_state();
    let boss_last_index = boss_state.path.len() - 1;
    boss_state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::KomandanBayangan,
        hp: EnemyKind::KomandanBayangan.max_hp(),
        position: boss_state.path[boss_last_index],
        path_index: boss_last_index,
        progress: 0.0,
        poison: None,
    });
    let boss_nyawa_before = boss_state.nyawa_rakyat;
    boss_state.advance_tick(2.0);

    let mut regular_state = minimal_state();
    let regular_last_index = regular_state.path.len() - 1;
    regular_state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PerampokBayangan,
        hp: EnemyKind::PerampokBayangan.max_hp(),
        position: regular_state.path[regular_last_index],
        path_index: regular_last_index,
        progress: 0.0,
        poison: None,
    });
    let regular_nyawa_before = regular_state.nyawa_rakyat;
    regular_state.advance_tick(2.0);

    assert!(boss_state.enemies.is_empty());
    assert!(regular_state.enemies.is_empty());
    let boss_loss = boss_nyawa_before - boss_state.nyawa_rakyat;
    let regular_loss = regular_nyawa_before - regular_state.nyawa_rakyat;
    assert!(boss_loss > regular_loss);
}

#[test]
fn wira_attacks_enemy_already_in_range_on_first_tick() {
    let mut state = minimal_state();
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: EnemyKind::PrajuritRival.max_hp(),
        position: state.wira.position,
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(TICK_DURATION_SECS);

    assert_eq!(
        state.enemies[0].hp,
        EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
    );
    assert_eq!(state.wira.skill_cooldown, WIRA_ATTACK_COOLDOWN_TICKS);
    assert_eq!(state.wira_attack_targets, vec![1]);
}

#[test]
fn wira_ignores_enemies_outside_range() {
    let mut state = minimal_state();
    let far_position = GridPosition {
        x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap() + 1,
        y: state.wira.position.y,
    };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: EnemyKind::PrajuritRival.max_hp(),
        position: far_position,
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(TICK_DURATION_SECS);

    assert_eq!(state.enemies[0].hp, EnemyKind::PrajuritRival.max_hp());
    assert_eq!(state.wira.skill_cooldown, 0);
    assert!(state.wira_attack_targets.is_empty());
}

#[test]
fn wira_hits_enemy_at_exact_range_boundary() {
    let mut state = minimal_state();
    let boundary_position = GridPosition {
        x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap(),
        y: state.wira.position.y,
    };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: EnemyKind::PrajuritRival.max_hp(),
        position: boundary_position,
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    state.advance_tick(TICK_DURATION_SECS);

    assert_eq!(
        state.enemies[0].hp,
        EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
    );
}

#[test]
fn wira_hits_multiple_enemies_in_range_same_tick() {
    let mut state = minimal_state();
    let near = state.wira.position;
    let far_position = GridPosition {
        x: state.wira.position.x + i32::try_from(WIRA_ATTACK_RANGE).unwrap() + 1,
        y: state.wira.position.y,
    };
    for (id, position) in [(1, near), (2, far_position)] {
        state.enemies.push(EnemyUnit {
            id,
            kind: EnemyKind::PrajuritRival,
            hp: EnemyKind::PrajuritRival.max_hp(),
            position,
            path_index: 0,
            progress: 0.0,
            poison: None,
        });
    }

    state.advance_tick(TICK_DURATION_SECS);

    assert_eq!(
        state.enemies[0].hp,
        EnemyKind::PrajuritRival.max_hp() - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
    );
    assert_eq!(state.enemies[1].hp, EnemyKind::PrajuritRival.max_hp());
    assert_eq!(state.wira_attack_targets, vec![1]);
}

#[test]
fn wira_does_not_attack_again_until_cooldown_elapses() {
    let mut state = minimal_state();
    // A stationary "path" (every cell is Wira's position) so `move_enemies`
    // can advance `path_index` across the several ticks this test runs
    // without the enemy's actual position changing or it ever reaching
    // the gate — this test is only about attack/cooldown timing, not
    // pathing.
    state.path = vec![state.wira.position; 20];
    // Deliberately high HP (rather than `EnemyKind::PrajuritRival::max_hp()`,
    // which is 20 — less than two `WIRA_ATTACK_DAMAGE` hits) so the enemy
    // survives both attacks this test exercises; dying and being removed
    // by `resolve_deaths` would make the later `state.enemies[0]` index
    // panic instead of testing cooldown gating.
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: 100,
        position: state.wira.position,
        path_index: 0,
        progress: 0.0,
        poison: None,
    });
    state.advance_tick(TICK_DURATION_SECS);
    let hp_after_first_hit = state.enemies[0].hp;

    // `resolve_wira_attack` only decrements the cooldown while it's
    // above zero (never attacking on that same tick), so it takes
    // `WIRA_ATTACK_COOLDOWN_TICKS` silent ticks — not
    // `WIRA_ATTACK_COOLDOWN_TICKS - 1` — before cooldown reaches zero
    // and the *following* tick attacks again.
    for _ in 0..WIRA_ATTACK_COOLDOWN_TICKS {
        state.advance_tick(TICK_DURATION_SECS);
        assert_eq!(state.enemies[0].hp, hp_after_first_hit);
        assert!(state.wira_attack_targets.is_empty());
    }

    state.advance_tick(TICK_DURATION_SECS);
    assert_eq!(
        state.enemies[0].hp,
        hp_after_first_hit - i32::try_from(WIRA_ATTACK_DAMAGE).unwrap()
    );
    assert_eq!(state.wira.skill_cooldown, WIRA_ATTACK_COOLDOWN_TICKS);
}

#[test]
fn wira_stays_ready_without_starting_cooldown_while_no_enemy_is_in_range() {
    let mut state = minimal_state();

    for _ in 0..10 {
        state.advance_tick(TICK_DURATION_SECS);
        assert_eq!(state.wira.skill_cooldown, 0);
        assert!(state.wira_attack_targets.is_empty());
    }
}

#[test]
fn move_wira_repositions_to_an_open_cell() {
    let mut state = minimal_state();
    let target = GridPosition { x: 1, y: 0 };

    assert_eq!(state.move_wira(target), Ok(()));
    assert_eq!(state.wira.position, target);
}

#[test]
fn move_wira_rejects_out_of_bounds_cell_leaving_state_unchanged() {
    let mut state = minimal_state();
    let before = state.clone();

    assert_eq!(
        state.move_wira(GridPosition { x: 5, y: 5 }),
        Err(WiraMoveError::OutOfBounds)
    );
    assert_eq!(state, before);
}

#[test]
fn move_wira_rejects_cell_on_the_path_leaving_state_unchanged() {
    let mut state = minimal_state();
    let before = state.clone();

    assert_eq!(
        state.move_wira(GridPosition { x: 1, y: 1 }),
        Err(WiraMoveError::CellOnPath)
    );
    assert_eq!(state, before);
}

#[test]
fn move_wira_rejects_cell_occupied_by_a_tower_leaving_state_unchanged() {
    let mut state = minimal_state();
    state.emas = 100;
    let target = GridPosition { x: 1, y: 0 };
    state
        .place_tower(target, TowerKind::MenaraTombak)
        .expect("placement on an open cell should succeed");

    let before = state.clone();
    assert_eq!(state.move_wira(target), Err(WiraMoveError::CellOccupied));
    assert_eq!(state, before);
}

#[test]
fn move_wira_onto_a_cell_with_an_enemy_succeeds() {
    let mut state = minimal_state();
    let target = GridPosition { x: 1, y: 0 };
    state.enemies.push(EnemyUnit {
        id: 1,
        kind: EnemyKind::PrajuritRival,
        hp: EnemyKind::PrajuritRival.max_hp(),
        position: target,
        path_index: 0,
        progress: 0.0,
        poison: None,
    });

    assert_eq!(state.move_wira(target), Ok(()));
    assert_eq!(state.wira.position, target);
}
