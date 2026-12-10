//! 4-Bar (64-step) Berlin Drum Machine schema, headroom budget math, and starter beat presets.

use serde::{Deserialize, Serialize};

/// Number of bars in a Drum Machine pattern.
pub const BEAT_BARS: usize = 4;
/// Number of 16th-note steps per bar.
pub const STEPS_PER_BAR: usize = 16;
/// Total 16th-note steps in a 4-bar Drum Machine pattern (`4 × 16 = 64`).
pub const BEAT_TOTAL_STEPS: usize = BEAT_BARS * STEPS_PER_BAR;

/// Normalization ceiling (in weight points) representing 100% Drum Machine headroom.
const HEADROOM_NORMALIZATION_PTS: f32 = 160.0;

/// Unlockable Act I Drum Machine voices in exact progression order.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrumInstrument {
    // Starters (unlocked from Stage 1)
    Kick,
    Snare,
    ClosedHat,
    OpenHat,
    // Act I Unlocks (Stages 1..=7 rewards)
    Rimshot,
    Cowbell808,
    Clap909,
    RideCymbal,
    CrashCymbal,
    MetallicClank,
    SubTom808,
}

impl DrumInstrument {
    /// All 11 Act I Drum Machine instruments in canonical unlock order.
    pub const ALL: [DrumInstrument; 11] = [
        Self::Kick,
        Self::Snare,
        Self::ClosedHat,
        Self::OpenHat,
        Self::Rimshot,
        Self::Cowbell808,
        Self::Clap909,
        Self::RideCymbal,
        Self::CrashCymbal,
        Self::MetallicClank,
        Self::SubTom808,
    ];

    /// Zero-based lane index (`0..=10`).
    #[inline]
    pub const fn index(&self) -> usize {
        match self {
            Self::Kick => 0,
            Self::Snare => 1,
            Self::ClosedHat => 2,
            Self::OpenHat => 3,
            Self::Rimshot => 4,
            Self::Cowbell808 => 5,
            Self::Clap909 => 6,
            Self::RideCymbal => 7,
            Self::CrashCymbal => 8,
            Self::MetallicClank => 9,
            Self::SubTom808 => 10,
        }
    }

