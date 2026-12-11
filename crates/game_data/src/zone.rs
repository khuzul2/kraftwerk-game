//! Act I 8-Stage Berlin zone progression, rewards, enemy archetypes, palettes, and narrative beats.

use serde::{Deserialize, Serialize};

use crate::beat::DrumInstrument;
use crate::patch::WaveformKind;
use crate::scale::{DarkScale, DistrictAudioProfile};

/// Rewards granted upon clearing an Act I stage or B-Side challenge.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(default)]
pub struct StageReward {
    pub shards: u32,
    pub unlock_osc: Option<WaveformKind>,
    pub unlock_drum: Option<DrumInstrument>,
    pub unlock_palette: Option<AoiPaletteId>,
    pub unlocks_b_side: bool,
}

/// Complete Act I progression: Safe-House Studio, Stages 1–8, Optional B-Side, and Victory.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act1ZoneId {
    /// Safe-House Studio Hub (between every stage for Beat + Synth prep).
    NeukoellnWgStudio,
    /// Dedicated Soundcheck & Hot-Edit Sandbox Chamber (zero rain, live synth tweaking).
    AnechoicChamber,
    /// Stage 1 · Hirajoshi · 124 BPM
    Stage1SpaetiRain,
    /// Stage 2 · Hirajoshi · 126 BPM
    Stage2BackAlley,
    /// Stage 3 · Hirajoshi · 128 BPM
    Stage3AltbauHinterhof,
    /// Stage 4 Mid-Boss: The Radiator Warden · Aeolian · 130 BPM
    Stage4BoilerMidBoss,
    /// Stage 5 · Aeolian · 132 BPM
    Stage5UBahnTunnel,
    /// Stage 6 · Aeolian · 134 BPM
    Stage6RelayPerimeter,
    /// Stage 7 · Phrygian · 136 BPM
    Stage7SwitchyardGauntlet,
    /// Stage 8 Boss: The Eviction Transformer · Phrygian · 138 BPM
    Stage8SubstationBoss,
    /// Optional B-Side · Phrygian Dominant · 142 BPM
    BSideKottiUnderground,
    /// Act I Completion screen / Dawn Rooftop epilogue
    Act1Victory,
}

impl Act1ZoneId {
    /// All 8 numbered Act I combat stages in progression order.
    pub const ALL_STAGES: [Act1ZoneId; 8] = [
        Self::Stage1SpaetiRain,
        Self::Stage2BackAlley,
        Self::Stage3AltbauHinterhof,
        Self::Stage4BoilerMidBoss,
        Self::Stage5UBahnTunnel,
        Self::Stage6RelayPerimeter,
        Self::Stage7SwitchyardGauntlet,
        Self::Stage8SubstationBoss,
    ];

    /// Returns `Some(1..=8)` for numbered Act I stages, or `None` for Studio/B-Side/Victory.
    pub const fn stage_number(&self) -> Option<u8> {
        match self {
            Self::Stage1SpaetiRain => Some(1),
            Self::Stage2BackAlley => Some(2),
            Self::Stage3AltbauHinterhof => Some(3),
            Self::Stage4BoilerMidBoss => Some(4),
            Self::Stage5UBahnTunnel => Some(5),
            Self::Stage6RelayPerimeter => Some(6),
            Self::Stage7SwitchyardGauntlet => Some(7),
            Self::Stage8SubstationBoss => Some(8),
            Self::NeukoellnWgStudio
            | Self::AnechoicChamber
            | Self::BSideKottiUnderground
            | Self::Act1Victory => None,
        }
    }

    /// Returns the next stage in Act I progression.
    pub const fn next_stage(&self) -> Option<Act1ZoneId> {
        match self {
            Self::NeukoellnWgStudio => Some(Self::Stage1SpaetiRain),
            Self::AnechoicChamber => None,
            Self::Stage1SpaetiRain => Some(Self::Stage2BackAlley),
            Self::Stage2BackAlley => Some(Self::Stage3AltbauHinterhof),
            Self::Stage3AltbauHinterhof => Some(Self::Stage4BoilerMidBoss),
            Self::Stage4BoilerMidBoss => Some(Self::Stage5UBahnTunnel),
            Self::Stage5UBahnTunnel => Some(Self::Stage6RelayPerimeter),
            Self::Stage6RelayPerimeter => Some(Self::Stage7SwitchyardGauntlet),
            Self::Stage7SwitchyardGauntlet => Some(Self::Stage8SubstationBoss),
            Self::Stage8SubstationBoss => Some(Self::Act1Victory),
            Self::BSideKottiUnderground | Self::Act1Victory => None,
        }
    }

