use super::{
    EnemyUnit, GameState, POISON_DURATION_TICKS, PoisonStatus, TICK_DURATION_SECS,
    TowerAttackTarget, TowerKind, WIRA_ATTACK_COOLDOWN_TICKS, WIRA_ATTACK_DAMAGE,
    WIRA_ATTACK_RANGE, WavePhase, chebyshev_distance, tower_stats,
};

impl GameState {
    /// Advances the simulation by `dt` seconds: spawns any enemies now due
    /// from the active wave (and advances the wave countdown/auto-starts
    /// the next wave when it elapses), moves enemies along the fixed path,
    /// resolves tower damage and Wira's automatic attack against enemies in
    /// range, ticks down active poison statuses (see
    /// [`GameState::resolve_poison_damage`]), removes dead enemies
    /// (awarding Emas), and removes gate-reaching enemies (reducing Nyawa
    /// Rakyat).
    pub fn advance_tick(&mut self, dt: f32) {
        self.advance_wave_timer(dt);
        self.move_enemies(dt);
        self.resolve_tower_damage();
        self.resolve_wira_attack();
        self.resolve_poison_damage();
        self.resolve_deaths();
    }

    /// Resolves Wira's automatic attack for one tick. While
    /// `wira.skill_cooldown` is above zero, only decrements it (cooldown is
    /// tick-counted, not seconds, matching how tower damage is calibrated as
    /// "per tick" at [`TICK_DURATION_SECS`] rather than per `dt`-second
    /// call). Once it's zero, Wira attacks the instant an enemy is within
    /// [`WIRA_ATTACK_RANGE`], dealing [`WIRA_ATTACK_DAMAGE`] to every enemy
    /// in range and restarting the cooldown — staying ready (cooldown 0)
    /// rather than firing at nothing when no enemy is near, unlike a
    /// player-triggered skill that always consumes its use.
    /// [`GameState::wira_attack_targets`] records who was just hit, purely
    /// for `sync::spawn_attack_projectiles`'s visual feedback — which draws
    /// a non-moving impact burst (shockwave) at each victim rather than a
    /// flying projectile, since Wira strikes at melee range and his damage
    /// is instant (unlike a ranged tower's shot; see
    /// [`GameState::apply_ranged_hit`]).
    fn resolve_wira_attack(&mut self) {
        self.wira_attack_targets.clear();
        if self.wira.skill_cooldown > 0 {
            self.wira.skill_cooldown -= 1;
            return;
        }

        let range = i32::try_from(WIRA_ATTACK_RANGE).unwrap_or(i32::MAX);
        let damage = i32::try_from(WIRA_ATTACK_DAMAGE).unwrap_or(i32::MAX);
        for enemy in &mut self.enemies {
            if chebyshev_distance(self.wira.position, enemy.position) <= range {
                enemy.hp -= damage;
                self.wira_attack_targets.push(enemy.id);
            }
        }
        if !self.wira_attack_targets.is_empty() {
            self.wira.skill_cooldown = WIRA_ATTACK_COOLDOWN_TICKS;
        }
    }

    /// Ticks the countdown/spawn timer down by `dt` and, each time it
    /// crosses zero, drives the wave state machine forward: starts the next
    /// wave once its countdown elapses, and spawns enemies (via
    /// [`GameState::try_spawn_due_enemy`]) once it's `Spawning` — so this
    /// mutates `enemies`, not just the timer fields.
    fn advance_wave_timer(&mut self, dt: f32) {
        if self.waves.is_empty() {
            self.wave_phase = WavePhase::Finished;
            return;
        }
        if matches!(self.wave_phase, WavePhase::Finished) {
            return;
        }

        self.wave_timer -= dt;
        while self.wave_timer <= 0.0 {
            if matches!(self.wave_phase, WavePhase::Finished) {
                self.wave_timer = 0.0;
                break;
            }
            if matches!(self.wave_phase, WavePhase::Countdown) {
                self.wave_phase = WavePhase::Spawning {
                    entry: 0,
                    spawned: 0,
                };
            }
            self.try_spawn_due_enemy();
        }
    }

