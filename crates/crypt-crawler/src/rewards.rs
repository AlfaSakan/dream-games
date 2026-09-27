use rand::Rng;
use rand::distributions::{Distribution, WeightedIndex};

use crate::game::{GameState, Status, reset_flash_fields};

/// Rarity weights at `STARTING_DEPTH` and at/beyond `REWARD_RARITY_MAX_DEPTH`,
/// indexed by `RarityTier::index` (Common, Rare, Super Rare, Legendary). Each
/// slot's weights linearly interpolate between these across depth — see
/// `rarity_weights_for_depth`.
const REWARD_RARITY_START_WEIGHTS: [f64; 4] = [0.60, 0.30, 0.08, 0.02];

const REWARD_RARITY_END_WEIGHTS: [f64; 4] = [0.20, 0.35, 0.30, 0.15];

/// Depth at which the linear interpolation finishes and weights hold flat.
const REWARD_RARITY_MAX_DEPTH: u32 = 15;

/// Per-rarity effect magnitude tables, indexed by `RarityTier::index`.
const MAX_HP_MAGNITUDE: [i32; 4] = [2, 4, 7, 12];

const DAMAGE_MAGNITUDE: [i32; 4] = [1, 2, 3, 5];

const HIT_CHANCE_MAGNITUDE: [f64; 4] = [0.05, 0.10, 0.15, 0.25];

/// Percentage of damage taken reflected onto the attacking enemy, per rarity
/// — see `SkillCard::Thorns`.
pub(crate) const THORNS_MAGNITUDE: [f64; 4] = [0.15, 0.25, 0.40, 0.60];

/// Percentage of damage dealt returned to the player as healing, per rarity
/// — see `SkillCard::Lifesteal`.
pub(crate) const LIFESTEAL_MAGNITUDE: [f64; 4] = [0.10, 0.20, 0.30, 0.45];

/// Turns before Ranged Attack/Dash can be reused after use, per rarity —
/// decreasing with rarity (higher rarity = shorter cooldown).
pub(crate) const RANGED_ATTACK_COOLDOWN: [u32; 4] = [5, 4, 3, 2];

pub(crate) const DASH_COOLDOWN: [u32; 4] = [5, 4, 3, 2];

/// Tiles scanned in the chosen direction for the first living enemy, per
/// rarity — see `SkillCard::RangedAttack`.
pub(crate) const RANGED_ATTACK_RANGE: [i32; 4] = [3, 4, 5, 6];

/// Tiles moved in the chosen direction, stopping at the first wall, per
/// rarity — see `SkillCard::Dash`.
pub(crate) const DASH_DISTANCE: [i32; 4] = [2, 2, 3, 3];

/// One of four rarities a `RewardCardOffer` slot independently rolls at offer
/// time — see `rarity_weights_for_depth`. Scales that slot's effect
/// magnitude; never a fixed property of a card template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RarityTier {
    Common,
    Rare,
    SuperRare,
    Legendary,
}

impl RarityTier {
    pub(crate) const ALL: [RarityTier; 4] = [
        RarityTier::Common,
        RarityTier::Rare,
        RarityTier::SuperRare,
        RarityTier::Legendary,
    ];

    pub(crate) fn index(self) -> usize {
        match self {
            RarityTier::Common => 0,
            RarityTier::Rare => 1,
            RarityTier::SuperRare => 2,
            RarityTier::Legendary => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RarityTier::Common => "Common",
            RarityTier::Rare => "Rare",
            RarityTier::SuperRare => "Super Rare",
            RarityTier::Legendary => "Legendary",
        }
    }
}

/// The 3 Stat-Modifier Card templates offered on reaching the staircase.
/// Always eligible and stack additively across repeated picks — unlike
/// `SkillCard`, which is a one-time, non-stacking pick per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatModifierCard {
    MaxHp,
    Damage,
    HitChance,
}