    /// Returns `true` for the dedicated Anechoic Soundcheck Sandbox Chamber.
    pub const fn is_anechoic_chamber(&self) -> bool {
        matches!(self, Self::AnechoicChamber)
    }

    /// Returns `true` where live Beat/Synth hot-editing is permitted (Studio & Anechoic Chamber).
    pub const fn is_studio_or_sandbox(&self) -> bool {
        matches!(self, Self::NeukoellnWgStudio | Self::AnechoicChamber)
    }

    /// Returns `true` for live combat stages (Stages 1–8 and the Kotti B-Side).
    pub const fn is_combat_stage(&self) -> bool {
        !matches!(
            self,
            Self::NeukoellnWgStudio | Self::AnechoicChamber | Self::Act1Victory
        )
    }

    /// Canonical ambient sodium-rain intensity (`0.0..=1.0`) for this zone.
    pub const fn rain_level(&self) -> f32 {
        match self {
            Self::Stage1SpaetiRain => 0.75,
            Self::NeukoellnWgStudio | Self::Stage2BackAlley | Self::Stage3AltbauHinterhof => 0.35,
            Self::AnechoicChamber
            | Self::Stage4BoilerMidBoss
            | Self::Stage5UBahnTunnel
            | Self::Stage6RelayPerimeter
            | Self::Stage7SwitchyardGauntlet
            | Self::Stage8SubstationBoss
            | Self::BSideKottiUnderground
            | Self::Act1Victory => 0.0,
        }
    }

    /// Returns the zone's locked BPM, root pitch, and Dark Scale profile.
    pub const fn audio_profile(&self) -> DistrictAudioProfile {
        match self {
            Self::NeukoellnWgStudio => DistrictAudioProfile {
                bpm: 124.0,
                root_midi: 57, // A3 -> A1 (55 Hz sub)
                scale: DarkScale::Hirajoshi,
                label: "Neukölln WG — 4th Floor Studio",
            },
            Self::AnechoicChamber => DistrictAudioProfile {
                bpm: 124.0,
                root_midi: 40, // E2 (82.4 Hz)
                scale: DarkScale::Hirajoshi,
                label: "Anechoic Chamber — Acoustic Calibration Rig",
            },
            Self::Stage1SpaetiRain => DistrictAudioProfile {
                bpm: 124.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Stage 1 · Hermannstraße Späti Rain",
            },
            Self::Stage2BackAlley => DistrictAudioProfile {
                bpm: 126.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Stage 2 · Späti Back-Alley",
            },
            Self::Stage3AltbauHinterhof => DistrictAudioProfile {
                bpm: 128.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Stage 3 · Altbau Hinterhof",
            },
            Self::Stage4BoilerMidBoss => DistrictAudioProfile {
                bpm: 130.0,
                root_midi: 55, // G3 -> G1 (49 Hz sub)
                scale: DarkScale::Aeolian,
                label: "Stage 4 · Boiler House Cul-de-Sac",
            },
            Self::Stage5UBahnTunnel => DistrictAudioProfile {
                bpm: 132.0,
                root_midi: 55,
                scale: DarkScale::Aeolian,
                label: "Stage 5 · U8 Hermannplatz Tunnel",
            },
            Self::Stage6RelayPerimeter => DistrictAudioProfile {
                bpm: 134.0,
                root_midi: 55,
                scale: DarkScale::Aeolian,
                label: "Stage 6 · Substation Perimeter",
            },
            Self::Stage7SwitchyardGauntlet => DistrictAudioProfile {
                bpm: 136.0,
                root_midi: 52, // E3 -> E1 (41.2 Hz Phrygian grind)
                scale: DarkScale::Phrygian,
                label: "Stage 7 · Bunker Switchyard Gauntlet",
            },
            Self::Stage8SubstationBoss => DistrictAudioProfile {
                bpm: 138.0,
                root_midi: 52,
                scale: DarkScale::Phrygian,
                label: "Stage 8 · Substation 09 Overdrive Grid",
            },
            Self::BSideKottiUnderground => DistrictAudioProfile {
                bpm: 142.0,
                root_midi: 52,
                scale: DarkScale::PhrygianDominant,
                label: "B-Side · Kotti Underground 142",
            },
            Self::Act1Victory => DistrictAudioProfile {
                bpm: 126.0,
                root_midi: 57,
                scale: DarkScale::Hirajoshi,
                label: "Neukölln Rooftop — Dawn Signal",
            },
        }
    }