    /// Converts a zero-based lane index (`0..=10`) back to `DrumInstrument`.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Kick),
            1 => Some(Self::Snare),
            2 => Some(Self::ClosedHat),
            3 => Some(Self::OpenHat),
            4 => Some(Self::Rimshot),
            5 => Some(Self::Cowbell808),
            6 => Some(Self::Clap909),
            7 => Some(Self::RideCymbal),
            8 => Some(Self::CrashCymbal),
            9 => Some(Self::MetallicClank),
            10 => Some(Self::SubTom808),
            _ => None,
        }
    }

    /// Full hardware display name for Studio Workbench drum lanes and unlock popups.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Kick => "Berlin 909 Kick",
            Self::Snare => "Analog Snare",
            Self::ClosedHat => "Closed Hi-Hat",
            Self::OpenHat => "Open Hi-Hat",
            Self::Rimshot => "Rimshot",
            Self::Cowbell808 => "808 Cowbell",
            Self::Clap909 => "909 Clap",
            Self::RideCymbal => "Ride Cymbal",
            Self::CrashCymbal => "Crash Cymbal",
            Self::MetallicClank => "Metallic Clank",
            Self::SubTom808 => "Sub-808 Tom",
        }
    }

    /// Compact 3-4 character sequencer lane label.
    pub const fn short_label(&self) -> &'static str {
        match self {
            Self::Kick => "KICK",
            Self::Snare => "SNR",
            Self::ClosedHat => "CHH",
            Self::OpenHat => "OHH",
            Self::Rimshot => "RIM",
            Self::Cowbell808 => "COW",
            Self::Clap909 => "CLP",
            Self::RideCymbal => "RID",
            Self::CrashCymbal => "CRS",
            Self::MetallicClank => "CLNK",
            Self::SubTom808 => "TOM",
        }
    }

    /// Per-step mix headroom cost used to compute the 4-bar Locked Groove budget.
    pub const fn headroom_weight(&self) -> u16 {
        match self {
            Self::ClosedHat => 1,
            Self::OpenHat | Self::RideCymbal => 2,
            Self::Kick
            | Self::Snare
            | Self::Rimshot
            | Self::Cowbell808
            | Self::Clap909
            | Self::MetallicClank
            | Self::SubTom808 => 3,
            Self::CrashCymbal => 8,
        }
    }

    /// Concise description of the deterministic combat modifier driven by this drum hit.
    pub const fn gameplay_effect_desc(&self) -> &'static str {
        match self {
            Self::Kick => "On-beat Power Window (+40% dmg, -30% Voice Heat)",
            Self::Snare => "+60% Poise & 2x Parry Heat Vent + enemy telegraph cue",
            Self::ClosedHat => "Boosts move speed & Tempo Dash recharge",
            Self::OpenHat => "Passively vents Voice Heat on off-beat sustain",
            Self::Rimshot => "Lowers enemy Noise-Gate thresholds (-25%)",
            Self::Cowbell808 => "Doubles Crowd Resonance gain per beat",
            Self::Clap909 => "Widens Snare Poise & Parry deflect arc",
            Self::RideCymbal => "Extends Pad dome sustain & projectile velocity",
            Self::CrashCymbal => "Triggers bar-start projectile-clearing EMP ring",
            Self::MetallicClank => "Armor-shred shockwave & -25% Noise-Gate threshold",
            Self::SubTom808 => "Adds low-end poise tremors on struck targets",
        }
    }

    /// Returns `true` for the four starter voices unlocked at the start of Act I.
    pub const fn is_starter(&self) -> bool {
        matches!(
            self,
            Self::Kick | Self::Snare | Self::ClosedHat | Self::OpenHat
        )
    }

    /// Art Bible hex color token for this lane's step LEDs and combat telemetry rings.
    pub const fn color_hex(&self) -> &'static str {
        match self {
            Self::Kick => "#FF9E2C",
            Self::Snare => "#FF2A85",
            Self::ClosedHat => "#00F5D4",
            Self::OpenHat => "#4BE8C6",
            Self::Rimshot => "#FFE066",
            Self::Cowbell808 => "#FF6B35",
            Self::Clap909 => "#FF4FA3",
            Self::RideCymbal => "#66D9FF",
            Self::CrashCymbal => "#FFFFFF",
            Self::MetallicClank => "#B8C4D9",
            Self::SubTom808 => "#A855F7",
        }
    }
}

/// Mix density classification governing Beat-to-Gameplay modifier scaling.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeatGrooveTier {
    /// `< 25%` headroom — sparse dead air weakens rhythmic combat buffs.
    DeadAir,
    /// `25%..=90%` (sweet spot `35%..=85%`) — full deterministic Beat-to-Gameplay power.
    LockedGroove,
    /// `> 90%` headroom — overstuffed mix clipping degrades all drum modifiers.
    ClippingMix,
}

impl BeatGrooveTier {
    /// Multiplier applied to drum-driven combat buffs.
    pub const fn modifier_scale(&self) -> f32 {
        match self {
            Self::DeadAir => 0.55,
            Self::LockedGroove => 1.0,
            Self::ClippingMix => 0.40,
        }
    }

    /// Human-readable status badge shown in the Studio Drum Machine headroom meter.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::DeadAir => "DEAD AIR",
            Self::LockedGroove => "LOCKED GROOVE",
            Self::ClippingMix => "CLIPPING MIX",
        }
    }
}

/// Per-step velocity tier for the Bitwig/Ableton-style 4-Bar Drum Machine.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepVelocity {
    Off,
    Ghost,
    Normal,
    Accent,
}

