//! Pure-Rust game-logic seam: no Bevy dependency.
//!
//! `GameState` is the single boundary through which the Bevy layer talks to
//! game rules, mirroring `crypt-crawler`'s `game.rs`/`combat.rs` split (see
//! issue #32 and ADR-0004). All rule logic for tower placement, enemy
//! movement/combat, Wira's skill, and wave progression belongs here in later
//! tickets — never in a Bevy `System`/`Component`.

/// A single cell on the fixed grid, in grid (not world/pixel) coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    pub x: i32,
    pub y: i32,
}

/// Rank Prajurit's two Tower Archetypes (`CONTEXT.md`): a melee
/// adjacent-only tower and a ranged one. Later Rank unlock more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerKind {
    /// Melee Tower Archetype: cheap, hits hard, adjacent cells only.
    MenaraTombak,
    /// Ranged Tower Archetype: pricier, lower damage, reaches further.
    MenaraPemanah,
}

/// The highest tier a tower can be upgraded to (`CONTEXT.md`: every Tower
/// Archetype has a 3-tier upgrade path).
pub const MAX_TOWER_TIER: u8 = 3;

/// Share of a tower's total Emas spend that `sell_tower` refunds, as a
/// percentage. Placeholder economy value (see [`TowerKind::place_cost`]).
pub const SELL_REFUND_PERCENT: u32 = 50;

impl TowerKind {
    /// Emas charged to place a tier-1 tower of this archetype.
    ///
    /// **Placeholder economy.** These numbers, [`TowerKind::base_damage`],
    /// [`TowerKind::range`], [`TowerKind::upgrade_cost`], the tier damage
    /// multipliers in [`tower_stats`], and [`SELL_REFUND_PERCENT`] are
    /// first-pass, tunable values for this ticket (#34) — the same
    /// placeholder posture as `babak_1_level_1`'s geometry, not final
    /// balance. Balance passes belong to the Babak I authoring tickets.
    #[must_use]
    pub fn place_cost(self) -> u32 {
        match self {
            Self::MenaraTombak => 20,
            Self::MenaraPemanah => 30,
        }
    }

    /// Damage of a tier-1 tower of this archetype, before tier scaling.
    /// Placeholder economy value (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn base_damage(self) -> u32 {
        match self {
            Self::MenaraTombak => 5,
            Self::MenaraPemanah => 3,
        }
    }

    /// Attack range in grid cells. Fixed per archetype — tiers scale damage
    /// only, so a melee tower never becomes ranged.
    /// Placeholder economy value (see [`TowerKind::place_cost`]).
    #[must_use]
    pub fn range(self) -> u32 {
        match self {
            Self::MenaraTombak => 1,
            Self::MenaraPemanah => 3,
        }
    }

    /// Emas charged to upgrade a tower of this archetype from `from_tier` to
    /// `from_tier + 1`, or `None` when `from_tier` is already
    /// [`MAX_TOWER_TIER`] (or out of range).
    ///
    /// Placeholder economy value (see [`TowerKind::place_cost`]): the cost is
    /// `place_cost * from_tier`, so later tiers get progressively pricier.
    #[must_use]
    pub fn upgrade_cost(self, from_tier: u8) -> Option<u32> {
        if from_tier == 0 || from_tier >= MAX_TOWER_TIER {
            return None;
        }
        Some(self.place_cost() * u32::from(from_tier))
    }
}

/// A tower's combat numbers at a given tier. Pure data for now: no combat
/// system consumes it yet (#36 is blocked), so nothing here is wired into
/// an attack loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TowerStats {
    pub damage: u32,
    pub range: u32,
}

/// Combat numbers for `kind` at `tier`, scaling damage only.
///
/// Placeholder economy values (see [`TowerKind::place_cost`]): tier 1/2/3
/// multiply base damage by 1.0x/1.5x/2.0x, floored. The multiplier is
/// expressed as halves (`2/2`, `3/2`, `4/2`) so the math stays integer.
/// Tiers outside `1..=MAX_TOWER_TIER` are clamped into range.
#[must_use]
pub fn tower_stats(kind: TowerKind, tier: u8) -> TowerStats {
    let tier = tier.clamp(1, MAX_TOWER_TIER);
    let damage_halves = u32::from(tier) + 1;
    TowerStats {
        damage: kind.base_damage() * damage_halves / 2,
        range: kind.range(),
    }
}

