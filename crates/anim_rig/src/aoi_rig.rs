//! Reference-driven procedural rig, 2-bone IK posing, and secondary Verlet
//! simulation for protagonist **Aoi Takahashi**.
//!
//! # Reference-Driven Kinematic & Timing Notes (Stage 2 Breakdown)
//! Grounded in `assets/concept_refs/04_ModelSheet_Aoi_Turnaround_Expressions.jpg`
//! and `assets/concept_refs/11_AnimRef_Aoi_Combat_Keyframes.jpg` (2:1 Isometric,
//! 26.5° axonometric camera, 6.5-head anime athletic proportions at ~130 rig units
//! tall; ground contact origin `(0, 0)`, `+X` screen-right, `-Y` up, `+Y` down):
//!
//! - **Canonical Proportions (`04_ModelSheet_Aoi`):**
//!   - Standing head height `~20` units, total height `~130` units (`6.5` heads).
//!   - Leg segments: thigh `29.0`, shin `29.0` (total reach `58.0`); standing pelvis
//!     at `y = -58.0` preserves slight athletic knee flex.
//!   - Arm segments: upper arm `21.0`, forearm `21.0` (total reach `42.0`).
//!   - Oversized olive MA-1 jacket (`#2F3A36`) with wide shoulders (`±10.5` x-offset
//!     from spine top) and flared rear hem (`jacket_tail` Verlet chain).
//!   - Right-hip modular pocket synth (`pelvis + (-10*f, 2)`) with **2 looped
//!     patch cables** (`patch_cables`), neck monitor headphones (`headphone_cord`),
//!     and asymmetrical dark indigo bob (`hair_chains[0..3]`: left bang, crown tail,
//!     right bob strand).
//!
//! - **120 Hz Timing, Weight & Staging (`11_AnimRef_Aoi_Combat_Keyframes`):**
//!   1. `Idle` (Pose 1, BPM-synced loop): Subtle pelvis bounce (`±2.0` units) on
//!      quarter-note `beat_pulse` + breathing phase; lead left fist raised at chest
//!      guard, rear right hand poised near right-hip pocket synth.
//!   2. `Run` (Pose 2, `0.48 s` / ~58 ticks @ 120 Hz full 2-step cycle):
//!      - Forward torso lean (`0.28 rad`), double-frequency hip vertical arc (`±3.8`
//!        units: lowest at mid-stance absorption, highest at flight apex).
//!      - **Foot-plant lock window:** Stance foot tracks backward along the ground
//!        plane (`y ≈ -2.0`) during `0.00..0.45` of each leg's stride before heel-lift
//!        and high knee-tuck swing (`0.45..1.00`).
//!      - **Contralateral Correction:** Explicitly corrects Pose 2's ipsilateral
//!        sketch—**left leg forward strictly pairs with right arm forward**, and
//!        **right leg forward strictly pairs with left arm forward**, with opposite
//!        shoulder-hip counter-rotation.
//!   3. `TempoDash` (Pose 3, `16 ticks` / `0.133 s` burst):
//!      - Frame 1-2 snap into deep horizontal lean (`0.68 rad`), low pelvis
//!        (`y = -48`), front knee tucked aggressively forward, rear leg extended far
//!        back, trailing arm flung behind, `dash_afterimage_alpha` peaking at `0.85`.
//!   4. `LeadSlash` (Pose 4, `0.16 s` / ~19 ticks):
//!      - 3-tick coil anticipation -> 5-tick wide martial lunge (`left_leg` planted
//!        forward, `right_leg` braced straight back) -> horizontal extended firing
//!        arm (`right_arm`) projecting waveform beam from `synth_emitter_pos` ->
//!        4-tick hit-stop/follow-through -> 4-tick recovery. Off-arm (`left_arm`)
//!        counter-rotates sharply backward.
//!   5. `SubSlam` (Pose 5, `0.20 s` / 24 ticks):
//!      - 3-tick upward windup -> 4-tick heavy drop into low kneeling impact
//!        (`pelvis.y = -26`, torso hunched at `1.10 rad` so shoulder descends within
//!        arm reach of ground) -> front knee bent ~90°, rear knee dropped toward
//!        ground plane, slamming palm (`right_arm.end`) touching ground (`y = 0.0`)
//!        from ticks 7..18, counterbalance left arm raised behind.
//!   6. `PadCast` (`0.50 s` / 60 ticks harmonic channel):
//!      - Grounded wide stance, upright open chest (`-0.06 rad`), both open palms
//!        lifted with oscillating synth cuff aura (`±4.5` units harmonic float).
//!   7. `PercParry` (Pose 6, `0.16 s` / ~19 ticks):
//!      - Frame-1 snap crossed-forearm X-guard tightly locked in front of chest/chin,
//!        braced low knees, crisp 2-tick snap recoil into 10-tick guard hold.
//!   8. `HitRecoil` (`0.18 s` / ~22 ticks):
//!      - Frame-1 knockback snap: backward torso arch (`-0.40 rad`), head thrown
//!        back, arms flung wide/high in flinch, staggered knees, strong horizontal
//!        acceleration impulse whipping all 7 Verlet chains.

use std::f32::consts::TAU;

use game_data::{AoiAnimState, AoiExpression};
use glam::Vec2;
use kurbo::{Affine, BezPath};

use crate::ik::{solve_two_bone_ik, TwoBoneSolution};
use crate::verlet::VerletChain;

const LEG_UPPER_LEN: f32 = 29.0;
const LEG_LOWER_LEN: f32 = 29.0;
const ARM_UPPER_LEN: f32 = 21.0;
const ARM_LOWER_LEN: f32 = 21.0;
const VERLET_ITERATIONS: usize = 8;

const RUN_CYCLE_SECS: f32 = 0.48;
const IDLE_CYCLE_SECS: f32 = 0.80;
const PAD_CYCLE_SECS: f32 = 0.64;
const DASH_CYCLE_SECS: f32 = 0.16;
const SLASH_CYCLE_SECS: f32 = 0.16;
const SLAM_CYCLE_SECS: f32 = 0.20;
const PARRY_CYCLE_SECS: f32 = 0.16;
const RECOIL_CYCLE_SECS: f32 = 0.18;

