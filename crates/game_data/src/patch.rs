//! `.patch.ron` synthesizer cartridge schema, base64 codec, starter cartridges, and Macro Mode controls.

use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::scale::DarkScale;

fn default_osc_mix() -> f32 {
    1.0
}

/// Portable Rack slot assignment for a patch cartridge.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotType {
    SubBass,
    LeadArp,
    PadTexture,
    PercTrigger,
}

impl SlotType {
    /// Zero-based rack index (`0..=3`).
    pub fn index(&self) -> usize {
        match self {
            Self::SubBass => 0,
            Self::LeadArp => 1,
            Self::PadTexture => 2,
            Self::PercTrigger => 3,
        }
    }

    /// Canonical display label for HUD and Synth Workbench faceplates.
    pub fn label(&self) -> &'static str {
        match self {
            Self::SubBass => "SUB / BASS",
            Self::LeadArp => "LEAD / ARP",
            Self::PadTexture => "PAD / TEXTURE",
            Self::PercTrigger => "PERC / TRIGGER",
        }
    }

    /// Converts a rack index (`0..=3`) back to `SlotType`.
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::SubBass),
            1 => Some(Self::LeadArp),
            2 => Some(Self::PadTexture),
            3 => Some(Self::PercTrigger),
            _ => None,
        }
    }
}

/// Primary oscillator waveform determining both harmonic timbre and combat geometry.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Waveform {
    Sine,
    Sawtooth,
    Square { pulse_width: f32 },
    Noise,
}

/// Generative arpeggiator pitch traversal mode.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArpMode {
    Up,
    Down,
    UpDown,
    OctaveBounce,
    PedalRoot,
}

/// Modulation destination for the slot LFO.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LfoTarget {
    FilterCutoff,
    PulseWidth,
    PitchCents,
    Amp,
}

/// Switchable FX node inside a cartridge's subtractive signal chain.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum FxNode {
    DiodeClipper { drive_db: f32 },
    Bitcrusher { bits: f32, rate_div: f32 },
    StereoPingPongDelay { time_ms: f32, feedback: f32, mix: f32 },
}

/// Bjorklund Euclidean rhythm generator configuration `E(pulses, steps, rotation)`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EuclideanConfig {
    pub pulses: u8,
    pub steps: u8,
    pub rotation: u8,
}

/// Deterministic generative sequencer configuration embedded in a patch cartridge.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SequencerConfig {
    pub euclidean: EuclideanConfig,
    pub arp_mode: ArpMode,
    pub turing_mutate: f32,
    pub accent_mask: u16,
    pub slide_mask: u16,
    pub octave_offset: i8,
    pub scale_override: Option<DarkScale>,
}

/// Single oscillator configuration.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct OscConfig {
    pub waveform: Waveform,
    pub detune_cents: f32,
    pub phase_reset: bool,
    #[serde(default = "default_osc_mix")]
    pub mix: f32,
}

/// 4-pole ladder low-pass filter configuration.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct FilterConfig {
    pub cutoff_hz: f32,
    pub resonance_q: f32,
    pub key_tracking: f32,
}

/// ADSR amplitude/filter envelope configuration in milliseconds and normalized sustain.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct EnvelopeConfig {
    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain_level: f32,
    pub release_ms: f32,
}

/// Slot LFO configuration.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct LfoConfig {
    pub rate_hz: f32,
    pub depth: f32,
    pub target: LfoTarget,
}

/// Synthesizer engine topology for a patch cartridge.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum SynthEngine {
    Subtractive {
        osc1: OscConfig,
        osc2: OscConfig,
        filter: FilterConfig,
        envelope: EnvelopeConfig,
        lfo: LfoConfig,
        fx_chain: Vec<FxNode>,
    },
}

/// Vector stroke and emissive bloom hex color pair for a patch cartridge.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct VisualPalette {
    pub stroke: String,
    pub emissive: String,
}

impl VisualPalette {
    /// Parses a `#RRGGBB` or `#RRGGBBAA` hex string into `[r, g, b, a]` bytes.
    pub fn parse_hex_rgba(hex: &str) -> [u8; 4] {
        let clean = hex.trim().trim_start_matches('#');
        let parse_pair = |idx: usize| -> Option<u8> {
            clean.get(idx..idx + 2).and_then(|s| u8::from_str_radix(s, 16).ok())
        };

        if clean.len() == 6 {
            if let (Some(r), Some(g), Some(b)) = (parse_pair(0), parse_pair(2), parse_pair(4)) {
                return [r, g, b, 255];
            }
        } else if clean.len() == 8 {
            if let (Some(r), Some(g), Some(b), Some(a)) =
                (parse_pair(0), parse_pair(2), parse_pair(4), parse_pair(6))
            {
                return [r, g, b, a];
            }
        }
        [255, 255, 255, 255]
    }
}