/// A tower placed on the grid: which archetype, how far up its 3-tier
/// upgrade path it is, and the running total of Emas sunk into it
/// (placement + every upgrade), which is what `sell_tower` refunds from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedTower {
    pub position: GridPosition,
    pub kind: TowerKind,
    /// Always in `1..=MAX_TOWER_TIER`.
    pub tier: u8,
    pub emas_spent: u32,
}

/// Why a `place_tower`/`upgrade_tower`/`sell_tower` call was rejected. Every
/// rejection leaves `GameState` untouched, so the Bevy layer can surface the
/// reason without having to undo anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerActionError {
    /// The target cell lies outside the grid.
    OutOfBounds,
    /// The target cell is on the enemy path, which must stay walkable
    /// (ADR-0004: the path is fixed level data, never re-routed around
    /// towers).
    CellOnPath,
    /// Another tower already stands on the target cell.
    CellOccupied,
    /// The target cell holds no tower to upgrade or sell.
    NoTowerAtCell,
    /// The tower is already at [`MAX_TOWER_TIER`].
    AlreadyMaxTier,
    /// The player cannot afford the placement or upgrade.
    NotEnoughEmas,
}

/// An enemy walking the fixed path. Only position and HP exist at this
/// stage; archetype and movement/combat resolution are added by the enemy
/// wave ticket (#36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemyUnit {
    pub position: GridPosition,
    pub hp: i32,
}

/// Wira's state as the map's hero unit (ADR-0004) — a movable position and
/// his active skill's cooldown. Skill effects/use are added by #39.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiraState {
    pub position: GridPosition,
    pub skill_cooldown: u32,
}

/// The full simulation state for one Titah Senja level: grid, fixed path,
/// placed towers, active enemies, Wira, wave progress, and the two resources
/// (Emas, Nyawa Rakyat) from `CONTEXT.md`'s domain vocabulary.
#[derive(Debug, Clone, PartialEq)]
pub struct GameState {
    pub grid_width: i32,
    pub grid_height: i32,
    /// Ordered path cells from spawn to the kingdom's gate (ADR-0004: level
    /// data, never recomputed from tower placement).
    pub path: Vec<GridPosition>,
    pub towers: Vec<PlacedTower>,
    pub enemies: Vec<EnemyUnit>,
    pub wira: WiraState,
    pub wave_index: u32,
    pub wave_timer: f32,
    pub emas: u32,
    pub nyawa_rakyat: u32,
}

impl GameState {
    pub(crate) fn is_path_cell(&self, position: GridPosition) -> bool {
        self.path.contains(&position)
    }

    fn is_in_bounds(&self, position: GridPosition) -> bool {
        position.x >= 0
            && position.y >= 0
            && position.x < self.grid_width
            && position.y < self.grid_height
    }

    /// The tower standing on `position`, if any.
    #[must_use]
    pub fn tower_at(&self, position: GridPosition) -> Option<&PlacedTower> {
        self.towers.iter().find(|t| t.position == position)
    }

    fn tower_index_at(&self, position: GridPosition) -> Option<usize> {
        self.towers.iter().position(|t| t.position == position)
    }

    /// Places a tier-1 tower of `kind` on `position`, charging its
    /// [`TowerKind::place_cost`] in Emas.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell is off-grid, on the
    /// enemy path, already occupied, or unaffordable.
    pub fn place_tower(
        &mut self,
        position: GridPosition,
        kind: TowerKind,
    ) -> Result<(), TowerActionError> {
        if !self.is_in_bounds(position) {
            return Err(TowerActionError::OutOfBounds);
        }
        if self.is_path_cell(position) {
            return Err(TowerActionError::CellOnPath);
        }
        if self.tower_at(position).is_some() {
            return Err(TowerActionError::CellOccupied);
        }
        let cost = kind.place_cost();
        if self.emas < cost {
            return Err(TowerActionError::NotEnoughEmas);
        }

        self.emas -= cost;
        self.towers.push(PlacedTower {
            position,
            kind,
            tier: 1,
            emas_spent: cost,
        });
        Ok(())
    }