/// Persistent per-character rig state for Aoi Takahashi, holding Verlet secondary
/// physics chains, cycle phase, facing direction, and deterministic hit-stop state.
#[derive(Debug, Clone)]
pub struct AoiRigState {
    /// 3 asymmetrical dark indigo hair strands: `[left_bang, crown_tail, right_bob]`.
    pub hair_chains: [VerletChain; 3],
    /// Oversized MA-1 rear hem flare.
    pub jacket_tail: VerletChain,
    /// 2 loose modular patch cables looping from Aoi's right-hip pocket synth.
    pub patch_cables: [VerletChain; 2],
    /// Monitor headphone cord connecting earcup to jacket collar / hip synth.
    pub headphone_cord: VerletChain,
    /// Normalized phase in `[0.0, 1.0)` within the active animation state.
    pub cycle_phase: f32,
    /// Remaining deterministic hit-stop freeze ticks (at 120 Hz).
    pub hit_stop_ticks: u16,
    /// Horizontal facing sign (`+1.0` screen-right, `-1.0` screen-left).
    pub facing_sign: f32,

    prev_state: AoiAnimState,
    prev_vel: Vec2,
    hit_stop_tick_counter: u32,
}

/// Output kinematic + secondary vector snapshot consumed by `vector_render` each frame.
#[derive(Debug, Clone)]
pub struct AoiRigPose {
    pub pelvis: Vec2,
    pub torso_top: Vec2,
    pub torso_tilt_rad: f32,
    pub head_pos: Vec2,
    pub head_tilt_rad: f32,
    pub facing_sign: f32,
    pub squash_scale: Vec2,
    pub left_leg: TwoBoneSolution,
    pub right_leg: TwoBoneSolution,
    pub left_arm: TwoBoneSolution,
    pub right_arm: TwoBoneSolution,
    /// Exact world-rig coordinate where synth waveform projectiles/beams spawn.
    pub synth_emitter_pos: Vec2,
    pub hair_paths: [BezPath; 3],
    pub jacket_tail_path: BezPath,
    pub cable_paths: [BezPath; 2],
    pub headphone_path: BezPath,
    pub dash_afterimage_alpha: f32,
    pub weapon_arc_hint: f32,
    pub anim_state: AoiAnimState,
    pub expression: AoiExpression,
}

impl Default for AoiRigState {
    fn default() -> Self {
        Self::new()
    }
}

impl AoiRigState {
    /// Initializes Aoi's rig in neutral standing posture with pre-allocated Verlet chains.
    pub fn new() -> Self {
        let head_anchor = Vec2::new(2.0, -115.0);
        let pelvis_anchor = Vec2::new(0.0, -58.0);

        let hair_chains = [
            // Left asymmetrical bang (shorter, crisp face frame)
            VerletChain::new(
                head_anchor + Vec2::new(7.0, -4.0),
                5,
                5.0,
                Vec2::new(0.25, 1.0),
                0.86,
                Vec2::new(0.0, 520.0),
                1.05,
            ),
            // Crown back tail (longest, expressive sakuga whip)
            VerletChain::new(
                head_anchor + Vec2::new(-8.0, -6.0),
                6,
                6.2,
                Vec2::new(-0.45, 0.9),
                0.89,
                Vec2::new(0.0, 480.0),
                1.35,
            ),
            // Right bob strand
            VerletChain::new(
                head_anchor + Vec2::new(-5.0, -2.0),
                5,
                5.4,
                Vec2::new(-0.2, 1.0),
                0.87,
                Vec2::new(0.0, 510.0),
                1.15,
            ),
        ];

        let jacket_tail = VerletChain::new(
            pelvis_anchor + Vec2::new(-12.0, -6.0),
            5,
            5.8,
            Vec2::new(-0.35, 0.95),
            0.88,
            Vec2::new(0.0, 620.0),
            1.25,
        );

        let patch_cables = [
            // Outer U-loop patch cable
            VerletChain::new(
                pelvis_anchor + Vec2::new(-9.0, 2.0),
                6,
                4.2,
                Vec2::new(-0.5, 0.85),
                0.84,
                Vec2::new(0.0, 680.0),
                0.95,
            ),
            // Inner tighter patch cable
            VerletChain::new(
                pelvis_anchor + Vec2::new(-7.0, 3.0),
                5,
                3.8,
                Vec2::new(-0.3, 0.95),
                0.84,
                Vec2::new(0.0, 700.0),
                0.85,
            ),
        ];

        let headphone_cord = VerletChain::new(
            Vec2::new(-3.0, -96.0),
            8,
            6.8,
            Vec2::new(-0.2, 1.0),
            0.86,
            Vec2::new(0.0, 620.0),
            0.90,
        );

        Self {
            hair_chains,
            jacket_tail,
            patch_cables,
            headphone_cord,
            cycle_phase: 0.0,
            hit_stop_ticks: 0,
            facing_sign: 1.0,
            prev_state: AoiAnimState::Idle,
            prev_vel: Vec2::ZERO,
            hit_stop_tick_counter: 0,
        }
    }

    /// Triggers a deterministic hit-stop impact freeze for `ticks` (120 Hz).
    pub fn trigger_hit_stop(&mut self, ticks: u16) {
        self.hit_stop_ticks = self.hit_stop_ticks.max(ticks);
    }

