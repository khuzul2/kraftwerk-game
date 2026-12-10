//! Deterministic 120 Hz Master BPM Clock, Beat Windows, and Half-Time Drop transport.

use game_data::SlotType;

/// Fixed simulation frequency in Hz (8.333 ms per tick).
pub const SIM_HZ: f32 = 120.0;
/// Fixed simulation timestep in seconds (`f32`).
pub const SIM_DT: f32 = 1.0 / 120.0;
/// Fixed simulation timestep in seconds (`f64`) for drift-free phase accumulation.
pub const SIM_DT_F64: f64 = 1.0 / 120.0;

/// Timing accuracy grade for a player action relative to a slot's musical sweet spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeatQuality {
    Perfect,
    Good,
    OffBeat,
}

impl BeatQuality {
    /// On-Beat Resonance damage multiplier (up to 1.5x per GDD).
    pub fn damage_mult(&self) -> f32 {
        match self {
            Self::Perfect => 1.5,
            Self::Good => 1.2,
            Self::OffBeat => 1.0,
        }
    }

    /// Fractional Voice Heat relief granted on rhythmic hits (up to 40%).
    pub fn heat_relief(&self) -> f32 {
        match self {
            Self::Perfect => 0.40,
            Self::Good => 0.20,
            Self::OffBeat => 0.0,
        }
    }

    /// Whether the action landed inside a rhythmic sweet spot.
    pub fn is_on_beat(&self) -> bool {
        !matches!(self, Self::OffBeat)
    }
}

/// Deterministic musical transport advancing at 120 Hz.
#[derive(Debug, Clone)]
pub struct MasterClock {
    pub tick: u64,
    pub bpm: f32,
    pub beat_phase: f64,
    pub sixteenth_index: u64,
    pub bar_index: u64,
    pub beat_pulse: f32,
    pub half_time_remaining: f32,
    pub just_crossed_sixteenth: bool,
    pub just_crossed_beat: bool,
}

fn sanitize_bpm(bpm: f32) -> f32 {
    if bpm.is_finite() {
        bpm.clamp(40.0, 240.0)
    } else {
        124.0
    }
}

impl MasterClock {
    /// Creates a new transport initialized at tick 0 with the given BPM.
    pub fn new(bpm: f32) -> Self {
        Self {
            tick: 0,
            bpm: sanitize_bpm(bpm),
            beat_phase: 0.0,
            sixteenth_index: 0,
            bar_index: 0,
            beat_pulse: 1.0,
            half_time_remaining: 0.0,
            just_crossed_sixteenth: false,
            just_crossed_beat: false,
        }
    }

    /// Updates the master BPM without resetting phase continuity.
    pub fn set_bpm(&mut self, bpm: f32) {
        self.bpm = sanitize_bpm(bpm);
    }

    /// Current quarter-note beat index within the 4/4 bar (`0..=3`).
    pub fn beat_in_bar(&self) -> u8 {
        ((self.sixteenth_index / 4) % 4) as u8
    }

    /// True while Half-Time Drop Overload is active.
    pub fn is_half_time(&self) -> bool {
        self.half_time_remaining > 0.0
    }

    /// Activates Half-Time Drop for `duration_secs` seconds.
    pub fn trigger_half_time(&mut self, duration_secs: f32) {
        self.half_time_remaining = duration_secs.max(0.0);
    }

    /// Advances the clock by one deterministic 120 Hz tick.
    pub fn step(&mut self) {
        self.tick += 1;

        let prev_phase = self.beat_phase;
        let prev_quarter_sixteenth = (prev_phase * 4.0).floor() as u64;

        let phase_delta = (self.bpm as f64 / 60.0) * SIM_DT_F64;
        let new_phase_unwrapped = prev_phase + phase_delta;
        let crossed_beat = new_phase_unwrapped >= 1.0;

        self.beat_phase = if crossed_beat {
            new_phase_unwrapped - 1.0
        } else {
            new_phase_unwrapped
        };

        let new_quarter_sixteenth = (self.beat_phase * 4.0).floor() as u64;
        let crossed_sixteenth = crossed_beat || (new_quarter_sixteenth != prev_quarter_sixteenth);

        if crossed_sixteenth {
            self.sixteenth_index += 1;
            self.bar_index = self.sixteenth_index / 16;
        }

        self.just_crossed_beat = crossed_beat;
        self.just_crossed_sixteenth = crossed_sixteenth;

        if crossed_beat {
            self.beat_pulse = 1.0;
        } else {
            self.beat_pulse = (self.beat_pulse - SIM_DT * 4.5).max(0.0);
        }

        if self.half_time_remaining > 0.0 {
            self.half_time_remaining = (self.half_time_remaining - SIM_DT).max(0.0);
        }
    }

    /// Evaluates how close the current phase is to the rhythmic sweet spot for `slot`.
    pub fn evaluate_slot_timing(&self, slot: SlotType) -> BeatQuality {
        let dist_to_beat = self.beat_phase.min(1.0 - self.beat_phase) as f32;
        let eighth_phase = (self.beat_phase * 2.0).fract();
        let dist_to_eighth = eighth_phase.min(1.0 - eighth_phase) as f32;
        let half_bar_beat = (self.beat_in_bar() % 2) as f64 + self.beat_phase;
        let dist_to_half_bar = half_bar_beat.min(2.0 - half_bar_beat) as f32;

        match slot {
            // Slot 1: Quarter-note downbeats
            SlotType::SubBass => {
                if dist_to_beat <= 0.16 {
                    BeatQuality::Perfect
                } else if dist_to_beat <= 0.30 {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            // Slot 2: Eighth-note grooves & off-beats
            SlotType::LeadArp => {
                if dist_to_eighth <= 0.18 {
                    BeatQuality::Perfect
                } else if dist_to_eighth <= 0.34 {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            // Slot 3: Half-bar / bar sustained swells
            SlotType::PadTexture => {
                if dist_to_half_bar <= 0.28 {
                    BeatQuality::Perfect
                } else if dist_to_half_bar <= 0.50 {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            // Slot 4: Eighth-note / enemy-telegraph precision windows
            SlotType::PercTrigger => {
                if dist_to_eighth <= 0.22 {
                    BeatQuality::Perfect
                } else if dist_to_eighth <= 0.38 {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
        }
    }
}
