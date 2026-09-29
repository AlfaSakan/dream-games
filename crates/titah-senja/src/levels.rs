//! Babak I's level data (#38): grid geometry, fixed path, and wave
//! sequence per level, expressed as data rather than one hand-duplicated
//! `GameState`-building function per level (ADR-0004-style: level content
//! is authored data, not hardcoded logic).

use crate::game::{
    EnemyKind, GameState, GridPosition, Rank, Wave, WaveEntry, WavePhase, WiraState,
};

/// How many levels Babak I ships. Shared with `progress.rs` so the
/// level-data table and the save-state array size can't drift apart.
pub const BABAK_I_LEVEL_COUNT: usize = 3;

/// One level's authored content: everything [`LevelDefinition::build`]
/// needs to produce a fresh [`GameState`] for it.
pub struct LevelDefinition {
    pub grid_width: i32,
    pub grid_height: i32,
    pub path: Vec<GridPosition>,
    pub waves: Vec<Wave>,
    pub starting_emas: u32,
    pub starting_nyawa_rakyat: u32,
}

impl LevelDefinition {
    /// Builds a fresh, unplayed [`GameState`] from this level's data: no
    /// towers or enemies yet, Wira at the path's spawn cell, the first wave
    /// counting down (or `Finished` immediately if the level has no waves).
    #[must_use]
    pub fn build(&self) -> GameState {
        let wave_timer = self.waves.first().map_or(0.0, |wave| wave.countdown);
        let wave_phase = if self.waves.is_empty() {
            WavePhase::Finished
        } else {
            WavePhase::Countdown
        };
        GameState {
            grid_width: self.grid_width,
            grid_height: self.grid_height,
            path: self.path.clone(),
            towers: Vec::new(),
            enemies: Vec::new(),
            wira: WiraState {
                position: self.path[0],
                skill_cooldown: 0,
            },
            wira_attack_targets: Vec::new(),
            tower_attack_targets: Vec::new(),
            waves: self.waves.clone(),
            wave_index: 0,
            wave_timer,
            wave_phase,
            emas: self.starting_emas,
            nyawa_rakyat: self.starting_nyawa_rakyat,
            max_nyawa_rakyat: self.starting_nyawa_rakyat,
            // Babak I never grants Rank Kopral+ — later Babak's own
            // tickets (e.g. #40) are responsible for raising this.
            rank: Rank::Prajurit,
        }
    }
}

/// Babak I's 3 levels, in play order (index 0 = level 1). Level geometry
/// and wave composition/timing are placeholder, tunable data (same posture
/// as #32/#36's placeholder economy values), not final balance. Level 3's
/// last wave is the Komandan Bayangan mini-boss (#41), Babak I's climax.
#[must_use]
pub fn babak_1_levels() -> [LevelDefinition; BABAK_I_LEVEL_COUNT] {
    [level_1(), level_2(), level_3()]
}

/// A single-bend path entering the left edge, crossing the grid, then
/// bending down to the bottom edge, followed by 3 waves covering all three
/// `EnemyKind` archetypes.
fn level_1() -> LevelDefinition {
    let mut path = Vec::new();
    for x in 0..=7 {
        path.push(GridPosition { x, y: 4 });
    }
    for y in 5..=7 {
        path.push(GridPosition { x: 7, y });
    }

    LevelDefinition {
        grid_width: 12,
        grid_height: 8,
        path,
        waves: vec![
            Wave {
                countdown: 5.0,
                entries: vec![WaveEntry {
                    kind: EnemyKind::PrajuritRival,
                    count: 4,
                    spawn_interval: 1.0,
                }],
            },
            Wave {
                countdown: 8.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 3,
                        spawn_interval: 1.5,
                    },
                    WaveEntry {
                        kind: EnemyKind::PrajuritRival,
                        count: 2,
                        spawn_interval: 1.0,
                    },
                ],
            },
            Wave {
                countdown: 10.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 4,
                        spawn_interval: 0.8,
                    },
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 2,
                        spawn_interval: 1.5,
                    },
                ],
            },
        ],
        starting_emas: 100,
        starting_nyawa_rakyat: 20,
    }
}

/// An S-bend path (down, across, down) and 4 tougher waves — Babak I's
/// mid-chapter difficulty step up from level 1.
fn level_2() -> LevelDefinition {
    let mut path = Vec::new();
    for y in 0..=3 {
        path.push(GridPosition { x: 2, y });
    }
    for x in 2..=9 {
        path.push(GridPosition { x, y: 3 });
    }
    for y in 4..=7 {
        path.push(GridPosition { x: 9, y });
    }

    LevelDefinition {
        grid_width: 12,
        grid_height: 8,
        path,
        waves: vec![
            Wave {
                countdown: 5.0,
                entries: vec![WaveEntry {
                    kind: EnemyKind::PrajuritRival,
                    count: 5,
                    spawn_interval: 0.9,
                }],
            },
            Wave {
                countdown: 7.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 5,
                        spawn_interval: 0.7,
                    },
                    WaveEntry {
                        kind: EnemyKind::PrajuritRival,
                        count: 3,
                        spawn_interval: 0.9,
                    },
                ],
            },
            Wave {
                countdown: 8.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 5,
                        spawn_interval: 1.2,
                    },
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 3,
                        spawn_interval: 0.7,
                    },
                ],
            },
            Wave {
                countdown: 10.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 4,
                        spawn_interval: 1.0,
                    },
                    WaveEntry {
                        kind: EnemyKind::PrajuritRival,
                        count: 4,
                        spawn_interval: 0.8,
                    },
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 4,
                        spawn_interval: 0.6,
                    },
                ],
            },
        ],
        starting_emas: 130,
        starting_nyawa_rakyat: 20,
    }
}

