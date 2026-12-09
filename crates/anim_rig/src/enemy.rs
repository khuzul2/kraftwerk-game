//! Deterministic telegraph, squash-and-stretch, and hit-stop animation helpers
//! for Act I enemies and the Neukölln Soundcheck Dummy.

use game_data::EnemyKind;
use glam::Vec2;

/// Deterministic 120 Hz hit-stop freeze and impact vibration timer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HitStopTimer {
    remaining_ticks: u16,
}

impl HitStopTimer {
    /// Creates an inactive hit-stop timer.
    pub fn new() -> Self {
        Self { remaining_ticks: 0 }
    }

    /// Triggers or extends hit-stop for at least `ticks` (at 120 Hz).
    pub fn trigger(&mut self, ticks: u16) {
        self.remaining_ticks = self.remaining_ticks.max(ticks);
    }

    /// Advances one 120 Hz tick. Returns `true` while hit-stop freeze is active.
    pub fn step(&mut self) -> bool {
        if self.remaining_ticks > 0 {
            self.remaining_ticks -= 1;
            true
        } else {
            false
        }
    }

    /// Returns `true` if a hit-stop freeze is currently active.
    pub fn is_active(&self) -> bool {
        self.remaining_ticks > 0
    }

    /// Deterministic high-frequency horizontal vibration offset during hit-stop.
    pub fn shake_offset(&self, tick: u64) -> Vec2 {
        if self.remaining_ticks == 0 {
            return Vec2::ZERO;
        }
        let dir = if tick.is_multiple_of(2) { 1.0 } else { -1.0 };
        let amp = (self.remaining_ticks as f32 * 0.45).clamp(0.8, 3.0);
        Vec2::new(dir * amp, -amp * 0.25)
    }
}

/// Visual rig modulation snapshot for Act I enemies consumed by `vector_render`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyRigPose {
    /// Local screen-rig translation offset (hover bob, recoil kick, or hit-stop shake).
    pub offset: Vec2,
    /// Squash-and-stretch scale (`(1.0, 1.0)` at rest).
    pub squash_scale: Vec2,
    /// Body tilt in radians (stagger lean or recoil snap).
    pub tilt_rad: f32,
    /// Normalized telegraph intensity (`0.0..=1.0`) for glow & wind-up anticipation.
    pub telegraph_charge: f32,
    /// Normalized shutter louver aperture (`0.0` closed -> `1.0` breached open) for `NoiseGateTurret`.
    pub louver_open: f32,
    /// Audio-beat / coil pulse (`0.0..=1.0`) for `GroundHum`, `SubGolemBouncer`, and Boss.
    pub ring_pulse: f32,
    /// Vertical prism levitation offset (pixels) for `PhaseLinker` (`0.0` for non-prism archetypes).
    pub prism_bob: f32,
    /// Normalized harmonic barrier pulse (`0.0..=1.0`) for `PhaseLinker` and `CapacitorTower`.
    pub shield_pulse: f32,
    /// Scanline slice horizontal jitter for `StaticGlitch`.
    pub glitch_jitter: Vec2,
    /// True when hit-stop / hit-flash freeze compression is active.
    pub hit_stop_active: bool,
}