    /// Primary HUD and Stage Select zone title.
    pub const fn display_name(&self) -> &'static str {
        match self {
            Self::NeukoellnWgStudio => "NEUKÖLLN WG STUDIO",
            Self::AnechoicChamber => "ANECHOIC CHAMBER",
            Self::Stage1SpaetiRain => "STAGE 1 · SPÄTI RAIN",
            Self::Stage2BackAlley => "STAGE 2 · BACK-ALLEY",
            Self::Stage3AltbauHinterhof => "STAGE 3 · ALTBAU HINTERHOF",
            Self::Stage4BoilerMidBoss => "STAGE 4 · BOILER MID-BOSS",
            Self::Stage5UBahnTunnel => "STAGE 5 · U8 TUNNEL",
            Self::Stage6RelayPerimeter => "STAGE 6 · RELAY PERIMETER",
            Self::Stage7SwitchyardGauntlet => "STAGE 7 · SWITCHYARD GAUNTLET",
            Self::Stage8SubstationBoss => "STAGE 8 · SUBSTATION 09",
            Self::BSideKottiUnderground => "B-SIDE · KOTTI UNDERGROUND",
            Self::Act1Victory => "ACT I COMPLETE",
        }
    }

    /// Atmospheric subtitle shown on zone entry, Studio Stage Select, and HUD header.
    pub const fn subtitle(&self) -> &'static str {
        match self {
            Self::NeukoellnWgStudio => {
                "Program your 4-bar Drum Beat & 4 Base Synths against the Soundcheck Dummy."
            }
            Self::AnechoicChamber => {
                "Zero-reflection test rig. Hot-edit channels 1–4, test spectrum meters, and practice THE DROP."
            }
            Self::Stage1SpaetiRain => {
                "Hermannstraße corner under sodium rain. Clear faulty radiators & CRT glitches."
            }
            Self::Stage2BackAlley => {
                "Tight brick alley swarming with Feedback Swarmers. Track fast bursts cleanly."
            }
            Self::Stage3AltbauHinterhof => {
                "Courtyard pillars, Noise-Gate Turrets & live Voltage Pylons. Crack the thresholds."
            }
            Self::Stage4BoilerMidBoss => {
                "Mid-Boss: The Radiator Warden — Break its two-phase Altbau steam pressure rig."
            }
            Self::Stage5UBahnTunnel => {
                "Concrete U8 tunnel with Hi-Pass Drones & periodic third-rail voltage surges."
            }
            Self::Stage6RelayPerimeter => {
                "Phase Linkers tether frontline constructs in harmonic shields. Sever the links first."
            }
            Self::Stage7SwitchyardGauntlet => {
                "Sub-Golem Bouncers lead a 7-archetype combined-arms Phrygian gauntlet."
            }
            Self::Stage8SubstationBoss => {
                "Act I Boss: The Eviction Transformer — Shatter Capacitor Towers & trigger Half-Time Drop."
            }
            Self::BSideKottiUnderground => {
                "Optional 5-wave 142 BPM Phrygian Dominant endurance clash beneath Kottbusser Tor."
            }
            Self::Act1Victory => {
                "Power stabilized. Rent deadline survived. Return to Studio or replay any stage."
            }
        }
    }

    /// Concise enemy scouting intel displayed on the Studio Stage Select card.
    pub const fn intel_enemies(&self) -> &'static str {
        match self {
            Self::NeukoellnWgStudio => "Soundcheck Dummy (Standard / Shielded / Noise-Gate / Hi-Pass)",
            Self::AnechoicChamber => "Anechoic Target Rig & Spectrum Calibration Meters",
            Self::Stage1SpaetiRain => "Ground Hums, Static Glitches & early Feedback Swarmers",
            Self::Stage2BackAlley => "Ground Hum, Static Glitch, Feedback Swarmer",
            Self::Stage3AltbauHinterhof => {
                "Noise-Gate Turrets (need >=32 Gate Power — raise Attack or Sub Accent), Static Glitch, Ground Hum"
            }
            Self::Stage4BoilerMidBoss => "MID-BOSS: The Radiator Warden + Ground Hum",
            Self::Stage5UBahnTunnel => {
                "Hi-Pass Drones deflect <600 Hz Cutoff (use high-Cutoff Lead or Noise) + Third-Rail Surges"
            }
            Self::Stage6RelayPerimeter => "Phase Linker, Noise-Gate Turret, Hi-Pass Drone",
            Self::Stage7SwitchyardGauntlet => "Sub-Golem Bouncer + Full 7-Archetype Combined Arms",
            Self::Stage8SubstationBoss => "BOSS: The Eviction Transformer + 4 Capacitor Towers",
            Self::BSideKottiUnderground => "5-Wave Endurance Gauntlet (All Act I Archetypes)",
            Self::Act1Victory => "None — Rooftop Epilogue",
        }
    }

    /// Concise unlock reward summary displayed on the Studio Stage Select card.
    pub const fn intel_reward(&self) -> &'static str {
        match self {
            Self::NeukoellnWgStudio => "Live Soundcheck & Rig Tuning",
            Self::AnechoicChamber => "Live Hot-Edit Sandbox & Mix Discipline Practice",
            Self::Stage1SpaetiRain => "100 Shards · Osc: Triangle Sub · Drum: Rimshot",
            Self::Stage2BackAlley => "120 Shards · Drum: 808 Cowbell",
            Self::Stage3AltbauHinterhof => "150 Shards · Osc: PWM Square · Drum: 909 Clap",
            Self::Stage4BoilerMidBoss => {
                "220 Shards · Osc: White/Pink Noise · Drum: Ride · B-Side Unlock"
            }
            Self::Stage5UBahnTunnel => "180 Shards · Drum: Crash Cymbal · Palette: Tokyo Midnight",
            Self::Stage6RelayPerimeter => "210 Shards · Osc: Dual SuperSaw · Drum: Metallic Clank",
            Self::Stage7SwitchyardGauntlet => "250 Shards · Osc: Hard-Sync Acid · Drum: Sub-808 Tom",
            Self::Stage8SubstationBoss => {
                "400 Shards · Palettes: Berlin Acid & Sodium Industrial · Act I Clear"
            }
            Self::BSideKottiUnderground => "300 Shards · High-BPM Mastery Rank",
            Self::Act1Victory => "Act I Complete",
        }
    }

    /// Deterministic progression reward table for clearing this stage.
    pub const fn stage_unlock_reward(&self) -> StageReward {
        match self {
            Self::Stage1SpaetiRain => StageReward {
                shards: 100,
                unlock_osc: Some(WaveformKind::TriangleSub),
                unlock_drum: Some(DrumInstrument::Rimshot),
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::Stage2BackAlley => StageReward {
                shards: 120,
                unlock_osc: None,
                unlock_drum: Some(DrumInstrument::Cowbell808),
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::Stage3AltbauHinterhof => StageReward {
                shards: 150,
                unlock_osc: Some(WaveformKind::PwmSquare),
                unlock_drum: Some(DrumInstrument::Clap909),
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::Stage4BoilerMidBoss => StageReward {
                shards: 220,
                unlock_osc: Some(WaveformKind::Noise),
                unlock_drum: Some(DrumInstrument::RideCymbal),
                unlock_palette: None,
                unlocks_b_side: true,
            },
            Self::Stage5UBahnTunnel => StageReward {
                shards: 180,
                unlock_osc: None,
                unlock_drum: Some(DrumInstrument::CrashCymbal),
                unlock_palette: Some(AoiPaletteId::TokyoMidnight),
                unlocks_b_side: false,
            },
            Self::Stage6RelayPerimeter => StageReward {
                shards: 210,
                unlock_osc: Some(WaveformKind::SuperSaw),
                unlock_drum: Some(DrumInstrument::MetallicClank),
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::Stage7SwitchyardGauntlet => StageReward {
                shards: 250,
                unlock_osc: Some(WaveformKind::HardSyncAcid),
                unlock_drum: Some(DrumInstrument::SubTom808),
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::Stage8SubstationBoss => StageReward {
                shards: 400,
                unlock_osc: None,
                unlock_drum: None,
                unlock_palette: Some(AoiPaletteId::BerlinAcid),
                unlocks_b_side: false,
            },
            Self::BSideKottiUnderground => StageReward {
                shards: 300,
                unlock_osc: None,
                unlock_drum: None,
                unlock_palette: None,
                unlocks_b_side: false,
            },
            Self::NeukoellnWgStudio | Self::AnechoicChamber | Self::Act1Victory => StageReward {
                shards: 0,
                unlock_osc: None,
                unlock_drum: None,
                unlock_palette: None,
                unlocks_b_side: false,
            },
        }
    }

    /// Concise moody Berlin Act I narrative beats for each zone.
    pub const fn dialogue_beats(&self) -> &'static [DialogueBeat] {
        match self {
            Self::NeukoellnWgStudio => &[
                DialogueBeat {
                    speaker: "HERR VOGEL (NOTICE)",
                    text: "FINAL EVICTION WARNING: Rent arrears due Friday 22:00. Unauthorized electronics will be disconnected.",
                },
                DialogueBeat {
                    speaker: "AOI",
                    text: "Four base synth slots and a 4-bar drum loop. Dial in the rig before locking into the street.",
                },
            ],
            Self::AnechoicChamber => &[
                DialogueBeat {
                    speaker: "ANECHOIC RIG",
                    text: "Acoustic foam isolated. Hot-edit Stems 1–4, calibrate Spectrum balance, and practice Beat-1 DROP re-entry.",
                },
            ],
            Self::Stage1SpaetiRain => &[
                DialogueBeat {
                    speaker: "LUKAS (CASSETTE NOTE)",
                    text: "Rain shorted the corner transformers on Hermannstraße. Keep your beat in the Locked Groove.",
                },
            ],
            Self::Stage2BackAlley => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Feedback Swarmers echo off the wet brick. Pin them down with fast high-cutoff Lead arps.",
                },
            ],
            Self::Stage3AltbauHinterhof => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Noise-Gate turrets deflect shallow taps! Punch through with Sub Accent (RMB), or return to Studio to slow Attack.",
                },
            ],
            Self::Stage4BoilerMidBoss => &[
                DialogueBeat {
                    speaker: "RADIATOR WARDEN",
                    text: "PRESSURE RELIEF VALVE LOCKED // AEOLIAN 130 BPM PURGE INITIATED.",
                },
                DialogueBeat {
                    speaker: "AOI",
                    text: "The whole boiler room is resonating at 49 Hz. Ride the off-beats and vent Voice Heat on parries.",
                },
            ],
            Self::Stage5UBahnTunnel => &[
                DialogueBeat {
                    speaker: "LUKAS (RADIO)",
                    text: "U8 Hermannplatz third rail is arcing in Aeolian time. Hi-Pass Drones deflect <600 Hz Cutoff — use high-Cutoff Lead or Noise and watch the Third-Rail Surges.",
                },
            ],
            Self::Stage6RelayPerimeter => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Phase Linkers are beaming barrier harmonics to the frontline. Break the tethers first.",
                },
            ],
            Self::Stage7SwitchyardGauntlet => &[
                DialogueBeat {
                    speaker: "AOI",
                    text: "Sub-Golems at the bunker gate. Phrygian half-step pressure all the way to Substation 09.",
                },
            ],
            Self::Stage8SubstationBoss => &[
                DialogueBeat {
                    speaker: "SUBSTATION 09",
                    text: "50 HZ OVERLOAD // UNAUTHORIZED SIGNAL DETECTED — INITIATING PHRYGIAN LOCKDOWN.",
                },
                DialogueBeat {
                    speaker: "AOI",
                    text: "Cut the Capacitor Towers, lock the groove, and drop the tempo when Crowd Resonance hits 100%.",
                },
            ],
            Self::BSideKottiUnderground => &[
                DialogueBeat {
                    speaker: "KIRA / VOLT-09",
                    text: "142 BPM Phrygian Dominant under Kotti. Show me your rig doesn't clip when the room gets loud.",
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

/// Enemy, turret, and training target archetypes across Act I.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    SoundcheckDummy,
    GroundHum,
    StaticGlitch,
    NoiseGateTurret,
    SubGolemBouncer,
    HiPassDrone,
    FeedbackSwarmer,
    PhaseLinker,
    RadiatorWardenMidBoss,
    EvictionTransformerBoss,
    CapacitorTower,
}

/// Studio Soundcheck Dummy simulation mode for testing shield break, Noise-Gate, and Hi-Pass rules.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SoundcheckMode {
    #[default]
    Standard,
    Shielded,
    NoiseGate,
    HiPass,
}