impl StatModifierCard {
    const ALL: [StatModifierCard; 3] = [
        StatModifierCard::MaxHp,
        StatModifierCard::Damage,
        StatModifierCard::HitChance,
    ];
}

/// The passive Skill Card templates. Unlike Stat-Modifier cards, each is a
/// one-time, non-stacking pick — once owned (see `GameState::owned_skills`)
/// it's excluded from all future offers for the rest of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillCard {
    /// Reflects a rarity-scaled percentage of damage the player takes back
    /// onto the attacking enemy — see `THORNS_MAGNITUDE`.
    Thorns,
    /// Heals the player a rarity-scaled percentage of damage they deal,
    /// capped at max HP — see `LIFESTEAL_MAGNITUDE`.
    Lifesteal,
    /// Active. Scans the chosen direction up to a rarity-scaled range for
    /// the first living enemy and resolves an attack against it using the
    /// player's own damage/hit-chance stats — see `RANGED_ATTACK_RANGE`.
    /// No effect if no enemy is found in range.
    RangedAttack,
    /// Active. Moves the player up to a rarity-scaled distance in the
    /// chosen direction, stopping at the first wall; passes through the
    /// first living enemy on the path without dealing or taking damage —
    /// see `DASH_DISTANCE`.
    Dash,
}

impl SkillCard {
    pub(crate) const ALL: [SkillCard; 4] = [
        SkillCard::Thorns,
        SkillCard::Lifesteal,
        SkillCard::RangedAttack,
        SkillCard::Dash,
    ];

    /// Whether this is an active (player-triggered, keyed, cooldown-gated)
    /// skill rather than a passive (always-on) one. Active skills get a
    /// `GameState::active_skill_cooldowns` entry once owned.
    pub(crate) fn is_active(self) -> bool {
        matches!(self, SkillCard::RangedAttack | SkillCard::Dash)
    }
}

/// A reward-offer template: either a stacking Stat-Modifier card or a
/// one-time, non-stacking Skill Card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardCardTemplate {
    StatModifier(StatModifierCard),
    Skill(SkillCard),
}

/// A Skill Card the player owns this run, with the magnitude it rolled when
/// picked (its rarity at pick time — magnitude tables are re-read from this
/// rather than storing the resolved percentage directly).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedSkill {
    pub skill: SkillCard,
    pub rarity: RarityTier,
}

/// A single offered reward-card slot: a template paired with its
/// independently-rolled rarity for this offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardCardOffer {
    pub card: RewardCardTemplate,
    pub rarity: RarityTier,
}

impl RewardCardOffer {
    /// Human-readable magnitude this offer would apply if picked, e.g.
    /// `"+12 Max HP"`, `"+25% Hit Chance"`, or `"Thorns (25%)"`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // percentage values are small, exact multiples of 5
    pub fn magnitude_label(self) -> String {
        let idx = self.rarity.index();
        match self.card {
            RewardCardTemplate::StatModifier(StatModifierCard::MaxHp) => {
                format!("+{} Max HP", MAX_HP_MAGNITUDE[idx])
            }
            RewardCardTemplate::StatModifier(StatModifierCard::Damage) => {
                format!("+{} Damage", DAMAGE_MAGNITUDE[idx])
            }
            RewardCardTemplate::StatModifier(StatModifierCard::HitChance) => {
                format!(
                    "+{}% Hit Chance",
                    (HIT_CHANCE_MAGNITUDE[idx] * 100.0).round() as i32
                )
            }
            RewardCardTemplate::Skill(SkillCard::Thorns) => {
                format!(
                    "Thorns ({}%)",
                    (THORNS_MAGNITUDE[idx] * 100.0).round() as i32
                )
            }
            RewardCardTemplate::Skill(SkillCard::Lifesteal) => {
                format!(
                    "Lifesteal ({}%)",
                    (LIFESTEAL_MAGNITUDE[idx] * 100.0).round() as i32
                )
            }
            RewardCardTemplate::Skill(SkillCard::RangedAttack) => {
                format!(
                    "Ranged Attack (range {}, cd {})",
                    RANGED_ATTACK_RANGE[idx], RANGED_ATTACK_COOLDOWN[idx]
                )
            }
            RewardCardTemplate::Skill(SkillCard::Dash) => {
                format!(
                    "Dash (dist {}, cd {})",
                    DASH_DISTANCE[idx], DASH_COOLDOWN[idx]
                )
            }
        }
    }
}