/// Evaluates deterministic telegraph, stagger, and hit-stop rig deformation
/// for any Act I [`EnemyKind`].
#[allow(clippy::too_many_arguments)]
pub fn compute_enemy_rig_pose(
    kind: EnemyKind,
    tick: u64,
    telegraph_ratio: f32,
    hit_flash: bool,
    staggered: bool,
    gate_breached: bool,
    boss_phase: u8,
    beat_pulse: f32,
) -> EnemyRigPose {
    let t = tick as f32 / 120.0;
    let tele = if telegraph_ratio.is_finite() {
        telegraph_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let pulse = if beat_pulse.is_finite() {
        beat_pulse.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut offset = Vec2::ZERO;
    let mut squash_scale = Vec2::ONE;
    let mut tilt_rad = 0.0;
    let mut louver_open = 0.0;
    let mut ring_pulse = pulse;
    let mut prism_bob = 0.0;
    let mut shield_pulse = 0.0;
    let mut glitch_jitter = Vec2::ZERO;

    match kind {
        EnemyKind::SoundcheckDummy => {
            // Spring-mounted hologram target rocks on impact and pulses on beat.
            if hit_flash {
                let dir = if tick.is_multiple_of(2) { 1.0 } else { -1.0 };
                tilt_rad = 0.14 * dir;
                squash_scale = Vec2::new(1.08, 0.92);
            } else {
                offset.y = -(t * 3.5).sin() * 1.5;
            }
        }
        EnemyKind::GroundHum => {
            // Low hovering cast-iron radiator drone bobbing with 50 Hz hum + telegraph squash.
            let hover = (t * 5.0).sin() * 2.8;
            offset.y = -4.0 + hover;
            if tele > 0.0 {
                let s = 1.0 + tele * 0.14;
                squash_scale = Vec2::new(s, 1.0 / s);
                ring_pulse = (pulse + tele * 0.65).min(1.0);
            }
        }
        EnemyKind::StaticGlitch => {
            // Pure procedural scanline humanoid jittering faster as telegraph nears discharge.
            let jitter_freq = 24.0 + tele * 42.0;
            let jx = (t * jitter_freq).sin() * (2.5 + tele * 6.0);
            let jy = (t * (jitter_freq * 0.7)).cos() * 1.5;
            glitch_jitter = Vec2::new(jx, jy);
            offset = Vec2::new(jx * 0.35, -2.0 + jy);
            squash_scale = Vec2::new(1.0 - tele * 0.12, 1.0 + tele * 0.16);
        }
        EnemyKind::NoiseGateTurret => {
            // Heavy gated shutter bollard: louvers snap open cleanly on gate breach.
            louver_open = if gate_breached {
                1.0
            } else {
                tele * 0.35
            };
            if tele > 0.0 {
                let tremble = if tick.is_multiple_of(2) { 0.8 } else { -0.8 } * tele;
                offset.x = tremble;
                squash_scale = Vec2::new(1.0 + tele * 0.08, 1.0 - tele * 0.06);
            }
        }
        EnemyKind::SubGolemBouncer => {
            // Heavy concrete golem: deep anticipation squat before SubWave slam.
            let step_bob = (t * 3.2).sin().abs() * -2.2;
            offset.y = step_bob;
            if tele > 0.0 {
                squash_scale = Vec2::new(1.0 + tele * 0.18, 1.0 - tele * 0.16);
                offset.y += tele * 5.0;
            }
            ring_pulse = (pulse * 0.8 + tele * 0.5).min(1.0);
        }
        EnemyKind::HiPassDrone => {
            // Agile cyan-fin tweeter skimmer: banking tilt, crisp high-frequency hover,
            // and aggressive forward dip on telegraph.
            let hover_fast = (t * 14.0).sin() * 3.0 + (t * 28.0).cos() * 0.8;
            let bank = (t * 4.8).sin();
            offset.x = bank * 2.4 + tele * 4.0;
            offset.y = -7.5 + hover_fast + tele * 7.5;
            tilt_rad = bank * 0.16 + tele * 0.28;
            squash_scale = Vec2::new(1.0 + tele * 0.14, 1.0 - tele * 0.12);
            ring_pulse = (pulse * 0.7 + tele * 0.5).clamp(0.0, 1.0);
        }
        EnemyKind::FeedbackSwarmer => {
            // Copper-coil micro-spider: frantic rapid jitter + tick-phase micro-hop bounce.
            let hop_phase = (tick % 16) as f32 / 16.0;
            let hop_arc = (hop_phase * std::f32::consts::PI).sin();
            let micro_hop = -hop_arc * (2.6 + tele * 2.4);
            let jitter_x = (t * 58.0).sin() * (1.6 + tele * 2.5);
            let jitter_y = (t * 44.0).cos() * 0.7;
            offset = Vec2::new(jitter_x, micro_hop + jitter_y);
            tilt_rad = (t * 36.0).sin() * 0.08 + tele * 0.10;
            squash_scale = Vec2::new(
                1.0 - hop_arc * 0.08 + tele * 0.14,
                1.0 + hop_arc * 0.10 - tele * 0.12,
            );
            ring_pulse = (pulse * 0.8 + tele * 0.4).clamp(0.0, 1.0);
        }
        EnemyKind::PhaseLinker => {
            // Stately grounded prism relay tower: anchored base with slow pulsing prism_bob,
            // harmonic shield_pulse, and subtle resonance glow on beat.
            offset = Vec2::ZERO;
            prism_bob = (t * 2.2).sin() * 4.5 - tele * 2.5;
            shield_pulse = (0.35 + 0.25 * (t * 2.8).sin() + pulse * 0.30 + tele * 0.35).clamp(0.0, 1.0);
            ring_pulse = (0.20 + pulse * 0.55 + tele * 0.35).clamp(0.0, 1.0);
            squash_scale = Vec2::new(1.0 - tele * 0.05, 1.0 + tele * 0.07);
        }
        EnemyKind::RadiatorWardenMidBoss => {
            // Heavy industrial steam boiler rig: deep boiler rumble, big squash-and-stretch windup
            // before piston slams, and intensified Phase 2 overpressure vibration.
            let phase_mult = if boss_phase >= 2 { 2.25 } else { 1.0 };
            let rumble_x =
                (t * 26.0).sin() * (0.85 * phase_mult) + (t * 47.0).cos() * (0.45 * phase_mult);
            let rumble_y = (t * 19.0).cos() * (0.55 * phase_mult);
            offset = Vec2::new(rumble_x, rumble_y + tele * 6.0);
            let windup = tele * (1.0 + 0.15 * (phase_mult - 1.0));
            squash_scale = Vec2::new(
                1.0 + windup * 0.26 + pulse * 0.03,
                1.0 - windup * 0.22 - pulse * 0.03,
            );
            tilt_rad = (t * 11.0).sin() * 0.03 * phase_mult;
            ring_pulse =
                (pulse * 0.55 + tele * 0.5 + if boss_phase >= 2 { 0.35 } else { 0.0 }).clamp(0.0, 1.0);
        }
        EnemyKind::EvictionTransformerBoss => {
            // 3-phase industrial transformer golem: coil vibration scales with boss_phase.
            let phase_amp = match boss_phase {
                0 | 1 => 1.0,
                2 => 1.6,
                _ => 2.4,
            };
            let buzz = (t * 38.0).sin() * 0.9 * phase_amp;
            offset.x = buzz * (0.4 + tele * 0.6);
            squash_scale = Vec2::new(
                1.0 + tele * 0.12 + pulse * 0.04,
                1.0 - tele * 0.10 - pulse * 0.04,
            );
            ring_pulse = (pulse * 0.6 + tele * 0.6 + (phase_amp - 1.0) * 0.2).clamp(0.0, 1.0);
        }
        EnemyKind::CapacitorTower => {
            // Stationary anchored substation pylon: high-frequency electric coil hum
            // micro-vibration proportional to beat_pulse.
            let hum_amp = (pulse * 1.4 + tele * 0.9).clamp(0.0, 2.2);
            let hum_x = (t * 62.0).sin() * hum_amp;
            let hum_y = (t * 74.0).cos() * (hum_amp * 0.35);
            offset = Vec2::new(hum_x, hum_y);
            squash_scale = Vec2::new(
                1.0 + pulse * 0.03 + tele * 0.05,
                1.0 - pulse * 0.02 + tele * 0.06,
            );
            ring_pulse = (pulse * 0.9 + tele * 0.4).clamp(0.0, 1.0);
            shield_pulse = (pulse * 0.75 + tele * 0.25).clamp(0.0, 1.0);
        }
    }

    if staggered {
        let wobble = (t * 14.0).sin() * 0.12;
        tilt_rad += wobble;
        squash_scale *= Vec2::new(1.06, 0.94);
    }

    if hit_flash {
        let snap = if tick.is_multiple_of(2) { 1.8 } else { -1.8 };
        offset.x += snap;
        squash_scale *= Vec2::new(1.10, 0.90);
    }

    EnemyRigPose {
        offset,
        squash_scale,
        tilt_rad,
        telegraph_charge: tele,
        louver_open,
        ring_pulse,
        prism_bob,
        shield_pulse,
        glitch_jitter,
        hit_stop_active: hit_flash,
    }
}