impl SoundcheckMode {
    /// Display label for the Studio Soundcheck Dummy toggle.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Shielded => "Shielded",
            Self::NoiseGate => "Noise-Gate",
            Self::HiPass => "Hi-Pass (<600Hz Deflect)",
        }
    }
}

/// Unlockable Aoi jacket & visor color palettes.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AoiPaletteId {
    #[default]
    OliveClassic,
    TokyoMidnight,
    BerlinAcid,
    SodiumIndustrial,
}

impl AoiPaletteId {
    /// All four Act I jacket/visor palettes.
    pub const ALL: [AoiPaletteId; 4] = [
        Self::OliveClassic,
        Self::TokyoMidnight,
        Self::BerlinAcid,
        Self::SodiumIndustrial,
    ];

    /// Display name for the Studio customization selector.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::OliveClassic => "Olive MA-1 Classic",
            Self::TokyoMidnight => "Tokyo Midnight",
            Self::BerlinAcid => "Berlin Acid",
            Self::SodiumIndustrial => "Sodium Industrial",
        }
    }

    /// Primary jacket cel-shaded base hex token.
    pub const fn jacket_hex(&self) -> &'static str {
        match self {
            Self::OliveClassic => "#3D4A35",
            Self::TokyoMidnight => "#1D243B",
            Self::BerlinAcid => "#23292E",
            Self::SodiumIndustrial => "#4E3724",
        }
    }

    /// Diegetic trim & neon visor accent hex token.
    pub const fn accent_hex(&self) -> &'static str {
        match self {
            Self::OliveClassic => "#00F5D4",
            Self::TokyoMidnight => "#66D9FF",
            Self::BerlinAcid => "#FF2A85",
            Self::SodiumIndustrial => "#FF9E2C",
        }
    }
}

