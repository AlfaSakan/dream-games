use crate::messages::PuckState;

pub const TABLE_W: f32 = 800.0;
pub const TABLE_H: f32 = 400.0;
pub const PUCK_R: f32 = 20.0;
pub const MALLET_R: f32 = 40.0;
pub const GOAL_Y_MIN: f32 = 133.0;
pub const GOAL_Y_MAX: f32 = 267.0;
const FRICTION: f32 = 0.99;
const RESTITUTION: f32 = 0.75;
const MAX_MALLET_SPEED: f32 = 350.0;
const MAX_PUCK_SPEED: f32 = 550.0;

pub struct PhysicsResult {
    /// Some(scorer) where scorer = 1 means p1 scored (puck went into p2's goal),
    /// scorer = 2 means p2 scored (puck went into p1's goal).
    pub goal_scored: Option<u8>,
}

/// Advance puck by one timestep. Returns whether a goal was scored.
pub fn step_puck(puck: &mut PuckState, dt: f32) -> PhysicsResult {
    puck.x += puck.vx * dt;
    puck.y += puck.vy * dt;

    // Wall bounce top/bottom
    if puck.y - PUCK_R < 0.0 {
        puck.y = PUCK_R;
        puck.vy = puck.vy.abs();
    }
    if puck.y + PUCK_R > TABLE_H {
        puck.y = TABLE_H - PUCK_R;
        puck.vy = -puck.vy.abs();
    }

    // Goal detection — must run BEFORE left/right wall bounce
    if puck.x - PUCK_R < 0.0 && puck.y >= GOAL_Y_MIN && puck.y <= GOAL_Y_MAX {
        // Puck entered left goal → p2 scored (p1's side)
        // Wait — left goal belongs to p1 (p1 defends left side), so p2 scored
        return PhysicsResult { goal_scored: Some(2) };
    }
    if puck.x + PUCK_R > TABLE_W && puck.y >= GOAL_Y_MIN && puck.y <= GOAL_Y_MAX {
        // Puck entered right goal → p1 scored
        return PhysicsResult { goal_scored: Some(1) };
    }

    // Wall bounce left/right (only if NOT a goal)
    if puck.x - PUCK_R < 0.0 {
        puck.x = PUCK_R;
        puck.vx = puck.vx.abs();
    }
    if puck.x + PUCK_R > TABLE_W {
        puck.x = TABLE_W - PUCK_R;
        puck.vx = -puck.vx.abs();
    }

    // Friction
    puck.vx *= FRICTION;
    puck.vy *= FRICTION;

    PhysicsResult { goal_scored: None }
}

/// Apply elastic collision between puck and a mallet.
/// Mallet is treated as having infinite mass.
#[allow(clippy::similar_names)]
pub fn apply_mallet_collision(
    puck: &mut PuckState,
    mallet_x: f32,
    mallet_y: f32,
    mallet_vx: f32,
    mallet_vy: f32,
) {
    let dx = puck.x - mallet_x;
    let dy = puck.y - mallet_y;
    let dist_sq = dx * dx + dy * dy;
    let min_dist = PUCK_R + MALLET_R;

    if dist_sq >= min_dist * min_dist || dist_sq < 0.001 {
        return;
    }

    let dist = dist_sq.sqrt();
    let nx = dx / dist;
    let ny = dy / dist;

    // Separate puck from mallet
    puck.x = mallet_x + nx * min_dist;
    puck.y = mallet_y + ny * min_dist;

    // Clamp mallet velocity so fast mouse flicks don't launch the puck at extreme speed
    let mallet_vx = mallet_vx.clamp(-MAX_MALLET_SPEED, MAX_MALLET_SPEED);
    let mallet_vy = mallet_vy.clamp(-MAX_MALLET_SPEED, MAX_MALLET_SPEED);

    // Relative velocity of puck with respect to mallet
    let rel_vx = puck.vx - mallet_vx;
    let rel_vy = puck.vy - mallet_vy;
    let dot = rel_vx * nx + rel_vy * ny;

    // Only resolve if puck is moving toward mallet
    if dot < 0.0 {
        puck.vx -= (1.0 + RESTITUTION) * dot * nx;
        puck.vy -= (1.0 + RESTITUTION) * dot * ny;
    }

    // Hard cap on puck speed after collision
    let speed = (puck.vx * puck.vx + puck.vy * puck.vy).sqrt();
    if speed > MAX_PUCK_SPEED {
        let scale = MAX_PUCK_SPEED / speed;
        puck.vx *= scale;
        puck.vy *= scale;
    }
}