/// Complete shareable synth weapon cartridge (`.patch.ron`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PatchCartridge {
    pub patch_name: String,
    pub author: String,
    pub description: String,
    pub slot_type: SlotType,
    pub sequencer: SequencerConfig,
    pub engine: SynthEngine,
    pub visual_palette: VisualPalette,
}

impl PatchCartridge {
    /// Deserializes a `.patch.ron` string into a `PatchCartridge`.
    pub fn from_ron_str(s: &str) -> Result<Self, String> {
        ron::from_str::<Self>(s).map_err(|e| format!("Failed to parse patch RON: {e}"))
    }

    /// Serializes this cartridge to a human-readable RON string.
    pub fn to_ron_string(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialize patch RON: {e}"))
    }

    /// Encodes this cartridge as a compact base64 clipboard string.
    pub fn to_base64_string(&self) -> Result<String, String> {
        let ron_str = self.to_ron_string()?;
        Ok(general_purpose::URL_SAFE_NO_PAD.encode(ron_str.as_bytes()))
    }

    /// Decodes a base64 clipboard string back into a `PatchCartridge`.
    pub fn from_base64_string(encoded: &str) -> Result<Self, String> {
        let trimmed = encoded.trim();
        let bytes = general_purpose::URL_SAFE_NO_PAD
            .decode(trimmed)
            .or_else(|_| general_purpose::STANDARD.decode(trimmed))
            .map_err(|e| format!("Failed to decode base64 patch: {e}"))?;
        let ron_str =
            String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 in base64 patch: {e}"))?;
        Self::from_ron_str(&ron_str)
    }

    /// Loads all `*.patch.ron` cartridges from a directory in deterministic filename order.
    pub fn load_directory(dir: &Path) -> Vec<PatchCartridge> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };

        let mut paths: Vec<_> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".patch.ron"))
            })
            .collect();
        paths.sort();

        paths
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(path).ok()?;
                Self::from_ron_str(&text).ok()
            })
            .collect()
    }

    /// Embedded Act I starter and collectible cartridges (`01` through `08`).
    pub fn starter_cartridges() -> Vec<PatchCartridge> {
        const EMBEDDED: [&str; 8] = [
            include_str!("../../../assets/patches/01_neukoelln_sub_pulse.patch.ron"),
            include_str!("../../../assets/patches/02_hirajoshi_acid_slicer.patch.ron"),
            include_str!("../../../assets/patches/03_rain_pad_shimmer.patch.ron"),
            include_str!("../../../assets/patches/04_transient_rim_parry.patch.ron"),
            include_str!("../../../assets/patches/05_spati_overdrive_breaker.patch.ron"),
            include_str!("../../../assets/patches/06_phrygian_303_venom.patch.ron"),
            include_str!("../../../assets/patches/07_gate_crusher_cannon.patch.ron"),
            include_str!("../../../assets/patches/08_berlin_tape_echo_arp.patch.ron"),
        ];

        EMBEDDED
            .iter()
            .filter_map(|src| Self::from_ron_str(src).ok())
            .collect()
    }
}

/// Accessible rhythmic presets for the Synth Workbench Macro Mode.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroovePreset {
    Tight,
    Acid303,
    EuclideanSwarm,
    HypnoticTuring,
}

/// Two-Layer Workbench Macro Mode faceplate controls (`0.0..=1.0` normalized knobs + Groove Preset).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct MacroControls {
    pub edge: f32,
    pub reach: f32,
    pub tail: f32,
    pub groove: GroovePreset,
}

