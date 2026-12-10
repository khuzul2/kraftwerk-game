//! Deterministic 4-Bar (64-step) Drum Machine Beat-to-Gameplay Engine.

use game_data::{BeatGrooveTier, BeatPattern, DrumInstrument, BEAT_TOTAL_STEPS};

use crate::audio_cmd::AudioCommand;

/// Live deterministic battlefield modifiers driven by the player's 64-step Drum Machine pattern
/// and scaled by `BeatGrooveTier::modifier_scale()`.
#[derive(Debug, Clone, PartialEq)]
pub struct BeatModifiers {
    pub current_step_64: u8,
    pub headroom_pct: f32,
    pub groove_tier: BeatGrooveTier,
    /// On-Beat Power Window (`+40%` damage, `-30%` Voice Heat).
    pub kick_window_ticks: u16,
    /// Snare precision window (`+60%` poise damage, `2x` Slot 4 Parry heat vent).
    pub snare_window_ticks: u16,
    /// 808 Cowbell resonance window (`2x` Crowd Resonance + mini-crit).
    pub cowbell_window_ticks: u16,
    /// Closed Hi-Hat cadence movement & Dash recharge bonus (`0.0..=0.18`).
    pub hat_speed_bonus: f32,
    /// Ride Cymbal velocity bonus (`0.0..=0.15`) + extends active `PadField` duration.
    pub ride_velocity_bonus: f32,
    /// Enemy Glitch aggro multiplier (elevated on over-dense hats or `ClippingMix`).
    pub glitch_aggro_mult: f32,
    /// Rimshot / Metallic Clank Noise-Gate shred window (`-25%` Noise-Gate threshold).
    pub rim_window_ticks: u16,
    /// 909 Clap wider Snare/Parry arc window.
    pub clap_window_ticks: u16,
    /// Sub-808 Tom poise tremor window.
    pub tom_window_ticks: u16,
    /// Per-instrument trigger LEDs for HUD & Studio Beat Sequencer rendering.
    pub last_fired_drums: [bool; 11],
}

impl Default for BeatModifiers {
    fn default() -> Self {
        Self {
            current_step_64: 0,
            headroom_pct: 0.0,
            groove_tier: BeatGrooveTier::LockedGroove,
            kick_window_ticks: 0,
            snare_window_ticks: 0,
            cowbell_window_ticks: 0,
            hat_speed_bonus: 0.0,
            ride_velocity_bonus: 0.0,
            glitch_aggro_mult: 1.0,
            rim_window_ticks: 0,
            clap_window_ticks: 0,
            tom_window_ticks: 0,
            last_fired_drums: [false; 11],
        }
    }
}

/// Instantaneous pulse events emitted on a 16th-note step for combat juice and VFX.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BeatPulseEvents {
    pub kick_ring: bool,
    pub snare_flash: bool,
    pub open_hat_cool: f32,
    pub cowbell_spark: bool,
    pub crash_emp_clear: bool,
    pub rim_gate_shred: bool,
    pub tom_tremor: bool,
}

/// Deterministic 64-step Drum Machine playback & combat modifier engine.
#[derive(Debug, Clone, Default)]
pub struct BeatEngine {
    pub modifiers: BeatModifiers,
}

impl BeatEngine {
    /// Creates a new `BeatEngine` with zeroed window timers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Decrements active beat-window timers by one 120 Hz simulation tick.
    pub fn tick_decay(&mut self) {
        self.modifiers.kick_window_ticks = self.modifiers.kick_window_ticks.saturating_sub(1);
        self.modifiers.snare_window_ticks = self.modifiers.snare_window_ticks.saturating_sub(1);
        self.modifiers.cowbell_window_ticks = self.modifiers.cowbell_window_ticks.saturating_sub(1);
        self.modifiers.rim_window_ticks = self.modifiers.rim_window_ticks.saturating_sub(1);
        self.modifiers.clap_window_ticks = self.modifiers.clap_window_ticks.saturating_sub(1);
        self.modifiers.tom_window_ticks = self.modifiers.tom_window_ticks.saturating_sub(1);
    }

    /// Synchronizes headroom, groove tier, and cadence bonuses immediately (e.g. after Studio edits).
    pub fn sync_mix_metrics(&mut self, pattern: &BeatPattern, unlocked_drums: &[DrumInstrument]) {
        let headroom_pct = pattern.headroom_percent();
        let groove_tier = pattern.groove_tier();
        let scale = groove_tier.modifier_scale();

        self.modifiers.headroom_pct = headroom_pct;
        self.modifiers.groove_tier = groove_tier;

        let chh_hits = if unlocked_drums.contains(&DrumInstrument::ClosedHat)
            && pattern.is_lane_audible(DrumInstrument::ClosedHat)
        {
            pattern.lanes[DrumInstrument::ClosedHat.index()].count_ones()
        } else {
            0
        };
        self.modifiers.hat_speed_bonus = if chh_hits > 0 {
            let cadence = (0.45 + 0.55 * (chh_hits as f32 / 16.0).min(1.0)).clamp(0.0, 1.0);
            (0.18 * cadence * scale).clamp(0.0, 0.18)
        } else {
            0.0
        };

        let ride_hits = if unlocked_drums.contains(&DrumInstrument::RideCymbal)
            && pattern.is_lane_audible(DrumInstrument::RideCymbal)
        {
            pattern.lanes[DrumInstrument::RideCymbal.index()].count_ones()
        } else {
            0
        };
        self.modifiers.ride_velocity_bonus = if ride_hits > 0 {
            let cadence = (0.50 + 0.50 * (ride_hits as f32 / 8.0).min(1.0)).clamp(0.0, 1.0);
            (0.15 * cadence * scale).clamp(0.0, 0.15)
        } else {
            0.0
        };

        let mut aggro = 1.0f32;
        if groove_tier == BeatGrooveTier::ClippingMix {
            aggro += 0.25;
        }
        if chh_hits > 32 {
            aggro += 0.15;
        }
        self.modifiers.glitch_aggro_mult = aggro;
    }