/// A longer zigzag path and 5 waves — Babak I's closing level, ending in
/// the Komandan Bayangan mini-boss wave.
fn level_3() -> LevelDefinition {
    let mut path = Vec::new();
    for x in 0..=3 {
        path.push(GridPosition { x, y: 1 });
    }
    for y in 1..=5 {
        path.push(GridPosition { x: 3, y });
    }
    for x in 4..=8 {
        path.push(GridPosition { x, y: 5 });
    }
    for y in (1..=5).rev() {
        path.push(GridPosition { x: 8, y });
    }
    for x in 9..=11 {
        path.push(GridPosition { x, y: 1 });
    }

    LevelDefinition {
        grid_width: 12,
        grid_height: 8,
        path,
        waves: vec![
            Wave {
                countdown: 5.0,
                entries: vec![WaveEntry {
                    kind: EnemyKind::PrajuritRival,
                    count: 6,
                    spawn_interval: 0.8,
                }],
            },
            Wave {
                countdown: 7.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 6,
                        spawn_interval: 0.6,
                    },
                    WaveEntry {
                        kind: EnemyKind::PrajuritRival,
                        count: 4,
                        spawn_interval: 0.8,
                    },
                ],
            },
            Wave {
                countdown: 8.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 6,
                        spawn_interval: 1.0,
                    },
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 4,
                        spawn_interval: 0.6,
                    },
                ],
            },
            Wave {
                countdown: 9.0,
                entries: vec![
                    WaveEntry {
                        kind: EnemyKind::PerampokBayangan,
                        count: 5,
                        spawn_interval: 0.9,
                    },
                    WaveEntry {
                        kind: EnemyKind::PrajuritRival,
                        count: 5,
                        spawn_interval: 0.7,
                    },
                    WaveEntry {
                        kind: EnemyKind::PemanahBayangan,
                        count: 5,
                        spawn_interval: 0.5,
                    },
                ],
            },
            // Komandan Bayangan mini-boss (#41): the chapter's climax,
            // distinct from the regular waves above by a single high-HP,
            // high-gate-damage enemy rather than a swarm.
            Wave {
                countdown: 12.0,
                entries: vec![WaveEntry {
                    kind: EnemyKind::KomandanBayangan,
                    count: 1,
                    spawn_interval: 0.8,
                }],
            },
        ],
        starting_emas: 160,
        starting_nyawa_rakyat: 20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn babak_1_levels_ships_three_levels() {
        assert_eq!(babak_1_levels().len(), BABAK_I_LEVEL_COUNT);
    }

    #[test]
    fn level_1_path_runs_from_left_edge_to_bottom_edge() {
        let state = level_1().build();
        assert_eq!(state.path.first(), Some(&GridPosition { x: 0, y: 4 }));
        assert_eq!(state.path.last(), Some(&GridPosition { x: 7, y: 7 }));
        assert!(state.towers.is_empty());
        assert!(state.enemies.is_empty());
    }

    #[test]
    fn every_level_starts_wira_at_the_path_spawn_with_no_towers_or_enemies() {
        for level in babak_1_levels() {
            let state = level.build();
            assert_eq!(state.wira.position, state.path[0]);
            assert_eq!(state.wira.skill_cooldown, 0);
            assert!(state.towers.is_empty());
            assert!(state.enemies.is_empty());
        }
    }

    #[test]
    #[allow(clippy::float_cmp)] // deterministic assignment from the same field, not accumulated error
    fn every_level_starts_in_progress_with_its_first_wave_counting_down() {
        use crate::game::LevelOutcome;
        for level in babak_1_levels() {
            let state = level.build();
            assert_eq!(state.wave_phase, WavePhase::Countdown);
            assert_eq!(state.wave_timer, level.waves[0].countdown);
            assert_eq!(state.outcome(), LevelOutcome::InProgress);
        }
    }

    #[test]
    fn every_level_starts_at_full_nyawa_rakyat() {
        for level in babak_1_levels() {
            let state = level.build();
            assert_eq!(state.nyawa_rakyat, level.starting_nyawa_rakyat);
            assert_eq!(state.max_nyawa_rakyat, state.nyawa_rakyat);
        }
    }

    #[test]
    fn level_1_has_three_placeholder_waves_covering_all_three_archetypes() {
        let state = level_1().build();
        assert_eq!(state.waves.len(), 3);

        let kinds: Vec<EnemyKind> = state
            .waves
            .iter()
            .flat_map(|wave| wave.entries.iter().map(|entry| entry.kind))
            .collect();
        assert!(kinds.contains(&EnemyKind::PerampokBayangan));
        assert!(kinds.contains(&EnemyKind::PemanahBayangan));
        assert!(kinds.contains(&EnemyKind::PrajuritRival));
    }

    #[test]
    fn level_3_final_wave_is_the_komandan_bayangan_mini_boss() {
        let state = level_3().build();
        assert_eq!(state.waves.len(), 5);
        let final_wave = state.waves.last().unwrap();
        assert_eq!(final_wave.entries.len(), 1);
        assert_eq!(final_wave.entries[0].kind, EnemyKind::KomandanBayangan);
    }
}