    /// Advances Aoi's procedural kinematics and secondary Verlet chains by `dt` seconds
    /// and returns a complete [`AoiRigPose`] snapshot for `vector_render`.
    pub fn update(
        &mut self,
        anim_state: AoiAnimState,
        expression: AoiExpression,
        vel_world: Vec2,
        aim_dir: Vec2,
        beat_pulse: f32,
        dt: f32,
    ) -> AoiRigPose {
        let safe_dt = if dt.is_finite() && dt > 0.0 {
            dt.min(0.05)
        } else {
            1.0 / 120.0
        };
        let vel_screen = if vel_world.is_finite() {
            world_to_iso_screen(vel_world)
        } else {
            Vec2::ZERO
        };
        let aim_screen = if aim_dir.is_finite() {
            world_to_iso_screen(aim_dir)
        } else {
            Vec2::X
        };
        let pulse = if beat_pulse.is_finite() {
            beat_pulse.clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Update facing direction cleanly in 2:1 iso screen space without deadzone flicker.
        if aim_screen.length_squared() > 1e-4 && aim_screen.x.abs() > 0.08 {
            self.facing_sign = if aim_screen.x >= 0.0 { 1.0 } else { -1.0 };
        } else if vel_screen.x.abs() > 0.2 {
            self.facing_sign = if vel_screen.x >= 0.0 { 1.0 } else { -1.0 };
        }

        // Reset phase cleanly when entering a discrete action/combat state.
        if anim_state != self.prev_state {
            if !matches!(anim_state, AoiAnimState::Idle | AoiAnimState::Run)
                || !matches!(self.prev_state, AoiAnimState::Idle | AoiAnimState::Run)
            {
                self.cycle_phase = 0.0;
            }
            self.prev_state = anim_state;
        }

        // Hit-stop freezes primary phase progression and injects micro-shake.
        let in_hit_stop = self.hit_stop_ticks > 0;
        if in_hit_stop {
            self.hit_stop_ticks -= 1;
            self.hit_stop_tick_counter = self.hit_stop_tick_counter.wrapping_add(1);
        } else {
            let speed = vel_screen.length();
            let cycle_rate = match anim_state {
                AoiAnimState::Idle => 1.0 / IDLE_CYCLE_SECS,
                AoiAnimState::Run => {
                    (1.0 / RUN_CYCLE_SECS) * (0.55 + 0.45 * (speed / 6.8).clamp(0.2, 1.5))
                }
                AoiAnimState::TempoDash => 1.0 / DASH_CYCLE_SECS,
                AoiAnimState::LeadSlash => 1.0 / SLASH_CYCLE_SECS,
                AoiAnimState::SubSlam => 1.0 / SLAM_CYCLE_SECS,
                AoiAnimState::PadCast => 1.0 / PAD_CYCLE_SECS,
                AoiAnimState::PercParry | AoiAnimState::BassGuard => 1.0 / PARRY_CYCLE_SECS,
                AoiAnimState::HitRecoil => 1.0 / RECOIL_CYCLE_SECS,
                AoiAnimState::JumpAscend => 1.0 / 0.36,
                AoiAnimState::DoubleJumpSpin => 1.0 / 0.34,
                AoiAnimState::FallDescend => 1.0 / 0.60,
                AoiAnimState::WallSlide => 1.0 / 0.56,
                AoiAnimState::LedgeHang => 1.0 / 0.72,
                AoiAnimState::LedgeVault => 1.0 / 0.24,
                AoiAnimState::LadderClimb => 1.0 / 0.44,
                AoiAnimState::AirDash => 1.0 / DASH_CYCLE_SECS,
                AoiAnimState::BassSlam => 1.0 / SLAM_CYCLE_SECS,
            };
            self.cycle_phase = if matches!(
                anim_state,
                AoiAnimState::Idle
                    | AoiAnimState::Run
                    | AoiAnimState::PadCast
                    | AoiAnimState::FallDescend
                    | AoiAnimState::WallSlide
                    | AoiAnimState::LedgeHang
                    | AoiAnimState::LadderClimb
                    | AoiAnimState::DoubleJumpSpin
            ) {
                (self.cycle_phase + safe_dt * cycle_rate).rem_euclid(1.0)
            } else {
                (self.cycle_phase + safe_dt * cycle_rate).min(1.0)
            };
        }

        let aim_screen_norm = aim_screen.normalize_or_zero();
        let mut pose = self.evaluate_primary_pose(anim_state, expression, aim_screen_norm, pulse);

        let hit_stop_shake = if in_hit_stop {
            let shake = if self.hit_stop_tick_counter.is_multiple_of(2) {
                Vec2::new(1.4, -0.5)
            } else {
                Vec2::new(-1.4, 0.5)
            };
            pose.pelvis += shake;
            pose.torso_top += shake;
            pose.head_pos += shake;
            pose.left_leg.root += shake;
            pose.left_leg.mid += shake;
            pose.left_leg.end += shake;
            pose.right_leg.root += shake;
            pose.right_leg.mid += shake;
            pose.right_leg.end += shake;
            pose.left_arm.root += shake;
            pose.left_arm.mid += shake;
            pose.left_arm.end += shake;
            pose.right_arm.root += shake;
            pose.right_arm.mid += shake;
            pose.right_arm.end += shake;
            pose.synth_emitter_pos += shake;
            Some(shake)
        } else {
            None
        };

        // Compute screen-space inertial wind / whip acceleration for Verlet chains.
        let accel_screen = (vel_screen - self.prev_vel) / safe_dt;
        self.prev_vel = vel_screen;
        let wind_from_vel = Vec2::new(-vel_screen.x * 38.0, -vel_screen.y * 16.0);
        let whip_from_accel = Vec2::new(
            (-accel_screen.x * 5.0).clamp(-1400.0, 1400.0),
            (-accel_screen.y * 3.0).clamp(-800.0, 800.0),
        );
        let state_impulse = match anim_state {
            AoiAnimState::TempoDash => Vec2::new(-self.facing_sign * 950.0, -140.0),
            AoiAnimState::AirDash => Vec2::new(-self.facing_sign * 1350.0, -40.0),
            AoiAnimState::JumpAscend => Vec2::new(-self.facing_sign * 180.0, 480.0),
            AoiAnimState::DoubleJumpSpin => Vec2::new(-self.facing_sign * 260.0, 220.0),
            AoiAnimState::FallDescend => Vec2::new(-self.facing_sign * 140.0, -560.0),
            AoiAnimState::WallSlide => Vec2::new(self.facing_sign * 90.0, -340.0),
            AoiAnimState::LedgeVault => Vec2::new(-self.facing_sign * 340.0, 140.0),
            AoiAnimState::BassGuard => Vec2::new(-self.facing_sign * 160.0, -60.0),
            AoiAnimState::LeadSlash => Vec2::new(-self.facing_sign * 420.0, -80.0),
            AoiAnimState::SubSlam | AoiAnimState::BassSlam => {
                if self.cycle_phase < 0.35 {
                    Vec2::new(0.0, -450.0)
                } else {
                    Vec2::new(-self.facing_sign * 260.0, -240.0)
                }
            }
            AoiAnimState::HitRecoil => Vec2::new(self.facing_sign * 780.0, -320.0),
            AoiAnimState::PadCast => Vec2::new(0.0, -220.0 - pulse * 180.0),
            _ => Vec2::ZERO,
        };
        let ext_accel = wind_from_vel + whip_from_accel + state_impulse;
        if !in_hit_stop {
            self.step_verlet_chains(&pose, ext_accel, safe_dt);
        }

        pose.hair_paths = [
            self.hair_chains[0].to_bez_path(),
            self.hair_chains[1].to_bez_path(),
            self.hair_chains[2].to_bez_path(),
        ];
        pose.jacket_tail_path = self.jacket_tail.to_bez_path();
        pose.cable_paths = [
            self.patch_cables[0].to_bez_path(),
            self.patch_cables[1].to_bez_path(),
        ];
        pose.headphone_path = self.headphone_cord.to_bez_path();

        if let Some(shake) = hit_stop_shake {
            let xform = Affine::translate((shake.x as f64, shake.y as f64));
            for hp in &mut pose.hair_paths {
                hp.apply_affine(xform);
            }
            pose.jacket_tail_path.apply_affine(xform);
            for cp in &mut pose.cable_paths {
                cp.apply_affine(xform);
            }
            pose.headphone_path.apply_affine(xform);
        }

        pose
    }

    /// Deterministic pure frame sampler for headless `asset_preview --anim <state> --frames <N>`.
    ///
    /// Guarantees repeatable, steady-state contact strips across all 8 animation states.
    pub fn sample_animation_frame(
        state: AoiAnimState,
        frame_idx: usize,
        total_frames: usize,
    ) -> AoiRigPose {
        let total = total_frames.max(1);
        let clamped_idx = frame_idx.min(total - 1);
        let mut rig = Self::new();

        let (vel, aim, expr, action_secs, cyclic) = match state {
            AoiAnimState::Idle => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                IDLE_CYCLE_SECS,
                true,
            ),
            AoiAnimState::Run => (
                Vec2::new(3.4, -3.4),
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                RUN_CYCLE_SECS,
                true,
            ),
            AoiAnimState::TempoDash => (
                Vec2::new(8.75, -8.75),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                DASH_CYCLE_SECS,
                false,
            ),
            AoiAnimState::LeadSlash => (
                Vec2::new(1.0, -1.0),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                SLASH_CYCLE_SECS,
                false,
            ),
            AoiAnimState::SubSlam => (
                Vec2::new(0.25, -0.25),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                SLAM_CYCLE_SECS,
                false,
            ),
            AoiAnimState::PadCast => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Ecstatic,
                PAD_CYCLE_SECS,
                true,
            ),
            AoiAnimState::PercParry => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                PARRY_CYCLE_SECS,
                false,
            ),
            AoiAnimState::BassGuard => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                PARRY_CYCLE_SECS,
                false,
            ),
            AoiAnimState::HitRecoil => (
                Vec2::new(-2.25, 2.25),
                Vec2::new(1.0, -1.0),
                AoiExpression::Surprised,
                RECOIL_CYCLE_SECS,
                false,
            ),
            AoiAnimState::AirDash => (
                Vec2::new(11.5, -11.5),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                DASH_CYCLE_SECS,
                false,
            ),
            AoiAnimState::BassSlam => (
                Vec2::new(0.25, -0.25),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                SLAM_CYCLE_SECS,
                false,
            ),
            AoiAnimState::JumpAscend => (
                Vec2::new(3.0, -3.0),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                0.36,
                false,
            ),
            AoiAnimState::DoubleJumpSpin => (
                Vec2::new(2.2, -2.2),
                Vec2::new(1.0, -1.0),
                AoiExpression::Ecstatic,
                0.34,
                true,
            ),
            AoiAnimState::FallDescend => (
                Vec2::new(1.2, -1.2),
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                0.60,
                true,
            ),
            AoiAnimState::WallSlide => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                0.56,
                true,
            ),
            AoiAnimState::LedgeHang => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                0.72,
                true,
            ),
            AoiAnimState::LedgeVault => (
                Vec2::new(2.8, -2.8),
                Vec2::new(1.0, -1.0),
                AoiExpression::Determined,
                0.24,
                false,
            ),
            AoiAnimState::LadderClimb => (
                Vec2::ZERO,
                Vec2::new(1.0, -1.0),
                AoiExpression::Focused,
                0.44,
                true,
            ),
        };

        // Pre-roll Verlet chains cleanly into steady-state motion before frame 0.
        let sim_dt = 1.0 / 120.0;
        if cyclic {
            let pre_ticks = (action_secs / sim_dt).round() as usize;
            for t in 0..pre_ticks {
                let pulse = (1.0 - (t as f32 / pre_ticks as f32)).powi(2);
                rig.update(state, expr, vel, aim, pulse, sim_dt);
            }
            rig.cycle_phase = 0.0;
        } else {
            for _ in 0..18 {
                rig.update(AoiAnimState::Idle, expr, Vec2::ZERO, aim, 0.25, sim_dt);
            }
        }

        // Step frame-by-frame up to clamped_idx using fine 120 Hz-bounded substeps.
        let frame_dt = action_secs / total as f32;
        let substeps = ((frame_dt / sim_dt).ceil() as usize).max(1);
        let sub_dt = frame_dt / substeps as f32;

        let mut pose = rig.update(state, expr, vel, aim, 0.5, 0.0);
        for f_step in 0..=clamped_idx {
            let beat_p = 1.0 - (f_step as f32 / total as f32);
            if f_step == 0 {
                pose = rig.update(state, expr, vel, aim, beat_p, 0.0);
            } else {
                for _ in 0..substeps {
                    pose = rig.update(state, expr, vel, aim, beat_p, sub_dt);
                }
            }
        }
        pose
    }

    fn evaluate_primary_pose(
        &self,
        state: AoiAnimState,
        expression: AoiExpression,
        aim_screen_norm: Vec2,
        beat_pulse: f32,
    ) -> AoiRigPose {
        let f = self.facing_sign;
        let p = self.cycle_phase;
        let knee_bend = -f;

        let mut dash_afterimage_alpha = 0.0;
        let mut weapon_arc_hint = 0.0;
        let mut squash_scale = Vec2::ONE;

        // First compute pelvis, spine tilt, head tilt, and shoulder counter-rotation yaw
        // so `torso_top` is derived ONCE before placing any hand or emitter target.
        let (pelvis, torso_tilt_rad, head_tilt_rad, shoulder_yaw_offset) = match state {
            AoiAnimState::Idle => {
                let breath = (p * TAU).sin();
                let bounce = breath * 1.4 + beat_pulse * 2.2;
                squash_scale = Vec2::new(1.0 + beat_pulse * 0.03, 1.0 - beat_pulse * 0.03);
                (Vec2::new(0.0, -58.0 + bounce), 0.10 * f, 0.03 * f, 2.5 * f)
            }
            AoiAnimState::Run => {
                // Lowered baseline (-53.5) keeps heel-strike & toe-off within leg reach (58.0).
                let vert_arc = (p * TAU * 2.0).sin() * 3.0;
                let yaw = -(p * TAU).cos() * 4.0 * f;
                (Vec2::new(0.0, -53.5 + vert_arc), 0.28 * f, 0.10 * f, yaw)
            }
            AoiAnimState::TempoDash => {
                let ease = (p * std::f32::consts::FRAC_PI_2).sin();
                let recover = smoothstep(0.75, 1.0, p);
                let dash_blend = ease * (1.0 - 0.35 * recover);
                squash_scale = Vec2::new(1.16, 0.86);
                dash_afterimage_alpha = (0.85 * (1.0 - recover)).clamp(0.15, 0.85);
                (
                    Vec2::new(-4.0 * f, -48.0 - 4.0 * (1.0 - dash_blend)),
                    (0.68 * dash_blend + 0.22 * (1.0 - dash_blend)) * f,
                    0.18 * f,
                    4.0 * f,
                )
            }
            AoiAnimState::AirDash => {
                let recover = smoothstep(0.78, 1.0, p);
                squash_scale = Vec2::new(1.22, 0.82);
                dash_afterimage_alpha = (0.85 * (1.0 - recover)).clamp(0.22, 0.85);
                weapon_arc_hint = 0.85;
                (
                    Vec2::new(-6.0 * f, -52.0),
                    (1.16 * (1.0 - 0.25 * recover)) * f,
                    0.22 * f,
                    3.0 * f,
                )
            }
            AoiAnimState::LeadSlash => {
                let lunge = if p < 0.18 {
                    -(p / 0.18) * 0.25
                } else if p < 0.40 {
                    smoothstep(0.18, 0.40, p)
                } else {
                    1.0 - 0.20 * smoothstep(0.75, 1.0, p)
                };
                weapon_arc_hint = if (0.18..=0.82).contains(&p) { 1.0 } else { 0.35 };
                squash_scale = Vec2::new(1.0 + 0.08 * lunge.max(0.0), 1.0 - 0.06 * lunge.max(0.0));
                (Vec2::new(4.0 * f * lunge, -46.0), 0.34 * f, 0.08 * f, -5.0 * f)
            }
            AoiAnimState::SubSlam => {
                let slam_t = smoothstep(0.18, 0.36, p);
                let pelvis_y = -50.0 * (1.0 - slam_t) + (-26.0) * slam_t;
                if slam_t > 0.85 {
                    squash_scale = Vec2::new(1.14, 0.88);
                    weapon_arc_hint = 1.0;
                } else {
                    squash_scale = Vec2::new(0.94, 1.08);
                    weapon_arc_hint = 0.3;
                }
                (
                    Vec2::new(-5.0 * f, pelvis_y),
                    (0.15 * (1.0 - slam_t) + 1.24 * slam_t) * f,
                    0.25 * f * slam_t,
                    3.0 * f,
                )
            }
            AoiAnimState::BassSlam => {
                let impact_t = smoothstep(0.32, 0.52, p);
                let pelvis_y = -46.0 * (1.0 - impact_t) + (-24.0) * impact_t;
                if impact_t > 0.75 {
                    squash_scale = Vec2::new(1.20, 0.82);
                    weapon_arc_hint = 1.0;
                } else {
                    squash_scale = Vec2::new(0.90, 1.12);
                    weapon_arc_hint = 0.65;
                }
                (
                    Vec2::new(-4.0 * f * impact_t, pelvis_y),
                    (0.84 * (1.0 - impact_t) + 1.28 * impact_t) * f,
                    (0.28 * (1.0 - impact_t) + 0.22 * impact_t) * f,
                    2.5 * f,
                )
            }
            AoiAnimState::PadCast => {
                let breath = (p * TAU).sin() * 1.5;
                weapon_arc_hint = 0.55 + 0.45 * (p * TAU).sin();
                squash_scale =
                    Vec2::new(1.0 - pulse_squash(beat_pulse), 1.0 + pulse_squash(beat_pulse));
                (Vec2::new(0.0, -53.0 + breath), -0.06 * f, -0.08 * f, 0.0)
            }
            AoiAnimState::PercParry => {
                let snap = if p < 0.15 {
                    smoothstep(0.0, 0.15, p)
                } else {
                    1.0 - 0.10 * smoothstep(0.75, 1.0, p)
                };
                let recoil_x = if p < 0.20 { -2.5 * f } else { 0.0 };
                squash_scale = Vec2::new(0.95, 1.05);
                weapon_arc_hint = if snap > 0.5 { 0.9 } else { 0.4 };
                (Vec2::new(-2.0 * f + recoil_x, -55.0), 0.08 * f, 0.04 * f, 1.5 * f)
            }
            AoiAnimState::BassGuard => {
                let brace = (p * TAU).sin() * 1.0;
                squash_scale = Vec2::new(1.04, 0.96);
                weapon_arc_hint = 1.0;
                (
                    Vec2::new(-3.0 * f, -51.0 + brace * 0.5),
                    0.06 * f,
                    0.02 * f,
                    3.0 * f,
                )
            }
            AoiAnimState::HitRecoil => {
                let recover = smoothstep(0.65, 1.0, p);
                let k = 1.0 - 0.35 * recover;
                squash_scale = Vec2::new(0.90, 1.10);
                (
                    Vec2::new(-6.0 * f * k, -53.0),
                    -0.40 * f * k,
                    -0.32 * f * k,
                    -3.0 * f,
                )
            }
            AoiAnimState::JumpAscend => {
                let spring = smoothstep(0.0, 0.35, p);
                squash_scale = Vec2::new(0.94, 1.07);
                (
                    Vec2::new(1.5 * f, -58.0 - 2.0 * spring),
                    0.18 * f,
                    -0.08 * f,
                    4.5 * f,
                )
            }
            AoiAnimState::DoubleJumpSpin => {
                let spin = (p * TAU - 0.35) * f;
                squash_scale = Vec2::new(0.96, 1.04);
                weapon_arc_hint = 1.0;
                dash_afterimage_alpha = 0.52;
                (Vec2::new(0.0, -54.0), spin, spin * 0.25, 0.0)
            }
            AoiAnimState::FallDescend => {
                let float_bob = (p * TAU).sin() * 1.8;
                squash_scale = Vec2::new(1.03, 0.97);
                (
                    Vec2::new(-1.5 * f, -55.0 + float_bob),
                    -0.14 * f,
                    0.06 * f,
                    1.0 * f,
                )
            }
            AoiAnimState::WallSlide => {
                let slide_bob = (p * TAU).sin() * 1.2;
                squash_scale = Vec2::new(0.96, 1.04);
                (
                    Vec2::new(-4.5 * f, -52.0 + slide_bob),
                    -0.18 * f,
                    0.10 * f,
                    -2.5 * f,
                )
            }
            AoiAnimState::LedgeHang => {
                let sway = (p * TAU).sin() * 1.6;
                squash_scale = Vec2::new(0.95, 1.05);
                (Vec2::new(-2.0 * f + sway * 0.4, -56.0 + sway), 0.05 * f, -0.14 * f, 0.0)
            }
            AoiAnimState::LedgeVault => {
                let vault_t = smoothstep(0.0, 0.85, p);
                let pitch = 0.62 * f * (1.0 - 0.35 * vault_t);
                squash_scale = Vec2::new(1.06, 0.94);
                (
                    Vec2::new((-4.0 + 10.0 * vault_t) * f, -48.0 - 6.0 * vault_t),
                    pitch,
                    0.12 * f,
                    3.5 * f,
                )
            }
            AoiAnimState::LadderClimb => {
                let rung_wave = (p * TAU).sin();
                squash_scale = Vec2::ONE;
                (
                    Vec2::new(0.0, -54.0 + rung_wave.abs() * 2.5),
                    0.12 * f,
                    -0.10 * f,
                    rung_wave * 4.2 * f,
                )
            }
        };

        let torso_top = pelvis + rotate_vec2(Vec2::new(0.0, -38.0), torso_tilt_rad);
        let head_pos = torso_top + rotate_vec2(Vec2::new(1.5 * f, -18.5), torso_tilt_rad * 0.45);

        let (
            left_foot_target,
            right_foot_target,
            left_hand_target,
            right_hand_target,
            synth_emitter_pos,
        ) = match state {
            AoiAnimState::Idle => {
                let breath = (p * TAU).sin();
                let left_foot = Vec2::new(16.0 * f, -2.0);
                let right_foot = Vec2::new(-16.0 * f, -3.0);
                let left_hand = torso_top + Vec2::new(20.0 * f, 4.0 + breath * 1.6);
                let right_hand = pelvis + Vec2::new(-11.0 * f, -4.0 + breath * 1.0);
                (left_foot, right_foot, left_hand, right_hand, right_hand)
            }
            AoiAnimState::Run => {
                let left_p = p;
                let right_p = (p + 0.5).rem_euclid(1.0);
                let left_foot = run_foot_target(left_p, f);
                let right_foot = run_foot_target(right_p, f);
                // Contralateral arms: right arm tracks left_p, left arm tracks right_p!
                let right_hand = torso_top + run_arm_offset(left_p, f);
                let left_hand = torso_top + run_arm_offset(right_p, f);
                let emitter = pelvis + Vec2::new(-9.0 * f, 2.0);
                (left_foot, right_foot, left_hand, right_hand, emitter)
            }
            AoiAnimState::TempoDash => {
                let left_foot = Vec2::new(19.0 * f, -18.0);
                let right_foot = Vec2::new(-36.0 * f, -10.0);
                let left_hand = torso_top + Vec2::new(21.0 * f, 4.0);
                let right_hand = torso_top + Vec2::new(-28.0 * f, 5.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::AirDash => {
                // Horizontal bullet-streamlined aerial silhouette
                let left_foot = pelvis + Vec2::new(-34.0 * f, 8.0);
                let right_foot = pelvis + Vec2::new(-44.0 * f, 2.0);
                let left_hand = torso_top + Vec2::new(34.0 * f, 1.0);
                let right_hand = torso_top + Vec2::new(-30.0 * f, 4.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::LeadSlash => {
                let lunge = if p < 0.18 {
                    -(p / 0.18) * 0.25
                } else if p < 0.40 {
                    smoothstep(0.18, 0.40, p)
                } else {
                    1.0 - 0.20 * smoothstep(0.75, 1.0, p)
                };
                let aim_y_bias = (aim_screen_norm.y * 8.0).clamp(-8.0, 8.0);
                let left_foot = Vec2::new((16.0 + 14.0 * lunge.max(0.0)) * f, -2.0);
                let right_foot = Vec2::new((-16.0 - 10.0 * lunge.max(0.0)) * f, -2.0);
                let right_hand =
                    torso_top + Vec2::new((16.0 + 23.0 * lunge.max(0.0)) * f, -1.0 + aim_y_bias);
                let left_hand = torso_top + Vec2::new(-26.0 * f, 6.0);
                let emitter = right_hand + Vec2::new(4.0 * f, 0.0);
                (left_foot, right_foot, left_hand, right_hand, emitter)
            }
            AoiAnimState::SubSlam => {
                let slam_t = smoothstep(0.18, 0.36, p);
                let palm_y = -46.0 * (1.0 - slam_t); // reaches exact 0.0 ground contact!
                let right_hand = Vec2::new(20.0 * f, palm_y);
                let left_hand =
                    torso_top + Vec2::new(-22.0 * f, -15.0 * slam_t + 4.0 * (1.0 - slam_t));
                let left_foot = Vec2::new(22.0 * f, -2.0);
                let right_foot = Vec2::new(-26.0 * f, -2.0);
                (left_foot, right_foot, left_hand, right_hand, right_hand)
            }
            AoiAnimState::BassSlam => {
                // Tight downward meteor dive compressing into crater impact
                let impact_t = smoothstep(0.32, 0.52, p);
                let left_foot = Vec2::new((12.0 + 12.0 * impact_t) * f, -22.0 * (1.0 - impact_t) - 2.0);
                let right_foot = Vec2::new((-12.0 - 14.0 * impact_t) * f, -18.0 * (1.0 - impact_t) - 2.0);
                let right_hand = Vec2::new(18.0 * f, -16.0 * (1.0 - impact_t));
                let left_hand =
                    torso_top + Vec2::new((-14.0 - 10.0 * impact_t) * f, -12.0 * impact_t + 12.0 * (1.0 - impact_t));
                (left_foot, right_foot, left_hand, right_hand, right_hand)
            }
            AoiAnimState::PadCast => {
                let osc = (p * TAU * 2.0).sin() * 4.5;
                let left_foot = Vec2::new(15.0 * f, -2.0);
                let right_foot = Vec2::new(-15.0 * f, -3.0);
                let left_hand = torso_top + Vec2::new(23.0 * f, -11.0 + osc);
                let right_hand = torso_top + Vec2::new(-12.0 * f, -15.0 - osc);
                let emitter = left_hand + Vec2::new(0.0, -4.0);
                (left_foot, right_foot, left_hand, right_hand, emitter)
            }
            AoiAnimState::PercParry => {
                let left_foot = Vec2::new(18.0 * f, -2.0);
                let right_foot = Vec2::new(-17.0 * f, -2.5);
                let guard_center = torso_top + Vec2::new(13.0 * f, -5.0);
                let left_hand = guard_center + Vec2::new(-1.5 * f, -3.0);
                let right_hand = guard_center + Vec2::new(1.5 * f, 2.5);
                (left_foot, right_foot, left_hand, right_hand, guard_center)
            }
            AoiAnimState::BassGuard => {
                // Grounded wide defensive stance projecting forearm/rig behind Bass Barrier
                let left_foot = Vec2::new(22.0 * f, -2.0);
                let right_foot = Vec2::new(-22.0 * f, -2.0);
                let guard_rig = torso_top + Vec2::new(25.0 * f, 3.0);
                let left_hand = guard_rig + Vec2::new(2.0 * f, -4.0);
                let right_hand = guard_rig + Vec2::new(-3.0 * f, 5.0);
                (left_foot, right_foot, left_hand, right_hand, guard_rig)
            }
            AoiAnimState::HitRecoil => {
                let left_foot = Vec2::new(14.0 * f, -6.0);
                let right_foot = Vec2::new(-20.0 * f, -2.0);
                let left_hand = torso_top + Vec2::new(24.0 * f, -18.0);
                let right_hand = torso_top + Vec2::new(-24.0 * f, -12.0);
                let emitter = pelvis + Vec2::new(-10.0 * f, 2.0);
                (left_foot, right_foot, left_hand, right_hand, emitter)
            }
            AoiAnimState::JumpAscend => {
                // Upward tucked lead knee, trailing extended leg, arms lifted forward-up
                let left_foot = Vec2::new(19.0 * f, -26.0);
                let right_foot = Vec2::new(-19.0 * f, -2.0);
                let left_hand = torso_top + Vec2::new(20.0 * f, -18.0);
                let right_hand = torso_top + Vec2::new(-10.0 * f, -24.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::DoubleJumpSpin => {
                // Compact mid-air tuck/spin rotation synced to phase
                let spin = (p * TAU - 0.35) * f;
                let left_foot = pelvis + rotate_vec2(Vec2::new(15.0 * f, 22.0), spin);
                let right_foot = pelvis + rotate_vec2(Vec2::new(-12.0 * f, 26.0), spin);
                let left_hand = torso_top + rotate_vec2(Vec2::new(16.0 * f, 4.0), spin);
                let right_hand = torso_top + rotate_vec2(Vec2::new(-12.0 * f, 8.0), spin);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::FallDescend => {
                // Buoyant outstretched legs, arms flared wide for air drag / slow-fall glide
                let flutter = (p * TAU).sin() * 3.0;
                let left_foot = Vec2::new(15.0 * f, -4.0);
                let right_foot = Vec2::new(-15.0 * f, -8.0);
                let left_hand = torso_top + Vec2::new(27.0 * f, -10.0 + flutter);
                let right_hand = torso_top + Vec2::new(-25.0 * f, -12.0 - flutter);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::WallSlide => {
                // Back/side braced against wall (-f), one foot planted on wall, upper hand gripping high
                let left_foot = Vec2::new(10.0 * f, -2.0);
                let right_foot = Vec2::new(-18.0 * f, -18.0);
                let left_hand = torso_top + Vec2::new(22.0 * f, -4.0);
                let right_hand = torso_top + Vec2::new(-16.0 * f, -24.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::LedgeHang => {
                // Both hands reaching straight up catching the ledge top above head, legs dangling/tucked below
                let sway = (p * TAU).sin() * 2.0;
                let left_foot = Vec2::new((6.0 + sway) * f, -4.0);
                let right_foot = Vec2::new((-10.0 + sway * 0.5) * f, -14.0);
                let left_hand = torso_top + Vec2::new(9.0 * f, -36.0);
                let right_hand = torso_top + Vec2::new(-6.0 * f, -35.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::LedgeVault => {
                // Athletic forward torso pitch & high knee drive vaulting cleanly over the ledge lip
                let vault_t = smoothstep(0.0, 0.85, p);
                let left_foot = Vec2::new((18.0 + 6.0 * vault_t) * f, -26.0 + 8.0 * vault_t);
                let right_foot = Vec2::new((-24.0 + 10.0 * vault_t) * f, -12.0);
                let left_hand = torso_top + Vec2::new(18.0 * f, 10.0);
                let right_hand = pelvis + Vec2::new(-8.0 * f, 4.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
            AoiAnimState::LadderClimb => {
                // Alternating left/right hand & foot rung-climbing cycle driven by vertical phase
                let osc = (p * TAU).sin();
                let left_lift = osc.max(0.0) * 14.0;
                let right_lift = (-osc).max(0.0) * 14.0;
                let left_foot = Vec2::new(9.0 * f, -8.0 - left_lift);
                let right_foot = Vec2::new(-9.0 * f, -8.0 - right_lift);
                let left_hand = torso_top + Vec2::new(11.0 * f, -22.0 - osc * 11.0);
                let right_hand = torso_top + Vec2::new(-7.0 * f, -22.0 + osc * 11.0);
                (left_foot, right_foot, left_hand, right_hand, left_hand)
            }
        };

        // Hip & shoulder sockets with subtle 2:1 isometric separation + counter-rotation
        let left_hip = pelvis + Vec2::new(3.5 * f, 0.0);
        let right_hip = pelvis + Vec2::new(-3.5 * f, 1.0);
        let left_shoulder = torso_top + Vec2::new(4.5 * f + shoulder_yaw_offset * 0.5, 2.5);
        let right_shoulder = torso_top + Vec2::new(-4.5 * f - shoulder_yaw_offset * 0.5, 2.5);

        let left_elbow_bend = anatomical_elbow_bend(left_shoulder, left_hand_target, f, state);
        let right_elbow_bend = anatomical_elbow_bend(right_shoulder, right_hand_target, f, state);

        let left_leg = solve_two_bone_ik(
            left_hip,
            left_foot_target,
            LEG_UPPER_LEN,
            LEG_LOWER_LEN,
            knee_bend,
        );
        let right_leg = solve_two_bone_ik(
            right_hip,
            right_foot_target,
            LEG_UPPER_LEN,
            LEG_LOWER_LEN,
            knee_bend,
        );
        let left_arm = solve_two_bone_ik(
            left_shoulder,
            left_hand_target,
            ARM_UPPER_LEN,
            ARM_LOWER_LEN,
            left_elbow_bend,
        );
        let right_arm = solve_two_bone_ik(
            right_shoulder,
            right_hand_target,
            ARM_UPPER_LEN,
            ARM_LOWER_LEN,
            right_elbow_bend,
        );

        AoiRigPose {
            pelvis,
            torso_top,
            torso_tilt_rad,
            head_pos,
            head_tilt_rad,
            facing_sign: f,
            squash_scale,
            left_leg,
            right_leg,
            left_arm,
            right_arm,
            synth_emitter_pos,
            hair_paths: [BezPath::new(), BezPath::new(), BezPath::new()],
            jacket_tail_path: BezPath::new(),
            cable_paths: [BezPath::new(), BezPath::new()],
            headphone_path: BezPath::new(),
            dash_afterimage_alpha,
            weapon_arc_hint,
            anim_state: state,
            expression,
        }
    }

    fn step_verlet_chains(&mut self, pose: &AoiRigPose, ext_accel: Vec2, dt: f32) {
        let f = pose.facing_sign;
        let head = pose.head_pos;

        // 3 asymmetrical indigo hair chains
        let hair_anchors = [
            head + Vec2::new(7.5 * f, -3.0),   // front/left bang
            head + Vec2::new(-8.0 * f, -6.5),  // crown back tail
            head + Vec2::new(-5.0 * f, -1.5),  // right side bob
        ];
        for (chain, anchor) in self.hair_chains.iter_mut().zip(hair_anchors.iter()) {
            chain.step(*anchor, ext_accel, dt, VERLET_ITERATIONS);
        }

        // Oversized MA-1 rear jacket hem flare
        let jacket_anchor = pose.pelvis + Vec2::new(-12.0 * f, -5.0);
        self.jacket_tail
            .step(jacket_anchor, ext_accel, dt, VERLET_ITERATIONS);

        // 2 looped modular patch cables anchored at right-hip pocket synth
        let hip_synth = pose.pelvis + Vec2::new(-9.5 * f, 2.0);
        self.patch_cables[0].step_pinned_ends(
            hip_synth + Vec2::new(-2.0 * f, -2.5),
            hip_synth + Vec2::new(2.5 * f, 3.0),
            ext_accel,
            dt,
            VERLET_ITERATIONS,
        );
        self.patch_cables[1].step_pinned_ends(
            hip_synth + Vec2::new(-f, -1.5),
            hip_synth + Vec2::new(3.0 * f, 1.5),
            ext_accel,
            dt,
            VERLET_ITERATIONS,
        );

        // Headphone cord from neck earcup down to right-hip pocket synth
        let neck_cup = pose.torso_top + Vec2::new(-3.0 * f, -2.0);
        self.headphone_cord.step_pinned_ends(
            neck_cup,
            hip_synth + Vec2::new(-f, -2.0),
            ext_accel,
            dt,
            VERLET_ITERATIONS,
        );
    }
}

/// Computes a weighty, non-skating 2D run foot target relative to ground origin `(0, 0)`.
///
/// `phase = 0.0` is front heel strike (`+22*f`), `0.0..0.50` locks along the ground
/// plane back to toe-off (`-22*f`), and `0.50..1.0` lifts cleanly into a forward knee-tuck arc.
#[inline]
fn run_foot_target(phase: f32, facing_sign: f32) -> Vec2 {
    if phase < 0.50 {
        let t = phase / 0.50;
        let x = (22.0 - 44.0 * t) * facing_sign;
        let heel_lift = if t > 0.80 {
            -((t - 0.80) / 0.20) * 3.5
        } else {
            0.0
        };
        Vec2::new(x, -2.0 + heel_lift)
    } else {
        let t = (phase - 0.50) / 0.50;
        let smooth_x = -22.0 + 44.0 * (0.5 - 0.5 * (t * std::f32::consts::PI).cos());
        let arc_y = -(t * std::f32::consts::PI).sin() * 20.0;
        Vec2::new(smooth_x * facing_sign, -2.0 + arc_y)
    }
}

/// Computes contralateral arm swing offset relative to shoulder (`torso_top`).
///
/// Uses the opposite leg's phase (`leg_phase = 0.0` -> forward arm `+21*f`;
/// `0.45` -> backward arm `-19*f`) so left leg forward pairs with right arm forward.
#[inline]
fn run_arm_offset(paired_leg_phase: f32, facing_sign: f32) -> Vec2 {
    let swing = (paired_leg_phase * TAU).cos();
    let x = swing * 20.0 * facing_sign;
    let y = 7.0 - swing.max(0.0) * 8.0 - (-swing).max(0.0) * 2.0;
    Vec2::new(x, y)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn rotate_vec2(v: Vec2, angle_rad: f32) -> Vec2 {
    let (s, c) = angle_rad.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

#[inline]
fn pulse_squash(beat_pulse: f32) -> f32 {
    beat_pulse * 0.025
}

#[inline]
fn world_to_iso_screen(v: Vec2) -> Vec2 {
    Vec2::new(v.x - v.y, (v.x + v.y) * 0.5)
}

#[inline]
fn anatomical_elbow_bend(
    shoulder: Vec2,
    hand: Vec2,
    facing_sign: f32,
    state: AoiAnimState,
) -> f32 {
    let rel = hand - shoulder;
    if matches!(
        state,
        AoiAnimState::LedgeHang | AoiAnimState::LadderClimb | AoiAnimState::JumpAscend
    ) && rel.y < 0.0
    {
        if rel.x * facing_sign >= 0.0 {
            facing_sign
        } else {
            -facing_sign
        }
    } else if rel.x * facing_sign < 0.0 && (state == AoiAnimState::HitRecoil || rel.y < 8.0) {
        -facing_sign
    } else {
        facing_sign
    }
}
