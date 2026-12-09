//! KRAFTWERK procedural 2-bone IK, Verlet chains, and reference-driven character/enemy rigs.

pub mod aoi_rig;
pub mod enemy;
pub mod ik;
pub mod verlet;

pub use aoi_rig::{AoiRigPose, AoiRigState};
pub use enemy::{compute_enemy_rig_pose, EnemyRigPose, HitStopTimer};
pub use ik::{solve_two_bone_ik, TwoBoneSolution};
pub use verlet::VerletChain;

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::{AoiAnimState, AoiExpression, EnemyKind};
    use glam::Vec2;

    fn vec2_is_finite(v: Vec2) -> bool {
        v.x.is_finite() && v.y.is_finite()
    }

    fn two_bone_is_finite(sol: &TwoBoneSolution) -> bool {
        vec2_is_finite(sol.root) && vec2_is_finite(sol.mid) && vec2_is_finite(sol.end)
    }

    fn bez_path_is_finite(path: &kurbo::BezPath) -> bool {
        path.elements().iter().all(|el| match el {
            kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) => p.x.is_finite() && p.y.is_finite(),
            kurbo::PathEl::QuadTo(p1, p2) => {
                p1.x.is_finite() && p1.y.is_finite() && p2.x.is_finite() && p2.y.is_finite()
            }
            kurbo::PathEl::CurveTo(p1, p2, p3) => {
                p1.x.is_finite()
                    && p1.y.is_finite()
                    && p2.x.is_finite()
                    && p2.y.is_finite()
                    && p3.x.is_finite()
                    && p3.y.is_finite()
            }
            kurbo::PathEl::ClosePath => true,
        })
    }

    #[test]
    fn two_bone_ik_hits_reachable_targets_within_epsilon() {
        let root = Vec2::new(10.0, -50.0);
        let upper_len = 29.0;
        let lower_len = 25.0;

        let targets = [
            Vec2::new(22.0, -5.0),
            Vec2::new(-8.0, -12.0),
            Vec2::new(35.0, -48.0),
            Vec2::new(10.0, -20.0),
        ];

        for target in targets {
            for bend_sign in [-1.0_f32, 1.0_f32] {
                let sol = solve_two_bone_ik(root, target, upper_len, lower_len, bend_sign);
                assert!(two_bone_is_finite(&sol));
                assert!((sol.root - root).length() < 1e-4);
                assert!(
                    (sol.end - target).length() < 1e-3,
                    "Expected end {:?} to match reachable target {:?}",
                    sol.end,
                    target
                );
                assert!(
                    ((sol.mid - sol.root).length() - upper_len).abs() < 1e-3,
                    "Upper bone length drifted"
                );
                assert!(
                    ((sol.end - sol.mid).length() - lower_len).abs() < 1e-3,
                    "Lower bone length drifted"
                );
            }
        }
    }

    #[test]
    fn handles_overstretched_and_zero_targets_without_nan() {
        let root = Vec2::new(4.0, -60.0);
        let upper_len = 29.0;
        let lower_len = 29.0;

        // Zero / coincident target
        let zero_sol = solve_two_bone_ik(root, root, upper_len, lower_len, -1.0);
        assert!(two_bone_is_finite(&zero_sol));
        assert!(((zero_sol.mid - zero_sol.root).length() - upper_len).abs() < 1e-3);
        assert!(((zero_sol.end - zero_sol.mid).length() - lower_len).abs() < 1e-3);

        // Extremely overstretched target
        let far_target = root + Vec2::new(500.0, 250.0);
        let far_sol = solve_two_bone_ik(root, far_target, upper_len, lower_len, 1.0);
        assert!(two_bone_is_finite(&far_sol));
        assert!((far_sol.end - far_sol.root).length() <= upper_len + lower_len);
        assert!(((far_sol.mid - far_sol.root).length() - upper_len).abs() < 1e-3);
        assert!(((far_sol.end - far_sol.mid).length() - lower_len).abs() < 1e-3);

        // Asymmetric lengths collapsed closer than |L1 - L2|
        let inner_sol = solve_two_bone_ik(root, root + Vec2::new(1.0, 0.0), 32.0, 18.0, -1.0);
        assert!(two_bone_is_finite(&inner_sol));
        assert!(((inner_sol.mid - inner_sol.root).length() - 32.0).abs() < 1e-3);
        assert!(((inner_sol.end - inner_sol.mid).length() - 18.0).abs() < 1e-3);
    }

    #[test]
    fn verlet_chain_stays_finite_and_preserves_segment_lengths_over_10000_ticks() {
        let mut chain = VerletChain::new(
            Vec2::new(0.0, -110.0),
            6,
            6.5,
            Vec2::new(-0.3, 1.0),
            0.88,
            Vec2::new(0.0, 520.0),
            1.2,
        );
        let dt = 1.0 / 120.0;

        for tick in 0..10_000_u32 {
            let t = tick as f32 * dt;
            let anchor = Vec2::new((t * 7.0).sin() * 14.0, -110.0 + (t * 14.0).cos() * 4.0);
            let wind = Vec2::new((t * 3.1).sin() * 650.0, (t * 5.3).cos() * 180.0);
            chain.step(anchor, wind, dt, 10);

            for p in &chain.nodes {
                assert!(vec2_is_finite(*p), "Non-finite node at tick {tick}: {p:?}");
            }
            for seg in chain.nodes.windows(2) {
                let len = (seg[1] - seg[0]).length();
                assert!(
                    (len - chain.seg_len).abs() < 0.15,
                    "Segment length drifted at tick {tick}: got {len}, expected {}",
                    chain.seg_len
                );
            }
        }

        let path = chain.to_bez_path();
        assert!(!path.elements().is_empty());
        assert!(bez_path_is_finite(&path));
    }

    #[test]
    fn aoi_run_cycle_uses_contralateral_opposite_limb_swing() {
        let total = 24;
        let mut saw_left_leg_ahead_with_right_arm_ahead = false;
        let mut saw_right_leg_ahead_with_left_arm_ahead = false;

        for frame in 0..total {
            let pose = AoiRigState::sample_animation_frame(AoiAnimState::Run, frame, total);
            let leg_dx = pose.left_leg.end.x - pose.right_leg.end.x;
            let arm_dx = pose.right_arm.end.x - pose.left_arm.end.x;

            // Whenever legs have clear horizontal separation, opposite arm must lead!
            if leg_dx > 4.0 {
                assert!(
                    arm_dx > 2.0,
                    "Frame {frame}: left leg is forward (leg_dx={leg_dx:.2}) so right arm must lead (arm_dx={arm_dx:.2})"
                );
                saw_left_leg_ahead_with_right_arm_ahead = true;
            } else if leg_dx < -4.0 {
                assert!(
                    arm_dx < -2.0,
                    "Frame {frame}: right leg is forward (leg_dx={leg_dx:.2}) so left arm must lead (arm_dx={arm_dx:.2})"
                );
                saw_right_leg_ahead_with_left_arm_ahead = true;
            }
        }

        assert!(saw_left_leg_ahead_with_right_arm_ahead);
        assert!(saw_right_leg_ahead_with_left_arm_ahead);
    }

    #[test]
    fn all_eight_aoi_anim_states_produce_distinct_valid_poses_with_finite_coordinates() {
        let states = [
            AoiAnimState::Idle,
            AoiAnimState::Run,
            AoiAnimState::TempoDash,
            AoiAnimState::LeadSlash,
            AoiAnimState::SubSlam,
            AoiAnimState::PadCast,
            AoiAnimState::PercParry,
            AoiAnimState::HitRecoil,
        ];

        let mut poses = Vec::with_capacity(states.len());
        for state in states {
            // Sample mid-action peak frame (frame 12 of 24)
            let pose = AoiRigState::sample_animation_frame(state, 12, 24);
            assert_eq!(pose.anim_state, state);
            assert!(vec2_is_finite(pose.pelvis));
            assert!(vec2_is_finite(pose.torso_top));
            assert!(pose.torso_tilt_rad.is_finite());
            assert!(vec2_is_finite(pose.head_pos));
            assert!(pose.head_tilt_rad.is_finite());
            assert!(pose.facing_sign.is_finite());
            assert!(vec2_is_finite(pose.squash_scale));
            assert!(two_bone_is_finite(&pose.left_leg));
            assert!(two_bone_is_finite(&pose.right_leg));
            assert!(two_bone_is_finite(&pose.left_arm));
            assert!(two_bone_is_finite(&pose.right_arm));
            assert!(vec2_is_finite(pose.synth_emitter_pos));
            assert!(pose.dash_afterimage_alpha.is_finite());
            assert!(pose.weapon_arc_hint.is_finite());
            for hp in &pose.hair_paths {
                assert!(bez_path_is_finite(hp));
                assert!(!hp.elements().is_empty());
            }
            assert!(bez_path_is_finite(&pose.jacket_tail_path));
            for cp in &pose.cable_paths {
                assert!(bez_path_is_finite(cp));
            }
            assert!(bez_path_is_finite(&pose.headphone_path));
            poses.push(pose);
        }

        // Verify iconic pose invariants from 11_AnimRef_Aoi_Combat_Keyframes:
        // TempoDash: deep forward lean + active afterimage
        assert!(poses[2].torso_tilt_rad > 0.45);
        assert!(poses[2].dash_afterimage_alpha > 0.25);
        // LeadSlash: extended firing right arm forward, counter-rotated left arm back
        assert!(poses[3].right_arm.end.x - poses[3].torso_top.x > 25.0);
        assert!(poses[3].left_arm.end.x - poses[3].torso_top.x < -15.0);
        // SubSlam: palm touching ground plane (y ≈ 0.0)
        assert!(
            poses[4].right_arm.end.y.abs() < 1.0,
            "SubSlam palm y={}",
            poses[4].right_arm.end.y
        );
        // PercParry: tight crossed forearm guard in front of upper chest
        assert!((poses[6].left_arm.end - poses[6].right_arm.end).length() < 10.0);
        // HitRecoil: backward torso arch
        assert!(poses[7].torso_tilt_rad < -0.2);

        // Verify all 8 states are pairwise distinct in pose kinematics
        for i in 0..poses.len() {
            for j in (i + 1)..poses.len() {
                let a = &poses[i];
                let b = &poses[j];
                let diff = (a.pelvis - b.pelvis).length()
                    + (a.torso_top - b.torso_top).length()
                    + (a.left_arm.end - b.left_arm.end).length()
                    + (a.right_arm.end - b.right_arm.end).length()
                    + (a.left_leg.end - b.left_leg.end).length()
                    + (a.right_leg.end - b.right_leg.end).length()
                    + (a.torso_tilt_rad - b.torso_tilt_rad).abs() * 20.0;
                assert!(
                    diff > 8.0,
                    "States {:?} and {:?} are too similar (diff={diff:.2})",
                    a.anim_state,
                    b.anim_state
                );
            }
        }
    }

    #[test]
    fn hit_stop_and_enemy_telegraph_helpers_are_deterministic_and_finite() {
        let mut rig = AoiRigState::new();
        rig.trigger_hit_stop(4);
        let p0 = rig.update(
            AoiAnimState::LeadSlash,
            AoiExpression::Determined,
            Vec2::new(2.0, 0.0),
            Vec2::X,
            0.8,
            1.0 / 120.0,
        );
        assert_eq!(rig.hit_stop_ticks, 3);
        assert_eq!(rig.cycle_phase, 0.0, "Phase must stay frozen during hit-stop");
        assert!(vec2_is_finite(p0.pelvis));

        let mut timer = HitStopTimer::new();
        timer.trigger(3);
        assert!(timer.is_active());
        assert!(vec2_is_finite(timer.shake_offset(0)));
        assert!(timer.step());
        assert!(timer.step());
        assert!(timer.step());
        assert!(!timer.step());
        assert!(!timer.is_active());

        let turret_closed = compute_enemy_rig_pose(
            EnemyKind::NoiseGateTurret,
            10,
            0.5,
            false,
            false,
            false,
            0,
            0.5,
        );
        let turret_open = compute_enemy_rig_pose(
            EnemyKind::NoiseGateTurret,
            10,
            0.5,
            true,
            true,
            true,
            0,
            0.5,
        );
        assert!(turret_open.louver_open > turret_closed.louver_open);
        assert!(turret_open.hit_stop_active);
    }
}