/// 4-Bar × 16-Step (`64`-step) Drum Machine pattern stored as bitpacked `u64` lanes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct BeatPattern {
    pub name: String,
    /// Bit `step` (`0..64`) is set iff `DrumInstrument` triggers on that 16th-note step.
    pub lanes: [u64; 11],
    /// Bit `step` (`0..64`) is set when the step carries a 130% velocity Accent (`1.22`).
    #[serde(default)]
    pub accent_lanes: [u64; 11],
    /// Bit `step` (`0..64`) is set when the step carries a 45% velocity Ghost note (`0.45`).
    #[serde(default)]
    pub ghost_lanes: [u64; 11],
    /// Per-instrument DAW Mute state (`true` silences the lane).
    #[serde(default)]
    pub muted: [bool; 11],
    /// Per-instrument DAW Solo state (when any lane is soloed, only soloed non-muted lanes play).
    #[serde(default)]
    pub soloed: [bool; 11],
}

impl Default for BeatPattern {
    fn default() -> Self {
        Self::starter_berlin_4x4()
    }
}

impl BeatPattern {
    /// Creates an empty 64-step pattern with the given title.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            lanes: [0u64; 11],
            accent_lanes: [0u64; 11],
            ghost_lanes: [0u64; 11],
            muted: [false; 11],
            soloed: [false; 11],
        }
    }

    /// Returns `true` if `inst` is active on `step` (`0..64`).
    #[inline]
    pub fn get(&self, inst: DrumInstrument, step: usize) -> bool {
        if step >= BEAT_TOTAL_STEPS {
            return false;
        }
        ((self.lanes[inst.index()] >> step) & 1) != 0
    }

    /// Sets or clears `inst` on `step` (`0..64`). Clearing also clears accent/ghost bits.
    #[inline]
    pub fn set(&mut self, inst: DrumInstrument, step: usize, on: bool) {
        if step >= BEAT_TOTAL_STEPS {
            return;
        }
        let idx = inst.index();
        let bit = 1u64 << step;
        if on {
            self.lanes[idx] |= bit;
        } else {
            self.lanes[idx] &= !bit;
            self.accent_lanes[idx] &= !bit;
            self.ghost_lanes[idx] &= !bit;
        }
    }

    /// Toggles `inst` on `step` (`0..64`).
    #[inline]
    pub fn toggle(&mut self, inst: DrumInstrument, step: usize) {
        let next = !self.get(inst, step);
        self.set(inst, step, next);
    }

    /// Returns the `StepVelocity` tier for `inst` on `step` (`0..64`).
    #[inline]
    pub fn get_velocity(&self, inst: DrumInstrument, step: usize) -> StepVelocity {
        if step >= BEAT_TOTAL_STEPS || !self.get(inst, step) {
            return StepVelocity::Off;
        }
        let idx = inst.index();
        if ((self.accent_lanes[idx] >> step) & 1) != 0 {
            StepVelocity::Accent
        } else if ((self.ghost_lanes[idx] >> step) & 1) != 0 {
            StepVelocity::Ghost
        } else {
            StepVelocity::Normal
        }
    }

    /// Assigns the exact `StepVelocity` tier for `inst` on `step` (`0..64`).
    #[inline]
    pub fn set_velocity(&mut self, inst: DrumInstrument, step: usize, vel: StepVelocity) {
        if step >= BEAT_TOTAL_STEPS {
            return;
        }
        let idx = inst.index();
        let bit = 1u64 << step;
        match vel {
            StepVelocity::Off => {
                self.lanes[idx] &= !bit;
                self.accent_lanes[idx] &= !bit;
                self.ghost_lanes[idx] &= !bit;
            }
            StepVelocity::Ghost => {
                self.lanes[idx] |= bit;
                self.accent_lanes[idx] &= !bit;
                self.ghost_lanes[idx] |= bit;
            }
            StepVelocity::Normal => {
                self.lanes[idx] |= bit;
                self.accent_lanes[idx] &= !bit;
                self.ghost_lanes[idx] &= !bit;
            }
            StepVelocity::Accent => {
                self.lanes[idx] |= bit;
                self.accent_lanes[idx] |= bit;
                self.ghost_lanes[idx] &= !bit;
            }
        }
    }

    /// Cycles step velocity: `Off -> Normal -> Accent -> Ghost -> Off`.
    #[inline]
    pub fn cycle_velocity(&mut self, inst: DrumInstrument, step: usize) {
        let next = match self.get_velocity(inst, step) {
            StepVelocity::Off => StepVelocity::Normal,
            StepVelocity::Normal => StepVelocity::Accent,
            StepVelocity::Accent => StepVelocity::Ghost,
            StepVelocity::Ghost => StepVelocity::Off,
        };
        self.set_velocity(inst, step, next);
    }

    /// Returns `true` if `inst` is audible under current Mute / Solo state.
    /// When any lane is `soloed`, only soloed non-muted lanes play; otherwise any non-muted lane plays.
    #[inline]
    pub fn is_lane_audible(&self, inst: DrumInstrument) -> bool {
        let idx = inst.index();
        if self.muted[idx] {
            return false;
        }
        if self.soloed.iter().any(|&s| s) {
            self.soloed[idx]
        } else {
            true
        }
    }

    /// Returns effective trigger velocity (`None` if Off or inaudible, `Some(0.45)` Ghost,
    /// `Some(0.92)` Normal, `Some(1.22)` Accent).
    #[inline]
    pub fn effective_velocity(&self, inst: DrumInstrument, step: usize) -> Option<f32> {
        if !self.is_lane_audible(inst) {
            return None;
        }
        match self.get_velocity(inst, step) {
            StepVelocity::Off => None,
            StepVelocity::Ghost => Some(0.45),
            StepVelocity::Normal => Some(0.92),
            StepVelocity::Accent => Some(1.22),
        }
    }

    /// Copies all 11 drum lanes (including accents & ghosts) from `from_bar` (`0..4`) into `to_bar` (`0..4`).
    pub fn copy_bar(&mut self, from_bar: usize, to_bar: usize) {
        if from_bar >= BEAT_BARS || to_bar >= BEAT_BARS || from_bar == to_bar {
            return;
        }
        let src_shift = from_bar * STEPS_PER_BAR;
        let dst_shift = to_bar * STEPS_PER_BAR;
        let bar_mask = 0xFFFF_u64;

        for bank in [&mut self.lanes, &mut self.accent_lanes, &mut self.ghost_lanes] {
            for lane in bank {
                let slice = (*lane >> src_shift) & bar_mask;
                *lane = (*lane & !(bar_mask << dst_shift)) | (slice << dst_shift);
            }
        }
    }

    /// Copies `from_bar` (`0..4`) across all 4 bars of the pattern.
    pub fn copy_bar_to_all(&mut self, from_bar: usize) {
        if from_bar >= BEAT_BARS {
            return;
        }
        for bar in 0..BEAT_BARS {
            if bar != from_bar {
                self.copy_bar(from_bar, bar);
            }
        }
    }

    /// Clears every step (including accents & ghosts) on every drum lane.
    pub fn clear_all(&mut self) {
        self.lanes.fill(0);
        self.accent_lanes.fill(0);
        self.ghost_lanes.fill(0);
    }

    /// Clears every step (including accents & ghosts) on a single drum lane.
    pub fn clear_lane(&mut self, inst: DrumInstrument) {
        let idx = inst.index();
        self.lanes[idx] = 0;
        self.accent_lanes[idx] = 0;
        self.ghost_lanes[idx] = 0;
    }

    /// Sums weighted hits across all 64 steps and 11 instruments.
    pub fn total_weight(&self) -> u32 {
        let mut total = 0u32;
        for inst in DrumInstrument::ALL {
            let hits = self.lanes[inst.index()].count_ones();
            total += hits * u32::from(inst.headroom_weight());
        }
        total
    }

    /// Returns normalized mix headroom percentage (`160` weight points = `100.0%`).
    pub fn headroom_percent(&self) -> f32 {
        (self.total_weight() as f32 / HEADROOM_NORMALIZATION_PTS) * 100.0
    }

    /// Evaluates whether the current pattern sits in Dead Air, Locked Groove, or Clipping Mix.
    pub fn groove_tier(&self) -> BeatGrooveTier {
        let pct = self.headroom_percent();
        if pct < 25.0 {
            BeatGrooveTier::DeadAir
        } else if pct > 90.0 {
            BeatGrooveTier::ClippingMix
        } else {
            BeatGrooveTier::LockedGroove
        }
    }

    /// Classic Neukölln 4-on-the-floor Berlin techno groove (starter preset 1).
    pub fn starter_berlin_4x4() -> Self {
        let mut pat = Self::new("Berlin 4x4 Techno");
        for bar in 0..BEAT_BARS {
            let base = bar * STEPS_PER_BAR;
            // 4-on-the-floor Kick
            for beat in [0, 4, 8, 12] {
                pat.set(DrumInstrument::Kick, base + beat, true);
            }
            // Backbeat Snare on beats 2 and 4
            for beat in [4, 12] {
                pat.set(DrumInstrument::Snare, base + beat, true);
            }
            // 8th-note Closed Hats with Open Hat on off-beats 6 & 14
            for step in [0, 2, 4, 8, 10, 12] {
                pat.set(DrumInstrument::ClosedHat, base + step, true);
            }
            for step in [6, 14] {
                pat.set(DrumInstrument::OpenHat, base + step, true);
            }
        }
        // Subtle Bar 4 turnaround kick + snare pickup
        pat.set(DrumInstrument::Kick, 3 * STEPS_PER_BAR + 14, true);
        pat
    }

    /// Syncopated Berlin electro-break pattern (starter preset 2).
    pub fn starter_electro_syncopated() -> Self {
        let mut pat = Self::new("Späti Electro Break");
        for bar in 0..BEAT_BARS {
            let base = bar * STEPS_PER_BAR;
            // Classic electro kick syncopation
            for step in [0, 3, 6, 10, 12] {
                pat.set(DrumInstrument::Kick, base + step, true);
            }
            // Snare on 2 and 4
            for step in [4, 12] {
                pat.set(DrumInstrument::Snare, base + step, true);
            }
            // Crisp closed hat pulse
            for step in [0, 2, 4, 6, 8, 10, 12, 14] {
                pat.set(DrumInstrument::ClosedHat, base + step, true);
            }
        }
        // Open hat turnaround at the end of Bars 2 and 4
        pat.set(DrumInstrument::OpenHat, STEPS_PER_BAR + 14, true);
        pat.set(DrumInstrument::OpenHat, 3 * STEPS_PER_BAR + 14, true);
        pat
    }

    /// Driving industrial warehouse pattern (starter preset 3).
    pub fn starter_industrial_drive() -> Self {
        let mut pat = Self::new("Substation Industrial");
        for bar in 0..BEAT_BARS {
            let base = bar * STEPS_PER_BAR;
            for beat in [0, 4, 8, 12] {
                pat.set(DrumInstrument::Kick, base + beat, true);
            }
            // Ghost snare + hard backbeat
            for step in [4, 12, 15] {
                pat.set(DrumInstrument::Snare, base + step, true);
            }
            // Offbeat open hats (warehouse pump)
            for step in [2, 6, 10, 14] {
                pat.set(DrumInstrument::OpenHat, base + step, true);
            }
            // Downbeat closed hat tick
            for step in [0, 4, 8, 12] {
                pat.set(DrumInstrument::ClosedHat, base + step, true);
            }
        }
        pat
    }
}
