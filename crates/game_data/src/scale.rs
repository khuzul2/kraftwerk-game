//! Dark Scale Architecture and musical quantization utilities.

use serde::{Deserialize, Serialize};

/// Canonical Dark Scales used across KRAFTWERK's Berlin districts and boss encounters.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DarkScale {
    /// `[0, 2, 3, 7, 8]` — Melancholic Japanese pentatonic (Act I Neukölln & Späti Streets).
    Hirajoshi,
    /// `[0, 2, 3, 5, 7, 8, 10]` — Natural minor (Act I Transformer Yard).
    Aeolian,
    /// `[0, 3, 5, 7, 10]` — Minor pentatonic (Act II Mauerpark).
    MinorPentatonic,
    /// `[0, 2, 3, 5, 7, 9, 10]` — Dorian acid-funk mode (Act II Kreuzberg DIY).
    Dorian,
    /// `[0, 1, 3, 5, 7, 8, 10]` — Phrygian half-step grind (Act I Boss & Act III).
    Phrygian,
    /// `[0, 1, 4, 5, 7, 8, 10]` — Phrygian Dominant bunker authority (Act III/V).
    PhrygianDominant,
    /// `[0, 1, 3, 5, 6, 8, 10]` — Locrian tritone dread (Act IV hazards).
    Locrian,
    /// `[0, 1, 5, 7, 10]` — Japanese In Sen pentatonic (Act IV Kira duel).
    InSen,
    /// `[0, 2, 3, 5, 7, 8, 11]` — Harmonic minor tension (Act V Finale).
    HarmonicMinor,
}

impl DarkScale {
    /// Semitone offsets from the root note for each scale degree.
    pub fn intervals(&self) -> &'static [i32] {
        match self {
            Self::Hirajoshi => &[0, 2, 3, 7, 8],
            Self::Aeolian => &[0, 2, 3, 5, 7, 8, 10],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::PhrygianDominant => &[0, 1, 4, 5, 7, 8, 10],
            Self::Locrian => &[0, 1, 3, 5, 6, 8, 10],
            Self::InSen => &[0, 1, 5, 7, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
        }
    }

    /// Human-readable display name for UI and telemetry.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hirajoshi => "Hirajoshi",
            Self::Aeolian => "Aeolian",
            Self::MinorPentatonic => "Minor Pentatonic",
            Self::Dorian => "Dorian",
            Self::Phrygian => "Phrygian",
            Self::PhrygianDominant => "Phrygian Dominant",
            Self::Locrian => "Locrian",
            Self::InSen => "In Sen",
            Self::HarmonicMinor => "Harmonic Minor",
        }
    }

    /// Quantizes an arbitrary signed scale degree and octave offset to a MIDI note clamped to `24..=108`.
    pub fn quantize_degree(&self, root_midi: u8, degree: i32, octave_offset: i8) -> u8 {
        let intervals = self.intervals();
        let len = intervals.len() as i32;
        let oct_shift = degree.div_euclid(len);
        let idx = degree.rem_euclid(len) as usize;
        let midi = root_midi as i32 + (octave_offset as i32 + oct_shift) * 12 + intervals[idx];
        midi.clamp(24, 108) as u8
    }
}

/// Converts a MIDI note number to frequency in Hz using A4 = 440 Hz equal temperament.
#[inline]
pub fn midi_to_hz(midi: f32) -> f32 {
    440.0 * 2.0_f32.powf((midi - 69.0) / 12.0)
}

/// Musical transport and scale profile bound to a district or encounter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistrictAudioProfile {
    pub bpm: f32,
    pub root_midi: u8,
    pub scale: DarkScale,
    pub label: &'static str,
}