/// Rarity weights (Common/Rare/Super Rare/Legendary, summing to 1.0) for
/// offers generated at `depth`. Linearly interpolates from
/// `REWARD_RARITY_START_WEIGHTS` at depth 1 to `REWARD_RARITY_END_WEIGHTS` at
/// `REWARD_RARITY_MAX_DEPTH`, then holds flat beyond it.
#[allow(clippy::cast_precision_loss)] // depth is a small counter, far below f64's mantissa
fn rarity_weights_for_depth(depth: u32) -> [f64; 4] {
    let steps = f64::from(REWARD_RARITY_MAX_DEPTH - 1);
    let progress = f64::from(depth.saturating_sub(1).min(REWARD_RARITY_MAX_DEPTH - 1)) / steps;
    let mut weights = [0.0; 4];
    for i in 0..4 {
        weights[i] = REWARD_RARITY_START_WEIGHTS[i]
            + (REWARD_RARITY_END_WEIGHTS[i] - REWARD_RARITY_START_WEIGHTS[i]) * progress;
    }
    weights
}

/// Rolls one `RarityTier` from `weights` (all non-negative, summing to a
/// positive total).
fn roll_rarity(weights: [f64; 4], rng: &mut impl Rng) -> RarityTier {
    let distribution = WeightedIndex::new(weights)
        .expect("rarity weights must be non-negative and sum to a positive total");
    RarityTier::ALL[distribution.sample(rng)]
}

/// Draws a fresh 3-card reward offer for reaching the staircase at `depth`:
/// 3 distinct templates drawn from the 3 (always-eligible) Stat-Modifier
/// templates plus any Skill Card not already in `owned_skills`, each
/// independently rolling a `RarityTier` from `depth`-scaled weights.
pub fn generate_reward_offer(
    depth: u32,
    owned_skills: &[OwnedSkill],
    rng: &mut impl Rng,
) -> [RewardCardOffer; 3] {
    let weights = rarity_weights_for_depth(depth);
    let mut pool: Vec<RewardCardTemplate> = StatModifierCard::ALL
        .into_iter()
        .map(RewardCardTemplate::StatModifier)
        .chain(
            SkillCard::ALL
                .into_iter()
                .filter(|skill| !owned_skills.iter().any(|owned| owned.skill == *skill))
                .map(RewardCardTemplate::Skill),
        )
        .collect();
    for i in (1..pool.len()).rev() {
        let j = rng.gen_range(0..=i);
        pool.swap(i, j);
    }
    [
        RewardCardOffer {
            card: pool[0],
            rarity: roll_rarity(weights, rng),
        },
        RewardCardOffer {
            card: pool[1],
            rarity: roll_rarity(weights, rng),
        },
        RewardCardOffer {
            card: pool[2],
            rarity: roll_rarity(weights, rng),
        },
    ]
}