    /// Upgrades the tower on `position` by one tier, charging
    /// [`TowerKind::upgrade_cost`] and adding it to the tower's
    /// `emas_spent`. Returns the tower's new tier.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell holds no tower, the
    /// tower is already at [`MAX_TOWER_TIER`], or the upgrade is
    /// unaffordable.
    pub fn upgrade_tower(&mut self, position: GridPosition) -> Result<u8, TowerActionError> {
        let index = self
            .tower_index_at(position)
            .ok_or(TowerActionError::NoTowerAtCell)?;
        let tower = &self.towers[index];
        let cost = tower
            .kind
            .upgrade_cost(tower.tier)
            .ok_or(TowerActionError::AlreadyMaxTier)?;
        if self.emas < cost {
            return Err(TowerActionError::NotEnoughEmas);
        }

        self.emas -= cost;
        let tower = &mut self.towers[index];
        tower.tier += 1;
        tower.emas_spent += cost;
        Ok(tower.tier)
    }

    /// Sells the tower on `position`, removing it from the grid and
    /// refunding [`SELL_REFUND_PERCENT`] of every Emas spent on it
    /// (placement plus upgrades), floored. Returns the refund.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the cell holds no tower.
    pub fn sell_tower(&mut self, position: GridPosition) -> Result<u32, TowerActionError> {
        let index = self
            .tower_index_at(position)
            .ok_or(TowerActionError::NoTowerAtCell)?;
        let tower = self.towers.remove(index);
        let refund = tower.emas_spent * SELL_REFUND_PERCENT / 100;
        self.emas += refund;
        Ok(refund)
    }
}

/// Babak I level 1's grid and fixed path: a single-bend path entering the
/// left edge, crossing the grid, then bending down to the bottom edge. Level
/// geometry is placeholder data for this scaffolding ticket (#32) — real
/// Babak I level authoring is out of scope here.
pub fn babak_1_level_1() -> GameState {
    let mut path = Vec::new();
    for x in 0..=7 {
        path.push(GridPosition { x, y: 4 });
    }
    for y in 5..=7 {
        path.push(GridPosition { x: 7, y });
    }

    GameState {
        grid_width: 12,
        grid_height: 8,
        path,
        towers: Vec::new(),
        enemies: Vec::new(),
        wira: WiraState {
            position: GridPosition { x: 0, y: 4 },
            skill_cooldown: 0,
        },
        wave_index: 0,
        wave_timer: 0.0,
        emas: 100,
        nyawa_rakyat: 20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal fixture: a 3x3 grid with a straight 3-cell path, mirroring
    /// `crypt-crawler::combat_tests`'s hand-built minimal-state style rather
    /// than exercising `babak_1_level_1`'s full layout.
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
            wira: WiraState {
                position: GridPosition { x: 0, y: 1 },
                skill_cooldown: 0,
            },
            wave_index: 0,
            wave_timer: 0.0,
            emas: 10,
            nyawa_rakyat: 5,
        }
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

        // 1.0x/1.5x/2.0x of 3, floored; a ranged tower stays ranged.
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 1),
            TowerStats {
                damage: 3,
                range: 3
            }
        );
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 2),
            TowerStats {
                damage: 4,
                range: 3
            }
        );
        assert_eq!(
            tower_stats(TowerKind::MenaraPemanah, 3),
            TowerStats {
                damage: 6,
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
    fn babak_1_level_1_path_runs_from_left_edge_to_bottom_edge() {
        let state = babak_1_level_1();
        assert_eq!(state.path.first(), Some(&GridPosition { x: 0, y: 4 }));
        assert_eq!(state.path.last(), Some(&GridPosition { x: 7, y: 7 }));
        assert!(state.towers.is_empty());
        assert!(state.enemies.is_empty());
    }

    #[test]
    fn babak_1_level_1_wira_starts_at_the_path_spawn() {
        let state = babak_1_level_1();
        assert_eq!(state.wira.position, state.path[0]);
        assert_eq!(state.wira.skill_cooldown, 0);
    }
}