    /// Spawns one enemy for the current wave's active `WaveEntry`, then
    /// advances `spawned`/`entry`/`wave_index`, transitioning to the next
    /// entry, the next wave's `Countdown`, or `Finished` as each is
    /// exhausted, resetting `wave_timer` to the relevant next-phase
    /// duration.
    fn try_spawn_due_enemy(&mut self) {
        let wave_index = self.wave_index as usize;
        let Some(wave) = self.waves.get(wave_index) else {
            self.wave_phase = WavePhase::Finished;
            self.wave_timer = 0.0;
            return;
        };
        let WavePhase::Spawning { entry, spawned } = self.wave_phase else {
            return;
        };
        let Some(wave_entry) = wave.entries.get(entry) else {
            self.advance_to_next_wave();
            return;
        };

        let id = self.next_enemy_id;
        self.next_enemy_id += 1;
        self.enemies
            .push(EnemyUnit::spawn(id, wave_entry.kind, &self.path));
        let spawned = spawned + 1;
        if spawned >= wave_entry.count {
            let next_entry = entry + 1;
            if next_entry >= wave.entries.len() {
                self.advance_to_next_wave();
            } else {
                self.wave_phase = WavePhase::Spawning {
                    entry: next_entry,
                    spawned: 0,
                };
                self.wave_timer = wave.entries[next_entry].spawn_interval;
            }
        } else {
            self.wave_phase = WavePhase::Spawning { entry, spawned };
            self.wave_timer = wave_entry.spawn_interval;
        }
    }

    /// Moves `wave_index` past the just-completed wave, entering the next
    /// wave's `Countdown` or `Finished` if there isn't one.
    fn advance_to_next_wave(&mut self) {
        self.wave_index += 1;
        if let Some(next_wave) = self.waves.get(self.wave_index as usize) {
            self.wave_phase = WavePhase::Countdown;
            self.wave_timer = next_wave.countdown;
        } else {
            self.wave_phase = WavePhase::Finished;
            self.wave_timer = 0.0;
        }
    }

    /// Advances every enemy's path position by `dt`, removing (and
    /// deducting [`EnemyKind::gate_damage`] from `nyawa_rakyat` for) any
    /// that walk past the last path cell this call.
    fn move_enemies(&mut self, dt: f32) {
        let path = &self.path;
        let mut nyawa_lost = 0u32;
        self.enemies.retain_mut(|enemy| {
            enemy.progress += enemy.kind.speed() * dt;
            while enemy.progress >= 1.0 {
                if enemy.path_index + 1 < path.len() {
                    enemy.path_index += 1;
                    enemy.position = path[enemy.path_index];
                    enemy.progress -= 1.0;
                } else {
                    nyawa_lost += enemy.kind.gate_damage();
                    return false;
                }
            }
            true
        });
        self.nyawa_rakyat = self.nyawa_rakyat.saturating_sub(nyawa_lost);
    }