impl MacroControls {
    /// Applies normalized macro knobs and groove preset onto a target `PatchCartridge`.
    pub fn apply_to_patch(&self, patch: &mut PatchCartridge) {
        let edge = self.edge.clamp(0.0, 1.0);
        let reach = self.reach.clamp(0.0, 1.0);
        let tail = self.tail.clamp(0.0, 1.0);

        match &mut patch.engine {
            SynthEngine::Subtractive {
                filter,
                envelope,
                fx_chain,
                ..
            } => {
                // Edge -> filter resonance + DiodeClipper drive
                filter.resonance_q = 0.15 + edge * 0.75;
                let target_drive = edge * 18.0;
                let mut found_clipper = false;
                let mut found_delay = false;
                for node in fx_chain.iter_mut() {
                    match node {
                        FxNode::DiodeClipper { drive_db } => {
                            *drive_db = target_drive;
                            found_clipper = true;
                        }
                        FxNode::StereoPingPongDelay { feedback, mix, .. } => {
                            *feedback = (0.15 + tail * 0.55).clamp(0.0, 0.85);
                            *mix = (tail * 0.48).clamp(0.0, 0.75);
                            found_delay = true;
                        }
                        FxNode::Bitcrusher { .. } => {}
                    }
                }
                if !found_clipper && edge > 0.15 {
                    fx_chain.push(FxNode::DiodeClipper {
                        drive_db: target_drive,
                    });
                }
                if !found_delay && tail > 0.45 {
                    fx_chain.push(FxNode::StereoPingPongDelay {
                        time_ms: 234.0,
                        feedback: 0.15 + tail * 0.45,
                        mix: tail * 0.4,
                    });
                }

                // Reach -> logarithmic cutoff Hz (200 Hz .. 4500 Hz)
                filter.cutoff_hz = 200.0 * 22.5_f32.powf(reach);

                // Tail -> envelope decay & release
                envelope.decay_ms = 60.0 + tail * 440.0;
                envelope.release_ms = 20.0 + tail * 360.0;
            }
        }

        // Groove preset -> Euclidean pattern, ArpMode, Turing mutation, Accent/Slide masks
        let seq = &mut patch.sequencer;
        match self.groove {
            GroovePreset::Tight => {
                let (pulses, steps) = if patch.slot_type == SlotType::PercTrigger {
                    (1, 4)
                } else {
                    (4, 16)
                };
                seq.euclidean = EuclideanConfig {
                    pulses,
                    steps,
                    rotation: 0,
                };
                seq.arp_mode = ArpMode::PedalRoot;
                seq.turing_mutate = 0.0;
                seq.accent_mask = 0b1000_1000_1000_1000;
                seq.slide_mask = 0b0000_0000_0000_0000;
            }
            GroovePreset::Acid303 => {
                seq.euclidean = EuclideanConfig {
                    pulses: 5,
                    steps: 16,
                    rotation: 0,
                };
                seq.arp_mode = ArpMode::PedalRoot;
                seq.turing_mutate = 0.18;
                seq.accent_mask = 0b1000_1001_0010_0100;
                seq.slide_mask = 0b0010_0000_0100_0010;
            }
            GroovePreset::EuclideanSwarm => {
                seq.euclidean = EuclideanConfig {
                    pulses: 7,
                    steps: 16,
                    rotation: 2,
                };
                seq.arp_mode = ArpMode::UpDown;
                seq.turing_mutate = 0.25;
                seq.accent_mask = 0b1010_0100_1010_0010;
                seq.slide_mask = 0b0100_0010_0100_0010;
            }
            GroovePreset::HypnoticTuring => {
                seq.euclidean = EuclideanConfig {
                    pulses: 6,
                    steps: 16,
                    rotation: 1,
                };
                seq.arp_mode = ArpMode::OctaveBounce;
                seq.turing_mutate = 0.45;
                seq.accent_mask = 0b1001_0010_0100_1001;
                seq.slide_mask = 0b0010_0100_0010_0100;
            }
        }
    }

    /// Derives normalized Macro Mode knob values from an existing `PatchCartridge`.
    pub fn from_patch(patch: &PatchCartridge) -> Self {
        let (edge, reach, tail) = match &patch.engine {
            SynthEngine::Subtractive {
                filter,
                envelope,
                ..
            } => {
                let edge = ((filter.resonance_q - 0.15) / 0.75).clamp(0.0, 1.0);
                let reach =
                    ((filter.cutoff_hz.clamp(200.0, 4500.0) / 200.0).ln() / 22.5_f32.ln())
                        .clamp(0.0, 1.0);
                let tail = ((envelope.decay_ms - 60.0) / 440.0).clamp(0.0, 1.0);
                (edge, reach, tail)
            }
        };

        let seq = &patch.sequencer;
        let groove = if seq.turing_mutate >= 0.35 {
            GroovePreset::HypnoticTuring
        } else if seq.euclidean.pulses >= 7 {
            GroovePreset::EuclideanSwarm
        } else if seq.slide_mask != 0 || seq.turing_mutate > 0.10 {
            GroovePreset::Acid303
        } else {
            GroovePreset::Tight
        };

        Self {
            edge,
            reach,
            tail,
            groove,
        }
    }
}