    /// Evaluates step `step_64` (`0..64`) on `pattern`, emitting drum audio commands for unlocked
    /// instruments and updating `BeatModifiers` + `BeatPulseEvents`.
    pub fn step_on_sixteenth(
        &mut self,
        pattern: &BeatPattern,
        step_64: u8,
        unlocked_drums: &[DrumInstrument],
        is_half_time: bool,
        is_studio_preview: bool,
    ) -> (Vec<AudioCommand>, BeatPulseEvents) {
        let step = (step_64 as usize) % BEAT_TOTAL_STEPS;
        self.modifiers.current_step_64 = step as u8;
        self.modifiers.last_fired_drums = [false; 11];
        self.sync_mix_metrics(pattern, unlocked_drums);

        let scale = self.modifiers.groove_tier.modifier_scale();
        let mut cmds = Vec::new();
        let mut pulses = BeatPulseEvents::default();

        for inst in DrumInstrument::ALL {
            if !unlocked_drums.contains(&inst) {
                continue;
            }
            let Some(step_vel) = pattern.effective_velocity(inst, step) else {
                continue;
            };

            // During Half-Time Drop, odd 16th steps cut non-essential hats/percussion while
            // kicks and snares lock heavy!
            if is_half_time
                && !step.is_multiple_of(2)
                && !matches!(inst, DrumInstrument::Kick | DrumInstrument::Snare)
            {
                continue;
            }

            self.modifiers.last_fired_drums[inst.index()] = true;

            let velocity = if is_half_time
                && matches!(inst, DrumInstrument::Kick | DrumInstrument::Snare)
            {
                step_vel.max(1.0)
            } else {
                step_vel
            };

            cmds.push(AudioCommand::TriggerDrum {
                instrument: inst,
                velocity,
            });

            match inst {
                DrumInstrument::Kick => {
                    let ticks = (20.0 * scale).round().max(1.0) as u16;
                    self.modifiers.kick_window_ticks =
                        self.modifiers.kick_window_ticks.max(ticks);
                    pulses.kick_ring = true;
                }
                DrumInstrument::Snare => {
                    let ticks = (22.0 * scale).round().max(1.0) as u16;
                    self.modifiers.snare_window_ticks =
                        self.modifiers.snare_window_ticks.max(ticks);
                    pulses.snare_flash = true;
                }
                DrumInstrument::ClosedHat => {
                    // ClosedHat cadence already reflected in `hat_speed_bonus`; reinforce on hit.
                    let min_bonus = (0.09 * scale).clamp(0.0, 0.18);
                    self.modifiers.hat_speed_bonus =
                        self.modifiers.hat_speed_bonus.max(min_bonus);
                }
                DrumInstrument::OpenHat => {
                    pulses.open_hat_cool += 2.8 * scale;
                }
                DrumInstrument::Rimshot => {
                    let ticks = (24.0 * scale).round().max(1.0) as u16;
                    self.modifiers.rim_window_ticks = self.modifiers.rim_window_ticks.max(ticks);
                    pulses.rim_gate_shred = true;
                }
                DrumInstrument::Cowbell808 => {
                    let ticks = (22.0 * scale).round().max(1.0) as u16;
                    self.modifiers.cowbell_window_ticks =
                        self.modifiers.cowbell_window_ticks.max(ticks);
                    pulses.cowbell_spark = true;
                }
                DrumInstrument::Clap909 => {
                    let ticks = (26.0 * scale).round().max(1.0) as u16;
                    self.modifiers.snare_window_ticks =
                        self.modifiers.snare_window_ticks.max(ticks);
                    self.modifiers.clap_window_ticks =
                        self.modifiers.clap_window_ticks.max(ticks);
                    pulses.snare_flash = true;
                }
                DrumInstrument::RideCymbal => {
                    let min_ride = (0.10 * scale).clamp(0.0, 0.15);
                    self.modifiers.ride_velocity_bonus =
                        self.modifiers.ride_velocity_bonus.max(min_ride);
                }
                DrumInstrument::CrashCymbal => {
                    if !is_studio_preview {
                        pulses.crash_emp_clear = true;
                    }
                }
                DrumInstrument::MetallicClank => {
                    let ticks = (24.0 * scale).round().max(1.0) as u16;
                    self.modifiers.rim_window_ticks = self.modifiers.rim_window_ticks.max(ticks);
                    pulses.rim_gate_shred = true;
                }
                DrumInstrument::SubTom808 => {
                    let ticks = (20.0 * scale).round().max(1.0) as u16;
                    self.modifiers.tom_window_ticks = self.modifiers.tom_window_ticks.max(ticks);
                    pulses.tom_tremor = true;
                }
            }
        }

        (cmds, pulses)
    }
}