/// Applies the effect of picking reward slot `slot` (0/1/2) and resolves the
/// offer: clears `reward_offer` and transitions to `Status::Descended`. A
/// no-op (state returned unchanged aside from per-turn flash-field resets)
/// if there is no offer to pick from or `slot` is out of range.
pub(crate) fn apply_reward_pick(state: &GameState, slot: usize) -> GameState {
    let mut next = state.clone();
    reset_flash_fields(&mut next);

    let Some(offer) = next.reward_offer else {
        return next;
    };
    let Some(picked) = offer.get(slot).copied() else {
        return next;
    };

    let idx = picked.rarity.index();
    match picked.card {
        RewardCardTemplate::StatModifier(StatModifierCard::MaxHp) => {
            let amount = MAX_HP_MAGNITUDE[idx];
            next.player_max_hp += amount;
            next.player_hp += amount;
        }
        RewardCardTemplate::StatModifier(StatModifierCard::Damage) => {
            let amount = DAMAGE_MAGNITUDE[idx];
            next.player_min_damage += amount;
            next.player_max_damage += amount;
        }
        RewardCardTemplate::StatModifier(StatModifierCard::HitChance) => {
            // Clamped to 1.0 — `resolve_attack` feeds this straight into
            // `Rng::gen_bool`, which panics for any probability above 1.0,
            // and stacking picks would otherwise exceed it past a few picks.
            next.player_hit_chance = (next.player_hit_chance + HIT_CHANCE_MAGNITUDE[idx]).min(1.0);
        }
        RewardCardTemplate::Skill(skill) => {
            next.owned_skills.push(OwnedSkill {
                skill,
                rarity: picked.rarity,
            });
            if skill.is_active() {
                next.active_skill_cooldowns.push((skill, 0));
            }
        }
    }

    next.reward_offer = None;
    next.status = Status::Descended;
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{Direction, PlayerAction, step};
    use crate::game::{
        ENEMY_STARTING_HP, Enemy, EnemyArchetype, PLAYER_STARTING_HIT_CHANCE, PLAYER_STARTING_HP,
        PLAYER_STARTING_MAX_DAMAGE, PLAYER_STARTING_MIN_DAMAGE, Position, Tile,
    };
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    /// A tiny hand-built 3x1 corridor with the player one tile from the
    /// staircase and its only enemy already defeated, so combat is fully
    /// bypassed — isolates the staircase transition from any rng-dependent
    /// combat outcome. Duplicated from `combat`'s test module (rather than
    /// shared across module boundaries) since it's pure fixture data.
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
    fn reward_offer_always_has_three_distinct_templates() {
        for depth in [1u32, 8, 15, 30] {
            for seed in 0..500u64 {
                let mut rng = StdRng::seed_from_u64(seed);
                let offer = generate_reward_offer(depth, &[], &mut rng);
                let cards = offer.map(|slot| slot.card);
                assert_ne!(
                    cards[0], cards[1],
                    "depth {depth} seed {seed} duplicated a template"
                );
                assert_ne!(
                    cards[0], cards[2],
                    "depth {depth} seed {seed} duplicated a template"
                );
                assert_ne!(
                    cards[1], cards[2],
                    "depth {depth} seed {seed} duplicated a template"
                );
            }
        }
    }

    #[test]
    fn reward_offer_never_includes_an_already_owned_skill() {
        let owned = [OwnedSkill {
            skill: SkillCard::Thorns,
            rarity: RarityTier::Common,
        }];
        for seed in 0..500u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let offer = generate_reward_offer(1, &owned, &mut rng);
            for slot in offer {
                assert_ne!(
                    slot.card,
                    RewardCardTemplate::Skill(SkillCard::Thorns),
                    "seed {seed} re-offered an already-owned skill"
                );
            }
        }
    }

    #[test]
    fn picking_a_skill_card_records_it_as_owned_and_excludes_it_from_later_offers() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::Skill(SkillCard::Thorns),
                rarity: RarityTier::Rare,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            next.owned_skills,
            vec![OwnedSkill {
                skill: SkillCard::Thorns,
                rarity: RarityTier::Rare
            }]
        );

        for seed in 0..500u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let offer = generate_reward_offer(next.depth, &next.owned_skills, &mut rng);
            for slot in offer {
                assert_ne!(slot.card, RewardCardTemplate::Skill(SkillCard::Thorns));
            }
        }
    }

    #[test]
    fn ranged_attack_and_dash_are_excluded_from_offers_once_owned() {
        for skill in [SkillCard::RangedAttack, SkillCard::Dash] {
            let owned = [OwnedSkill {
                skill,
                rarity: RarityTier::Common,
            }];
            for seed in 0..500u64 {
                let mut rng = StdRng::seed_from_u64(seed);
                let offer = generate_reward_offer(1, &owned, &mut rng);
                for slot in offer {
                    assert_ne!(
                        slot.card,
                        RewardCardTemplate::Skill(skill),
                        "seed {seed} re-offered an already-owned {skill:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn picking_an_active_skill_card_adds_a_ready_cooldown_entry() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::Skill(SkillCard::RangedAttack),
                rarity: RarityTier::Rare,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            next.owned_skills,
            vec![OwnedSkill {
                skill: SkillCard::RangedAttack,
                rarity: RarityTier::Rare
            }]
        );
        assert_eq!(
            next.active_skill_cooldowns,
            vec![(SkillCard::RangedAttack, 0)]
        );
    }

    /// Counts how many of `N` seeded rolls at `depth` land each rarity tier,
    /// indexed like `RarityTier::index` (Common, Rare, Super Rare,
    /// Legendary).
    fn rarity_roll_counts(depth: u32, samples: u64) -> [u64; 4] {
        let weights = rarity_weights_for_depth(depth);
        let mut counts = [0u64; 4];
        for seed in 0..samples {
            let mut rng = StdRng::seed_from_u64(seed);
            let rarity = roll_rarity(weights, &mut rng);
            counts[rarity.index()] += 1;
        }
        counts
    }

    #[test]
    fn rarity_weights_match_the_documented_endpoints_at_depth_one_and_fifteen() {
        const SAMPLES: u64 = 20_000;
        const TOLERANCE: f64 = 0.02; // 2 percentage points

        let assert_matches = |depth: u32, expected: [f64; 4]| {
            let counts = rarity_roll_counts(depth, SAMPLES);
            #[allow(clippy::cast_precision_loss)] // SAMPLES is a small constant
            for (i, &expected_weight) in expected.iter().enumerate() {
                let observed = counts[i] as f64 / SAMPLES as f64;
                assert!(
                    (observed - expected_weight).abs() < TOLERANCE,
                    "depth {depth} tier {i}: expected ~{expected_weight}, observed {observed}"
                );
            }
        };

        assert_matches(1, REWARD_RARITY_START_WEIGHTS);
        assert_matches(15, REWARD_RARITY_END_WEIGHTS);
        // Holds flat beyond depth 15.
        assert_matches(30, REWARD_RARITY_END_WEIGHTS);
    }

    #[test]
    fn rarity_weights_at_an_intermediate_depth_fall_strictly_between_the_endpoints() {
        const SAMPLES: u64 = 20_000;
        let depth_1 = rarity_roll_counts(1, SAMPLES);
        let depth_8 = rarity_roll_counts(8, SAMPLES);
        let depth_15 = rarity_roll_counts(15, SAMPLES);

        for i in 0..4 {
            let (lo, hi) = if depth_1[i] < depth_15[i] {
                (depth_1[i], depth_15[i])
            } else {
                (depth_15[i], depth_1[i])
            };
            assert!(
                depth_8[i] > lo && depth_8[i] < hi,
                "tier {i}: depth 8 count {} expected strictly between depth 1 ({lo}) and depth 15 ({hi})",
                depth_8[i]
            );
        }
    }

    #[test]
    fn hit_chance_picks_are_clamped_to_one_hundred_percent() {
        // Stacking Legendary +Hit Chance picks (0.25 each) past 4 picks would
        // otherwise push player_hit_chance above 1.0, which `resolve_attack`
        // feeds straight into `Rng::gen_bool` — panicking for any value
        // outside 0.0..=1.0.
        let mut state = staircase_adjacent_state();
        state.player_hit_chance = 0.9;
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Legendary,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
        ]);

        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        #[allow(clippy::float_cmp)] // exact clamp target, not an accumulated computation
        {
            assert_eq!(next.player_hit_chance, 1.0);
        }

        // Must not panic: a hit chance of exactly 1.0 is a valid `gen_bool`
        // probability.
        let mut next_turn_state = staircase_adjacent_state();
        next_turn_state.player_hit_chance = next.player_hit_chance;
        next_turn_state.enemies[0].hp = ENEMY_STARTING_HP;
        let _ = step(
            &next_turn_state,
            PlayerAction::Move(Direction::Left),
            &mut rng,
        );
    }

    #[test]
    fn reward_pick_magnitude_matches_the_documented_table_per_rarity() {
        let cases = [
            (RarityTier::Common, 2, 1, 0.05),
            (RarityTier::Rare, 4, 2, 0.10),
            (RarityTier::SuperRare, 7, 3, 0.15),
            (RarityTier::Legendary, 12, 5, 0.25),
        ];

        for (rarity, expected_hp, expected_damage, expected_hit_chance) in cases {
            let mut state = staircase_adjacent_state();
            state.status = Status::ChoosingReward;
            state.reward_offer = Some([
                RewardCardOffer {
                    card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                    rarity,
                },
                RewardCardOffer {
                    card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                    rarity,
                },
                RewardCardOffer {
                    card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                    rarity,
                },
            ]);

            let mut rng = StdRng::seed_from_u64(0);
            let after_hp = step(&state, PlayerAction::PickReward(0), &mut rng);
            assert_eq!(after_hp.player_max_hp, state.player_max_hp + expected_hp);
            assert_eq!(after_hp.player_hp, state.player_hp + expected_hp);

            let after_damage = step(&state, PlayerAction::PickReward(1), &mut rng);
            assert_eq!(
                after_damage.player_min_damage,
                state.player_min_damage + expected_damage
            );
            assert_eq!(
                after_damage.player_max_damage,
                state.player_max_damage + expected_damage
            );

            let after_hit_chance = step(&state, PlayerAction::PickReward(2), &mut rng);
            #[allow(clippy::float_cmp)] // both sides are sums of exact table constants
            {
                assert_eq!(
                    after_hit_chance.player_hit_chance,
                    state.player_hit_chance + expected_hit_chance
                );
            }
        }
    }

    #[test]
    fn picking_a_reward_clears_the_offer_and_transitions_to_descended() {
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
        let next = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(next.status, Status::Descended);
        assert!(next.reward_offer.is_none());
    }

    #[test]
    fn stat_modifier_picks_stack_additively_across_multiple_picks() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let mut rng = StdRng::seed_from_u64(0);

        let after_first_pick = step(&state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            after_first_pick.player_min_damage,
            state.player_min_damage + 1
        );

        // Simulate reaching a second staircase with the same offer.
        let mut second_offer_state = after_first_pick;
        second_offer_state.status = Status::ChoosingReward;
        second_offer_state.reward_offer = Some([
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::Damage),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::MaxHp),
                rarity: RarityTier::Common,
            },
            RewardCardOffer {
                card: RewardCardTemplate::StatModifier(StatModifierCard::HitChance),
                rarity: RarityTier::Common,
            },
        ]);
        let after_second_pick = step(&second_offer_state, PlayerAction::PickReward(0), &mut rng);
        assert_eq!(
            after_second_pick.player_min_damage,
            state.player_min_damage + 2,
            "picking the same Stat-Modifier card twice must stack additively"
        );
    }

    #[test]
    fn picking_an_out_of_range_reward_slot_is_a_no_op() {
        let mut state = staircase_adjacent_state();
        state.status = Status::ChoosingReward;
        let offer = [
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
        ];
        state.reward_offer = Some(offer);
        let mut rng = StdRng::seed_from_u64(0);
        let next = step(&state, PlayerAction::PickReward(3), &mut rng);
        assert_eq!(next.status, Status::ChoosingReward);
        assert_eq!(next.reward_offer, Some(offer));
        assert_eq!(next.player_hp, state.player_hp);
    }
}
