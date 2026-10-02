use super::{
    EARLY_WAVE_BONUS_EMAS, GameState, GridPosition, LevelOutcome, PlacedTower, SELL_REFUND_PERCENT,
    TowerActionError, TowerKind, WaveActionError, WavePhase, WiraMoveError,
};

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
    /// enemy path, already occupied (by another tower or by Wira — see
    /// [`GameState::move_wira`], which rejects the mirror image: moving
    /// Wira onto a tower-occupied cell), or unaffordable.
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
        if self.tower_at(position).is_some() || position == self.wira.position {
            return Err(TowerActionError::CellOccupied);
        }
        if kind.unlock_rank() > self.rank {
            return Err(TowerActionError::RankTooLow);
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
            cooldown_secs: 0.0,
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

    /// Moves Wira to `position`, the player-directed repositioning distinct
    /// from a fixed tower placement (ADR-0004: Wira is not confined once
    /// placed). Teleports instantly — no movement cooldown or pathing.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when the target cell is
    /// off-grid, on the enemy path, or occupied by a tower. Enemies
    /// standing on the target cell do **not** block the move — enemies
    /// aren't grid-blocking obstacles anywhere else in this file (see
    /// [`GameState::place_tower`], which likewise only checks path/tower
    /// occupancy).
    pub fn move_wira(&mut self, position: GridPosition) -> Result<(), WiraMoveError> {
        if !self.is_in_bounds(position) {
            return Err(WiraMoveError::OutOfBounds);
        }
        if self.is_path_cell(position) {
            return Err(WiraMoveError::CellOnPath);
        }
        if self.tower_index_at(position).is_some() {
            return Err(WiraMoveError::CellOccupied);
        }

        self.wira.position = position;
        Ok(())
    }

    /// Ends the current countdown early and starts `waves[wave_index]`
    /// immediately, awarding [`EARLY_WAVE_BONUS_EMAS`] for skipping the
    /// wait. Returns the bonus awarded.
    ///
    /// # Errors
    ///
    /// Rejects (leaving `self` untouched) when no wave is currently
    /// counting down: a wave is already `Spawning`, or all waves are
    /// `Finished`.
    pub fn start_next_wave(&mut self) -> Result<u32, WaveActionError> {
        match self.wave_phase {
            WavePhase::Countdown => {
                self.wave_phase = WavePhase::Spawning {
                    entry: 0,
                    spawned: 0,
                };
                // The first enemy spawns on the very next tick.
                self.wave_timer = 0.0;
                self.emas += EARLY_WAVE_BONUS_EMAS;
                Ok(EARLY_WAVE_BONUS_EMAS)
            }
            WavePhase::Spawning { .. } => Err(WaveActionError::WaveAlreadyInProgress),
            WavePhase::Finished => Err(WaveActionError::NoMoreWaves),
        }
    }

    /// Whether the level has resolved to victory or defeat, or is still
    /// being played. A pure read: callers (the Bevy layer, or tests) check
    /// this after each [`GameState::advance_tick`] rather than `GameState`
    /// pushing an event when it changes.
    #[must_use]
    pub fn outcome(&self) -> LevelOutcome {
        // Checked first: a Nyawa Rakyat wipe on the very tick the last wave
        // finishes is still a loss, not a last-second win.
        if self.nyawa_rakyat == 0 {
            LevelOutcome::Defeat
        } else if matches!(self.wave_phase, WavePhase::Finished) && self.enemies.is_empty() {
            LevelOutcome::Victory
        } else {
            LevelOutcome::InProgress
        }
    }
}