/// Player-selectable combat difficulty scaling.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Difficulty {
    Story,
    #[default]
    Standard,
    BerlinHardcore,
}

impl Difficulty {
    /// Human-readable difficulty label.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Story => "Story (0.75x)",
            Self::Standard => "Standard (1.0x)",
            Self::BerlinHardcore => "Berlin Hardcore (1.35x)",
        }
    }

    /// Enemy HP multiplier.
    pub const fn enemy_hp_mult(&self) -> f32 {
        match self {
            Self::Story => 0.75,
            Self::Standard => 1.0,
            Self::BerlinHardcore => 1.35,
        }
    }

    /// Enemy damage multiplier.
    pub const fn enemy_dmg_mult(&self) -> f32 {
        match self {
            Self::Story => 0.70,
            Self::Standard => 1.0,
            Self::BerlinHardcore => 1.40,
        }
    }
}

/// Post-stage performance rank (`S` > `A` > `B` > `C`).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageRank {
    S,
    A,
    B,
    C,
}

impl StageRank {
    /// Numeric ordering tier (`4` = `S`, `1` = `C`).
    pub const fn tier(&self) -> u8 {
        match self {
            Self::S => 4,
            Self::A => 3,
            Self::B => 2,
            Self::C => 1,
        }
    }

    /// Returns `true` if `self` outranks `other`.
    pub const fn is_better_than(&self, other: Self) -> bool {
        self.tier() > other.tier()
    }

    /// Single-letter badge text.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::S => "S",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
        }
    }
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
    JumpAscend,
    DoubleJumpSpin,
    FallDescend,
    WallSlide,
    LedgeHang,
    LedgeVault,
    LadderClimb,
    AirDash,
    BassGuard,
    BassSlam,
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
