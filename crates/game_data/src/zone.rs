//! Act I Berlin zone definitions, enemy archetypes, Aoi rig states, and narrative beats.

use serde::{Deserialize, Serialize};

use crate::scale::{DarkScale, DistrictAudioProfile};

/// Act I vertical slice zone progression.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act1ZoneId {
    TitleIntro,
    NeukoellnWgHub,
    SpaetiAlleyRun1,
    TransformerYardRun2,
    EvictionTransformerBoss,
    Act1Victory,
}

impl Act1ZoneId {
    /// Returns the district's locked BPM, root pitch, and Dark Scale profile.
    pub fn audio_profile(&self) -> DistrictAudioProfile {
        match self {
            Self::TitleIntro => DistrictAudioProfile {
                bpm: 122.0,
                root_midi: 57, // A3 -> A1 (55 Hz sub)
                scale: DarkScale::Hirajoshi,
                label: "Berlin Hauptbahnhof — Rain",
            },
            Self::NeukoellnWgHub => DistrictAudioProfile {
                bpm: 124.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Neukölln WG — 4th Floor Studio",
            },
            Self::SpaetiAlleyRun1 => DistrictAudioProfile {
                bpm: 128.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Späti Alley — Sodium Rain",
            },
            Self::TransformerYardRun2 => DistrictAudioProfile {
                bpm: 132.0,
                root_midi: 55, // G3 -> G1 (49 Hz sub)
                scale: DarkScale::Aeolian,
                label: "Altbau Transformer Yard",
            },
            Self::EvictionTransformerBoss => DistrictAudioProfile {
                bpm: 138.0,
                root_midi: 52, // E3 -> E1 (41.2 Hz Phrygian grind)
                scale: DarkScale::Phrygian,
                label: "Substation 09 — Overdrive Grid",
            },
            Self::Act1Victory => DistrictAudioProfile {
                bpm: 126.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Neukölln Rooftop — Dawn Signal",
            },
        }
    }

    /// Primary HUD zone title.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::TitleIntro => "BERLIN HAUPTBAHNHOF",
            Self::NeukoellnWgHub => "NEUKÖLLN WG STUDIO",
            Self::SpaetiAlleyRun1 => "SPÄTI ALLEY",
            Self::TransformerYardRun2 => "TRANSFORMER YARD",
            Self::EvictionTransformerBoss => "SUBSTATION 09",
            Self::Act1Victory => "ACT I COMPLETE",
        }
    }

    /// Atmospheric subtitle shown on zone entry and HUD header.
    pub fn subtitle(&self) -> &'static str {
        match self {
            Self::TitleIntro => "Arrival & Static — Press Action or Fire to Enter Studio",
            Self::NeukoellnWgHub => "Test patches on the Soundcheck Dummy. Step into the Alley Portal when ready.",
            Self::SpaetiAlleyRun1 => "Clear faulty radiators & CRT glitches. Watch for Lukas's dropped cartridges.",
            Self::TransformerYardRun2 => "Crack Noise-Gate Turrets with slow-Attack strikes; shatter Sub-Golem shields.",
            Self::EvictionTransformerBoss => "The Eviction Transformer — Break its 3 Phrygian phases & unleash Half-Time Drop.",
            Self::Act1Victory => "Power stabilized. Rent deadline survived. Press Interact to return to Studio Hub.",
        }
    }

    /// Concise moody Berlin Act I narrative beats for each zone.
    pub fn dialogue_beats(&self) -> &'static [DialogueBeat] {
        match self {
            Self::TitleIntro => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Rain on the glass at Hauptbahnhof. Fifty hertz in the rails, nowhere left to go back to.",
                },
            ],
            Self::NeukoellnWgHub => &[
                DialogueBeat {
                    speaker: "HERR VOGEL (NOTICE)",
                    text: "FINAL EVICTION WARNING: Rent arrears due Friday 22:00. Unauthorized electronics will be disconnected.",
                },
                DialogueBeat {
                    speaker: "AOI",
                    text: "Four patch slots, one battered backpack synth. Tune the room before the grid swallows the block.",
                },
            ],
            Self::SpaetiAlleyRun1 => &[
                DialogueBeat {
                    speaker: "LUKAS (CASSETTE NOTE)",
                    text: "Left two bootleg cartridges by the Späti crates, Aoi. Don't let the street static clip your fuse.",
                },
            ],
            Self::TransformerYardRun2 => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Noise-Gate bollards block shallow taps. Slow the Attack envelope or punch through with Sub Accent.",
                },
            ],
            Self::EvictionTransformerBoss => &[
                DialogueBeat {
                    speaker: "SUBSTATION 09",
                    text: "50 HZ OVERLOAD // UNAUTHORIZED SIGNAL DETECTED — INITIATING PHRYGIAN LOCKDOWN.",
                },
                DialogueBeat {
                    speaker: "AOI",
                    text: "Cut the mains, ride the beat, and drop the tempo when the room hits 100%.",
                },
            ],
            Self::Act1Victory => &[
                DialogueBeat {
                    speaker: "LUKAS",
                    text: "Whole block heard that Half-Time Drop from Kotti to Hermannplatz. Welcome to Berlin, Aoi.",
                },
            ],
        }
    }
}

/// Enemy and training target archetypes across Act I.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    SoundcheckDummy,
    GroundHum,
    StaticGlitch,
    NoiseGateTurret,
    SubGolemBouncer,
    EvictionTransformerBoss,
}

/// Canonical locomotion and combat animation states for Aoi Takahashi.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AoiAnimState {
    Idle,
    Run,
    TempoDash,
    LeadSlash,
    SubSlam,
    PadCast,
    PercParry,
    HitRecoil,
}

/// Canonical SVG facial expression overlays for Aoi Takahashi.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AoiExpression {
    Focused,
    Ecstatic,
    Surprised,
    Exhausted,
    Determined,
}

/// Short diegetic dialogue or notice beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogueBeat {
    pub speaker: &'static str,
    pub text: &'static str,
}