    /// Resolves each tower's one attack per tick against the single nearest
    /// enemy within its [`tower_stats`] range (Chebyshev distance). Ties
    /// (equal distance) resolve to whichever enemy comes first in
    /// `self.enemies`.
    ///
    /// Melee ([`TowerKind::MenaraTombak`]) hits land instantly: the target
    /// is adjacent, so there's nothing to travel. Its victims go into
    /// [`GameState::melee_attack_targets`], which the Bevy layer draws as a
    /// non-moving impact burst.
    ///
    /// Ranged towers instead *queue* a [`TowerAttackTarget`] carrying the
    /// damage (and any [`TowerKind::poison_magnitude`] payload, which
    /// **refreshes** the target's [`PoisonStatus`] outright rather than
    /// stacking) — [`GameState::apply_ranged_hit`] applies it once the
    /// Bevy layer's cosmetic projectile actually reaches the enemy, so the
    /// hit lands exactly when the shot visually does rather than on a
    /// tick-count guess. [`GameState`] itself never decides *when* that is;
    /// it only ever records that a shot was fired.
    ///
    /// For a splash archetype (e.g. [`TowerKind::MenaraLantaka`], see
    /// [`TowerKind::splash_radius`]), the primary target's queued
    /// `TowerAttackTarget` is followed by one *extra* entry — same
    /// `damage`, no poison, no falloff — for every other enemy within that
    /// radius of the primary target's cell (measured from the target, not
    /// the tower, and evaluated once at fire time). Each extra entry is a
    /// full ranged shot in its own right: it gets its own cosmetic
    /// projectile and lands via [`GameState::apply_ranged_hit`] exactly
    /// like the primary one. No archetype has both poison and splash, so
    /// the two never interact.
    ///
    /// A ranged tower also takes a cooldown ([`PlacedTower::cooldown_secs`])
    /// fixed per [`TowerKind`] ([`TowerKind::attack_cooldown_secs`]) and
    /// stays silent until it expires — independent of the target's distance.
    /// Melee has no travel time and so no cooldown: it still fires every
    /// tick its target is in range.
    fn resolve_tower_damage(&mut self) {
        self.tower_attack_targets.clear();
        self.melee_attack_targets.clear();
        // Disjoint-field destructuring: the loop needs `&mut` towers (for
        // `cooldown_secs`) at the same time as `&mut` enemies and the
        // hand-off vectors, which the borrow checker can't see as disjoint
        // through `&mut self`.
        let Self {
            towers,
            enemies,
            tower_attack_targets,
            melee_attack_targets,
            ..
        } = self;
        for tower in towers.iter_mut() {
            if tower.cooldown_secs > 0.0 {
                tower.cooldown_secs = (tower.cooldown_secs - TICK_DURATION_SECS).max(0.0);
                continue;
            }
            let stats = tower_stats(tower.kind, tower.tier);
            let damage = i32::try_from(stats.damage).unwrap_or(i32::MAX);
            let range = i32::try_from(stats.range).unwrap_or(i32::MAX);
            let nearest = enemies
                .iter_mut()
                .filter(|enemy| chebyshev_distance(tower.position, enemy.position) <= range)
                .min_by_key(|enemy| chebyshev_distance(tower.position, enemy.position));
            let Some(enemy) = nearest else {
                continue;
            };
            let poison = tower
                .kind
                .poison_magnitude(tower.tier)
                .map(|magnitude| PoisonStatus {
                    magnitude: i32::try_from(magnitude).unwrap_or(i32::MAX),
                    remaining_ticks: POISON_DURATION_TICKS,
                });
            if matches!(tower.kind, TowerKind::MenaraTombak) {
                enemy.hp -= damage;
                if let Some(poison) = poison {
                    enemy.poison = Some(poison);
                }
                melee_attack_targets.push(enemy.id);
                continue;
            }
            let primary_id = enemy.id;
            let primary_position = enemy.position;
            tower_attack_targets.push(TowerAttackTarget {
                origin: tower.position,
                target_id: primary_id,
                damage,
                poison,
            });
            if let Some(radius) = tower.kind.splash_radius(tower.tier) {
                let radius = i32::try_from(radius).unwrap_or(i32::MAX);
                for other in enemies.iter() {
                    if other.id == primary_id
                        || chebyshev_distance(primary_position, other.position) > radius
                    {
                        continue;
                    }
                    tower_attack_targets.push(TowerAttackTarget {
                        origin: tower.position,
                        target_id: other.id,
                        damage,
                        poison: None,
                    });
                }
            }
            tower.cooldown_secs = tower.kind.attack_cooldown_secs();
        }
    }

    /// Applies a ranged shot's damage (and poison refresh, if it carried
    /// one) to the enemy `target_id` — called by the Bevy layer's
    /// `sync::update_projectiles` the moment its cosmetic projectile
    /// actually reaches the target, so a ranged hit lands in step with what
    /// the player sees rather than on a tick-count estimate. A no-op if
    /// `target_id` no longer resolves in `self.enemies` (killed by
    /// something else, or through the gate, before the shot arrived): the
    /// hit simply evaporates, same as before.
    pub fn apply_ranged_hit(&mut self, target_id: u32, damage: i32, poison: Option<PoisonStatus>) {
        let Some(enemy) = self.enemies.iter_mut().find(|enemy| enemy.id == target_id) else {
            return;
        };
        enemy.hp -= damage;
        if let Some(poison) = poison {
            enemy.poison = Some(poison);
        }
    }

    /// Applies each poisoned enemy's [`PoisonStatus::magnitude`] as damage,
    /// decrements `remaining_ticks`, and clears the status once it reaches
    /// zero. Runs once per [`GameState::advance_tick`], independent of
    /// `dt`, matching how [`resolve_tower_damage`] applies damage "per
    /// tick" rather than per second.
    fn resolve_poison_damage(&mut self) {
        for enemy in &mut self.enemies {
            let Some(status) = enemy.poison.as_mut() else {
                continue;
            };
            enemy.hp -= status.magnitude;
            status.remaining_ticks = status.remaining_ticks.saturating_sub(1);
            if status.remaining_ticks == 0 {
                enemy.poison = None;
            }
        }
    }

    /// Removes every enemy with `hp <= 0`, awarding
    /// [`EnemyKind::emas_reward`] for each.
    fn resolve_deaths(&mut self) {
        let mut emas_gained = 0u32;
        self.enemies.retain(|enemy| {
            if enemy.hp <= 0 {
                emas_gained += enemy.kind.emas_reward();
                false
            } else {
                true
            }
        });
        self.emas += emas_gained;
    }
}
