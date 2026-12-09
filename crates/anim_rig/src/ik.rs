//! Analytical 2-bone inverse kinematics (IK) solver for KRAFTWERK limbs.
//!
//! Uses exact law-of-cosines geometry with safe reach clamping so coincident,
//! zero-length, or overstretched targets never produce `NaN` or `Inf`.

use glam::Vec2;

/// Output joint positions from [`solve_two_bone_ik`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoBoneSolution {
    /// Root joint (hip or shoulder).
    pub root: Vec2,
    /// Middle hinge joint (knee or elbow).
    pub mid: Vec2,
    /// End effector joint (ankle/foot or wrist/hand).
    pub end: Vec2,
}

/// Solves a 2-bone limb analytically using the law of cosines.
///
/// # Coordinate & Bend Convention
/// In KRAFTWERK's 2D vector rig space (`+X` right, `-Y` up, `+Y` down):
/// - `bend_sign`: controls which side of the `root -> target` axis the middle
///   hinge bends toward (`>= 0.0` uses the left-hand perpendicular `(-dir.y, dir.x)`,
///   `< 0.0` uses `(+dir.y, -dir.x)`).
/// - For a character facing right (`+X`), legs pointing downward use `bend_sign = -1.0`
///   so knees bend forward (`+X`), and arms use `bend_sign = +1.0` so elbows bend
///   naturally backward/downward.
pub fn solve_two_bone_ik(
    root: Vec2,
    target: Vec2,
    upper_len: f32,
    lower_len: f32,
    bend_sign: f32,
) -> TwoBoneSolution {
    let l1 = if upper_len.is_finite() {
        upper_len.max(1e-3)
    } else {
        1e-3
    };
    let l2 = if lower_len.is_finite() {
        lower_len.max(1e-3)
    } else {
        1e-3
    };

    let safe_root = if root.is_finite() { root } else { Vec2::ZERO };
    let safe_target = if target.is_finite() {
        target
    } else {
        safe_root + Vec2::Y * (l1 + l2)
    };

    let min_reach = (l1 - l2).abs() + 1e-4;
    let max_reach = (l1 + l2 - 1e-4).max(min_reach + 1e-4);

    let delta = safe_target - safe_root;
    let raw_dist = delta.length();
    let dir = if raw_dist > 1e-6 {
        delta / raw_dist
    } else {
        // Deterministic fallback direction when target coincides with root.
        Vec2::Y
    };

    let dist = raw_dist.clamp(min_reach, max_reach);
    let end = safe_root + dir * dist;

    let cos_angle = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
    let sin_angle = (1.0 - cos_angle * cos_angle).max(0.0).sqrt();

    let perp = Vec2::new(-dir.y, dir.x);
    let sign = if bend_sign >= 0.0 { 1.0 } else { -1.0 };
    let mid = safe_root + dir * (l1 * cos_angle) + perp * (l1 * sin_angle * sign);

    TwoBoneSolution {
        root: safe_root,
        mid,
        end,
    }
}
