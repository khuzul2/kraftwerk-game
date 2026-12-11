//! 5-Act Campaign metadata (`ActId`, `ActInfo`) and live 1–8 Channel Stem identifiers (`ChannelId`).

use serde::{Deserialize, Serialize};

/// Live mixable audio/gameplay channel stems mapped to number keys `1–8`.
///
/// Act I activates Stems `1–4` (`Lead`, `Bass`, `Pads`, `Beat`); Stems `5–8` remain
/// visible as locked placeholders until Acts II–V.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ChannelId {
    Lead = 0,
    Bass = 1,
    Pads = 2,
    Beat = 3,
    Reserved5 = 4,
    Reserved6 = 5,
    Reserved7 = 6,
    Reserved8 = 7,
}

impl ChannelId {
    /// All 8 channel stems in rack/key order (`1..=8`).
    pub const ALL: [ChannelId; 8] = [
        Self::Lead,
        Self::Bass,
        Self::Pads,
        Self::Beat,
        Self::Reserved5,
        Self::Reserved6,
        Self::Reserved7,
        Self::Reserved8,
    ];

    /// The 4 live playable Act I stems (`1` Lead, `2` Bass, `3` Pads, `4` Beat).
    pub const ACT1_ACTIVE: [ChannelId; 4] = [Self::Lead, Self::Bass, Self::Pads, Self::Beat];

    /// Converts a zero-based channel index (`0..8`) into a `ChannelId`.
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Lead),
            1 => Some(Self::Bass),
            2 => Some(Self::Pads),
            3 => Some(Self::Beat),
            4 => Some(Self::Reserved5),
            5 => Some(Self::Reserved6),
            6 => Some(Self::Reserved7),
            7 => Some(Self::Reserved8),
            _ => None,
        }
    }

    /// 1-based hotkey digit (`1..=8`).
    pub const fn key_digit(&self) -> u8 {
        (*self as u8) + 1
    }

    /// Short HUD / Mix Deck stem label.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Lead => "LEAD",
            Self::Bass => "BASS",
            Self::Pads => "PADS",
            Self::Beat => "BEAT",
            Self::Reserved5 => "ARP / FOLLOWER",
            Self::Reserved6 => "FX / ECHO SEND",
            Self::Reserved7 => "MOD / SIDECHAIN",
            Self::Reserved8 => "MASTER / GRANULAR",
        }
    }

    /// Concise tactical/musical role description for HUD & Studio tooltips.
    pub const fn role_label(&self) -> &'static str {
        match self {
            Self::Lead => "High-cutoff precision arps & ranged slicing",
            Self::Bass => "Sub-bass weight, Bass Guard & poise slams",
            Self::Pads => "Harmonic bridges, thermal updrafts & regen domes",
            Self::Beat => "4-bar Drum Machine clock & rhythmic pistons",
            Self::Reserved5 => "Reserved (Act II) — Harmonizing follower satellite",
            Self::Reserved6 => "Reserved (Act II/III) — BBD tape-echo dash clones",
            Self::Reserved7 => "Reserved (Act III/IV) — Rhythmic ducking phase-gates",
            Self::Reserved8 => "Reserved (Act IV/V) — Granular shrapnel & master bus",
        }
    }

    /// Returns `true` for Stems `5–8` reserved for future Acts II–V.
    pub const fn is_reserved(&self) -> bool {
        (*self as u8) >= 4
    }
}

/// Canonical 5-Act Berlin Campaign identifiers (`Act1 = 1..Act5 = 5`).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ActId {
    Act1 = 1,
    Act2 = 2,
    Act3 = 3,
    Act4 = 4,
    Act5 = 5,
}

impl ActId {
    /// All 5 campaign Acts in progression order.
    pub const ALL: [ActId; 5] = [Self::Act1, Self::Act2, Self::Act3, Self::Act4, Self::Act5];

    /// Converts a 1-based Act number (`1..=5`) into an `ActId`.
    pub const fn from_number(num: u8) -> Option<Self> {
        match num {
            1 => Some(Self::Act1),
            2 => Some(Self::Act2),
            3 => Some(Self::Act3),
            4 => Some(Self::Act4),
            5 => Some(Self::Act5),
            _ => None,
        }
    }

    /// 1-based Act number (`1..=5`).
    pub const fn number(&self) -> u8 {
        *self as u8
    }

    /// Returns canonical `ActInfo` metadata matching `docs/game-design.md`.
    pub const fn info(&self) -> ActInfo {
        match self {
            Self::Act1 => ActInfo {
                id: Self::Act1,
                title: "Arrival & Static",
                studio_name: "Neukölln WG Room",
                bpm_range: "124–138 BPM",
                scale_summary: "Hirajoshi → Aeolian → Phrygian",
                boss_name: "The Eviction Transformer",
                reserved_stem_teaser: "Active Stems 1–4 (Lead, Bass, Pads, Beat)",
                is_playable: true,
            },
            Self::Act2 => ActInfo {
                id: Self::Act2,
                title: "Underground Current",
                studio_name: "Kreuzberg Canal Loft",
                bpm_range: "128–136 BPM",
                scale_summary: "Minor Pentatonic → Dorian",
                boss_name: "The Resistor Baron",
                reserved_stem_teaser: "Unlocks Stem 5 (ARP / FOLLOWER) + LFO Mod Matrix & BBD Tape Delay",
                is_playable: false,
            },
            Self::Act3 => ActInfo {
                id: Self::Act3,
                title: "Subterranean Pressure",
                studio_name: "Kraftwerk Vault Greenroom",
                bpm_range: "132–140 BPM",
                scale_summary: "Phrygian → Phrygian Dominant",
                boss_name: "The Monolith",
                reserved_stem_teaser: "Unlocks Stem 6 (FX / ECHO SEND) + 4-Op FM & Sidechain",
                is_playable: false,
            },
            Self::Act4 => ActInfo {
                id: Self::Act4,
                title: "Burnout & Feedback",
                studio_name: "Turbine Control Booth",
                bpm_range: "134–142 BPM",
                scale_summary: "Locrian → In Sen",
                boss_name: "Kira / \"VOLT-09\"",
                reserved_stem_teaser: "Unlocks Stem 7 (MOD / SIDECHAIN) + Granular Freeze",
                is_playable: false,
            },
            Self::Act5 => ActInfo {
                id: Self::Act5,
                title: "The Headliner Set",
                studio_name: "Euclid Arena Flightcase",
                bpm_range: "138–145 BPM",
                scale_summary: "Harmonic Minor → Phrygian Dominant",
                boss_name: "The Euclid Mainframe",
                reserved_stem_teaser: "Unlocks Stem 8 (MASTER / GRANULAR) + Master Bus Chain",
                is_playable: false,
            },
        }
    }
}

/// Static display metadata for one of KRAFTWERK's 5 Berlin Campaign Acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActInfo {
    pub id: ActId,
    pub title: &'static str,
    pub studio_name: &'static str,
    pub bpm_range: &'static str,
    pub scale_summary: &'static str,
    pub boss_name: &'static str,
    pub reserved_stem_teaser: &'static str,
    pub is_playable: bool,
}

impl ActInfo {
    /// Canonical metadata table for all 5 Acts (`Act I`..`Act V`).
    pub const ALL: [ActInfo; 5] = [
        ActId::Act1.info(),
        ActId::Act2.info(),
        ActId::Act3.info(),
        ActId::Act4.info(),
        ActId::Act5.info(),
    ];
}