/// Reset puck to center with a pseudo-random direction.
pub fn reset_puck() -> PuckState {
    use std::time::{SystemTime, UNIX_EPOCH};
    #[allow(clippy::cast_precision_loss)]
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_millis() as f32;
    let angle = (millis / 1000.0) * std::f32::consts::TAU;
    let speed = 220.0;
    PuckState {
        x: TABLE_W / 2.0,
        y: TABLE_H / 2.0,
        vx: angle.cos() * speed,
        vy: angle.sin() * speed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puck_bounces_off_top_wall() {
        let mut puck = PuckState { x: 400.0, y: PUCK_R - 5.0, vx: 0.0, vy: -100.0 };
        let result = step_puck(&mut puck, 0.016);
        assert!(result.goal_scored.is_none());
        assert!(puck.vy > 0.0, "vy should be positive after top wall bounce");
        assert!(puck.y >= PUCK_R, "puck should not be inside top wall");
    }

    #[test]
    fn puck_bounces_off_bottom_wall() {
        let mut puck = PuckState { x: 400.0, y: TABLE_H - PUCK_R + 5.0, vx: 0.0, vy: 100.0 };
        let result = step_puck(&mut puck, 0.016);
        assert!(result.goal_scored.is_none());
        assert!(puck.vy < 0.0, "vy should be negative after bottom wall bounce");
    }

    #[test]
    fn puck_scores_through_left_goal() {
        let mut puck = PuckState {
            x: PUCK_R + 1.0,
            y: (GOAL_Y_MIN + GOAL_Y_MAX) / 2.0,
            vx: -500.0,
            vy: 0.0,
        };
        let result = step_puck(&mut puck, 0.016);
        assert_eq!(result.goal_scored, Some(2), "p2 should score on left goal");
    }

    #[test]
    fn puck_scores_through_right_goal() {
        let mut puck = PuckState {
            x: TABLE_W - PUCK_R - 1.0,
            y: (GOAL_Y_MIN + GOAL_Y_MAX) / 2.0,
            vx: 500.0,
            vy: 0.0,
        };
        let result = step_puck(&mut puck, 0.016);
        assert_eq!(result.goal_scored, Some(1), "p1 should score on right goal");
    }

    #[test]
    fn puck_bounces_off_left_wall_outside_goal() {
        let mut puck = PuckState { x: PUCK_R + 1.0, y: 10.0, vx: -500.0, vy: 0.0 };
        let result = step_puck(&mut puck, 0.016);
        assert!(result.goal_scored.is_none());
        assert!(puck.vx > 0.0, "puck should bounce off left wall");
    }

    #[test]
    fn mallet_collision_pushes_puck_away() {
        let mut puck = PuckState { x: 100.0, y: 200.0, vx: -50.0, vy: 0.0 };
        // Mallet at 60, 200 — puck is 40px away, min dist = 60, so overlap
        apply_mallet_collision(&mut puck, 60.0, 200.0, 0.0, 0.0);
        assert!(puck.vx > 0.0, "puck should be deflected to the right");
        let dist = ((puck.x - 60.0).powi(2) + (puck.y - 200.0).powi(2)).sqrt();
        assert!(
            dist >= PUCK_R + MALLET_R - 0.1,
            "puck should be separated from mallet"
        );
    }
}
