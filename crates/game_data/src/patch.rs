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
    TriangleSub,
    PwmSquare { pulse_width: f32 },
    Noise,
    SuperSaw { spread_cents: f32 },
    HardSyncAcid { sync_ratio: f32 },
}

impl Waveform {
    /// Returns the parameterless `WaveformKind` badge for this oscillator.
    pub fn kind(&self) -> WaveformKind {
        match self {
            Self::Sine => WaveformKind::Sine,
            Self::Sawtooth => WaveformKind::Sawtooth,
            Self::Square { .. } => WaveformKind::Square,
            Self::TriangleSub => WaveformKind::TriangleSub,
            Self::PwmSquare { .. } => WaveformKind::PwmSquare,
            Self::Noise => WaveformKind::Noise,
            Self::SuperSaw { .. } => WaveformKind::SuperSaw,
            Self::HardSyncAcid { .. } => WaveformKind::HardSyncAcid,
        }
    }
}

/// Unlockable Act I base oscillator types (parameterless discriminant).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaveformKind {
    // Starters (available at Stage 1)
    Sine,
    Sawtooth,
    Square,
    // Act I Stage Unlocks
    TriangleSub,
    PwmSquare,
    Noise,
    SuperSaw,
    HardSyncAcid,
}

impl WaveformKind {
    /// All 8 Act I base oscillator types in canonical unlock order.
    pub const ALL: [WaveformKind; 8] = [
        Self::Sine,
        Self::Sawtooth,
        Self::Square,
        Self::TriangleSub,
        Self::PwmSquare,
        Self::Noise,
        Self::SuperSaw,
        Self::HardSyncAcid,
    ];

    /// Returns `true` for the three starter oscillators unlocked from the beginning of Act I.
    pub const fn is_starter(&self) -> bool {
        matches!(self, Self::Sine | Self::Sawtooth | Self::Square)
    }

    /// Display name for Studio Workbench oscillator selectors and unlock notifications.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Sine => "Sine",
            Self::Sawtooth => "Sawtooth",
            Self::Square => "Square",
            Self::TriangleSub => "Triangle Sub",
            Self::PwmSquare => "PWM Square",
            Self::Noise => "White/Pink Noise",
            Self::SuperSaw => "Dual SuperSaw",
            Self::HardSyncAcid => "Hard-Sync Acid",
        }
    }

    /// Instantiates a balanced default `Waveform` for this oscillator type.
    pub const fn default_waveform(&self) -> Waveform {
        match self {
            Self::Sine => Waveform::Sine,
            Self::Sawtooth => Waveform::Sawtooth,
            Self::Square => Waveform::Square { pulse_width: 0.5 },
            Self::TriangleSub => Waveform::TriangleSub,
            Self::PwmSquare => Waveform::PwmSquare { pulse_width: 0.35 },
            Self::Noise => Waveform::Noise,
            Self::SuperSaw => Waveform::SuperSaw { spread_cents: 18.0 },
            Self::HardSyncAcid => Waveform::HardSyncAcid { sync_ratio: 2.5 },
        }
    }

    /// Concise combat/physics identity of this oscillator in KRAFTWERK.
    pub const fn combat_role_desc(&self) -> &'static str {
        match self {
            Self::Sine => "Smooth radial shockwaves & high knockback",
            Self::Sawtooth => "Razor-sharp directional slashes & armor bleed",
            Self::Square => "Wide structural barrier beams & shield crushing",
            Self::TriangleSub => "Warm sub-octave weight with tight poise stagger",
            Self::PwmSquare => "LFO-swept variable-width beam & barrier suppression",
            Self::Noise => "Wide-angle static scatter & Gate threshold disruption",
            Self::SuperSaw => "Multi-detuned chorus fan with wide slash spread",
            Self::HardSyncAcid => "Aggressive harmonic sync tear & high armor shred",
        }
    }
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

/// Single 16th-note step inside a 4-beat × 2-octave Dark Scale Piano Roll.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PianoRollStep {
    /// Scale degree (`0..=15`) spanning 2 octaves in the active Dark Scale; `None` = rest.
    pub degree: Option<u8>,
    /// Emphasized hit (crit / shield-crack / filter bark).
    pub accent: bool,
    /// Continuous pitch slide into the next active note (connected Bézier ribbon).
    pub slide: bool,
}

/// 4-Beat × 16-Step (`16` steps spanning `2` octaves) Dark Scale arpeggiator pattern.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PianoRollPattern {
    pub steps: [PianoRollStep; 16],
}

impl Default for PianoRollPattern {
    fn default() -> Self {
        Self::empty()
    }
}

impl PianoRollPattern {
    /// Empty 16-step rest pattern.
    pub fn empty() -> Self {
        Self {
            steps: [PianoRollStep::default(); 16],
        }
    }

    /// Clears every step back to a rest without accent or slide.
    pub fn clear(&mut self) {
        self.steps = [PianoRollStep::default(); 16];
    }

    /// Quantizes step `step_idx` (`0..16`) onto `scale` from `root_midi + octave_offset`.
    pub fn quantize_step(
        &self,
        scale: DarkScale,
        root_midi: u8,
        octave_offset: i8,
        step_idx: usize,
    ) -> Option<u8> {
        let step = self.steps.get(step_idx % 16)?;
        let deg = step.degree?.min(15);
        Some(scale.quantize_degree(root_midi, i32::from(deg), octave_offset))
    }

    /// Builds a slot-appropriate 4-beat × 2-octave starter Piano Roll.
    pub fn default_for_slot(slot: SlotType) -> Self {
        match slot {
            SlotType::SubBass => Self::from_degrees(
                [
                    Some(0),
                    None,
                    None,
                    Some(0),
                    None,
                    None,
                    Some(5),
                    None,
                    Some(0),
                    None,
                    Some(2),
                    None,
                    Some(4),
                    None,
                    Some(1),
                    None,
                ],
                0b1001_0010_1000_0000,
                0b0000_0000_0010_0010,
            ),
            SlotType::LeadArp => Self::acid_303_pattern(),
            SlotType::PadTexture => Self::from_degrees(
                [
                    Some(0),
                    None,
                    None,
                    None,
                    Some(3),
                    None,
                    None,
                    None,
                    Some(5),
                    None,
                    None,
                    None,
                    Some(7),
                    None,
                    None,
                    None,
                ],
                0b1000_0000_1000_0000,
                0b1110_0000_1110_0000,
            ),
            SlotType::PercTrigger => Self::from_degrees(
                [
                    Some(5),
                    None,
                    None,
                    None,
                    Some(7),
                    None,
                    None,
                    None,
                    Some(5),
                    None,
                    None,
                    None,
                    Some(9),
                    None,
                    None,
                    None,
                ],
                0b1000_1000_1000_1000,
                0,
            ),
        }
    }

    /// Classic Berlin 303 acid arpeggio spanning 2 Hirajoshi octaves (`0..=9`).
    pub fn acid_303_pattern() -> Self {
        Self::from_degrees(
            [
                Some(0),
                Some(5),
                None,
                Some(3),
                Some(7),
                None,
                Some(9),
                Some(5),
                Some(0),
                Some(4),
                None,
                Some(7),
                Some(9),
                Some(8),
                Some(5),
                Some(3),
            ],
            0b1000_1001_0010_0100,
            0b0100_0010_0000_1100,
        )
    }

    /// Generates a 16-step Piano Roll from Euclidean pulse density, Arp traversal, and MSB-first masks.
    pub fn from_euclidean_arp(
        pulses: u8,
        rotation: u8,
        mode: ArpMode,
        accent_mask: u16,
        slide_mask: u16,
    ) -> Self {
        let mut pat = Self::empty();
        if pulses == 0 {
            return pat;
        }

        let k = (pulses as usize).min(16);
        let rot = (rotation as usize) % 16;
        let mut active = [false; 16];
        for (i, slot) in active.iter_mut().enumerate() {
            // Evenly spaced Bjorklund-equivalent Euclidean placement across 16 steps.
            let prev = ((i + 16 - rot) % 16) * k / 16;
            let curr = (((i + 16 - rot) % 16) + 1) * k / 16;
            if i == rot || curr > prev {
                *slot = true;
            }
        }
        // Ensure exact pulse count when k > 0
        if active.iter().filter(|&&on| on).count() != k {
            active.fill(false);
            for p in 0..k {
                let idx = ((p * 16) / k + rot) % 16;
                active[idx] = true;
            }
        }

        let mut active_idx = 0usize;
        for (step_idx, &is_on) in active.iter().enumerate() {
            let bit = 15 - step_idx;
            let accent = ((accent_mask >> bit) & 1) != 0;
            let slide = ((slide_mask >> bit) & 1) != 0;
            let degree = if is_on {
                let deg = match mode {
                    ArpMode::Up => ((active_idx * 2) % 10) as u8,
                    ArpMode::Down => (9usize.saturating_sub((active_idx * 2) % 10)) as u8,
                    ArpMode::UpDown => {
                        const CONTOUR: [u8; 8] = [0, 3, 5, 7, 9, 7, 5, 3];
                        CONTOUR[active_idx % CONTOUR.len()]
                    }
                    ArpMode::OctaveBounce => {
                        const BOUNCE: [u8; 6] = [0, 5, 2, 7, 4, 9];
                        BOUNCE[active_idx % BOUNCE.len()]
                    }
                    ArpMode::PedalRoot => {
                        if active_idx.is_multiple_of(2) {
                            0
                        } else {
                            [3, 5, 7, 9][(active_idx / 2) % 4]
                        }
                    }
                };
                active_idx += 1;
                Some(deg.min(9))
            } else {
                None
            };
            pat.steps[step_idx] = PianoRollStep {
                degree,
                accent,
                slide,
            };
        }

        pat
    }

    fn from_degrees(degrees: [Option<u8>; 16], accent_mask: u16, slide_mask: u16) -> Self {
        let mut steps = [PianoRollStep::default(); 16];
        for (i, step) in steps.iter_mut().enumerate() {
            let bit = 15 - i;
            *step = PianoRollStep {
                degree: degrees[i].map(|d| d.min(15)),
                accent: ((accent_mask >> bit) & 1) != 0,
                slide: ((slide_mask >> bit) & 1) != 0,
            };
        }
        Self { steps }
    }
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
    #[serde(default)]
    pub piano_roll: Option<PianoRollPattern>,
}

impl SequencerConfig {
    /// Returns the authored `piano_roll` if present, or synthesizes a 16-step pattern from the
    /// Euclidean/Arp fields so legacy `.patch.ron` files integrate seamlessly.
    pub fn effective_piano_roll(&self, slot: SlotType) -> PianoRollPattern {
        if let Some(roll) = &self.piano_roll {
            return roll.clone();
        }
        if self.euclidean.pulses == 0 {
            return PianoRollPattern::default_for_slot(slot);
        }
        PianoRollPattern::from_euclidean_arp(
            self.euclidean.pulses,
            self.euclidean.rotation,
            self.arp_mode,
            self.accent_mask,
            self.slide_mask,
        )
    }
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
        #[serde(default)]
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

    /// Clears all FX nodes (`fx_chain`) to enforce Act I's pure Base Subtractive synthesis rule.
    pub fn strip_fx_for_act1(&mut self) {
        match &mut self.engine {
            SynthEngine::Subtractive { fx_chain, .. } => {
                fx_chain.clear();
            }
        }
    }

    /// Returns the 4-slot Act I Base Subtractive starter rack (zero FX, starter waveforms only,
    /// and 4-beat × 2-octave `PianoRollPattern`s).
    pub fn starter_act1_base_rack() -> [PatchCartridge; 4] {
        let sub = PatchCartridge {
            patch_name: "Act1_Neukoelln_Sub".to_string(),
            author: "Aoi_T".to_string(),
            description: "Act I Slot 1 Base Sub. Clean 50Hz sine-square breaker with zero FX.".to_string(),
            slot_type: SlotType::SubBass,
            sequencer: SequencerConfig {
                euclidean: EuclideanConfig {
                    pulses: 4,
                    steps: 16,
                    rotation: 0,
                },
                arp_mode: ArpMode::PedalRoot,
                turing_mutate: 0.0,
                accent_mask: 0b1001_0010_1000_0000,
                slide_mask: 0b0000_0000_0010_0010,
                octave_offset: -2,
                scale_override: None,
                piano_roll: Some(PianoRollPattern::default_for_slot(SlotType::SubBass)),
            },
            engine: SynthEngine::Subtractive {
                osc1: OscConfig {
                    waveform: Waveform::Sine,
                    detune_cents: 0.0,
                    phase_reset: true,
                    mix: 1.0,
                },
                osc2: OscConfig {
                    waveform: Waveform::Square { pulse_width: 0.5 },
                    detune_cents: -3.0,
                    phase_reset: true,
                    mix: 0.28,
                },
                filter: FilterConfig {
                    cutoff_hz: 340.0,
                    resonance_q: 0.35,
                    key_tracking: 0.25,
                },
                envelope: EnvelopeConfig {
                    attack_ms: 12.0,
                    decay_ms: 240.0,
                    sustain_level: 0.35,
                    release_ms: 85.0,
                },
                lfo: LfoConfig {
                    rate_hz: 2.0,
                    depth: 0.12,
                    target: LfoTarget::FilterCutoff,
                },
                fx_chain: Vec::new(),
            },
            visual_palette: VisualPalette {
                stroke: "#00F5D4".to_string(),
                emissive: "#0099AA".to_string(),
            },
        };

        let lead = PatchCartridge {
            patch_name: "Act1_Hirajoshi_Saw".to_string(),
            author: "Aoi_T".to_string(),
            description: "Act I Slot 2 Base Lead. Dual saw/square 2-octave slicer with zero FX.".to_string(),
            slot_type: SlotType::LeadArp,
            sequencer: SequencerConfig {
                euclidean: EuclideanConfig {
                    pulses: 8,
                    steps: 16,
                    rotation: 0,
                },
                arp_mode: ArpMode::UpDown,
                turing_mutate: 0.08,
                accent_mask: 0b1000_1001_0010_0100,
                slide_mask: 0b0100_0010_0000_1100,
                octave_offset: 0,
                scale_override: None,
                piano_roll: Some(PianoRollPattern::default_for_slot(SlotType::LeadArp)),
            },
            engine: SynthEngine::Subtractive {
                osc1: OscConfig {
                    waveform: Waveform::Sawtooth,
                    detune_cents: -5.0,
                    phase_reset: true,
                    mix: 1.0,
                },
                osc2: OscConfig {
                    waveform: Waveform::Square { pulse_width: 0.38 },
                    detune_cents: 5.0,
                    phase_reset: false,
                    mix: 0.42,
                },
                filter: FilterConfig {
                    cutoff_hz: 1900.0,
                    resonance_q: 0.62,
                    key_tracking: 0.55,
                },
                envelope: EnvelopeConfig {
                    attack_ms: 3.0,
                    decay_ms: 175.0,
                    sustain_level: 0.25,
                    release_ms: 60.0,
                },
                lfo: LfoConfig {
                    rate_hz: 4.1,
                    depth: 0.16,
                    target: LfoTarget::FilterCutoff,
                },
                fx_chain: Vec::new(),
            },
            visual_palette: VisualPalette {
                stroke: "#00F5D4".to_string(),
                emissive: "#FF2A85".to_string(),
            },
        };

        let pad = PatchCartridge {
            patch_name: "Act1_Rain_Glass_Pad".to_string(),
            author: "Aoi_T".to_string(),
            description: "Act I Slot 3 Base Pad. Warm sine-saw harmonic field with zero FX.".to_string(),
            slot_type: SlotType::PadTexture,
            sequencer: SequencerConfig {
                euclidean: EuclideanConfig {
                    pulses: 4,
                    steps: 16,
                    rotation: 0,
                },
                arp_mode: ArpMode::Up,
                turing_mutate: 0.0,
                accent_mask: 0b1000_0000_1000_0000,
                slide_mask: 0b1110_0000_1110_0000,
                octave_offset: 0,
                scale_override: None,
                piano_roll: Some(PianoRollPattern::default_for_slot(SlotType::PadTexture)),
            },
            engine: SynthEngine::Subtractive {
                osc1: OscConfig {
                    waveform: Waveform::Sine,
                    detune_cents: -8.0,
                    phase_reset: false,
                    mix: 1.0,
                },
                osc2: OscConfig {
                    waveform: Waveform::Sawtooth,
                    detune_cents: 8.0,
                    phase_reset: false,
                    mix: 0.35,
                },
                filter: FilterConfig {
                    cutoff_hz: 960.0,
                    resonance_q: 0.38,
                    key_tracking: 0.3,
                },
                envelope: EnvelopeConfig {
                    attack_ms: 130.0,
                    decay_ms: 460.0,
                    sustain_level: 0.72,
                    release_ms: 340.0,
                },
                lfo: LfoConfig {
                    rate_hz: 0.9,
                    depth: 0.35,
                    target: LfoTarget::FilterCutoff,
                },
                fx_chain: Vec::new(),
            },
            visual_palette: VisualPalette {
                stroke: "#4B3F82".to_string(),
                emissive: "#00F5D4".to_string(),
            },
        };

        let perc = PatchCartridge {
            patch_name: "Act1_Transient_Square_Parry".to_string(),
            author: "Aoi_T".to_string(),
            description: "Act I Slot 4 Base Parry. Snappy narrow-pulse transient with zero FX.".to_string(),
            slot_type: SlotType::PercTrigger,
            sequencer: SequencerConfig {
                euclidean: EuclideanConfig {
                    pulses: 4,
                    steps: 16,
                    rotation: 0,
                },
                arp_mode: ArpMode::PedalRoot,
                turing_mutate: 0.0,
                accent_mask: 0b1000_1000_1000_1000,
                slide_mask: 0,
                octave_offset: 1,
                scale_override: None,
                piano_roll: Some(PianoRollPattern::default_for_slot(SlotType::PercTrigger)),
            },
            engine: SynthEngine::Subtractive {
                osc1: OscConfig {
                    waveform: Waveform::Square { pulse_width: 0.12 },
                    detune_cents: 0.0,
                    phase_reset: true,
                    mix: 1.0,
                },
                osc2: OscConfig {
                    waveform: Waveform::Sine,
                    detune_cents: 7.0,
                    phase_reset: true,
                    mix: 0.55,
                },
                filter: FilterConfig {
                    cutoff_hz: 3900.0,
                    resonance_q: 0.7,
                    key_tracking: 0.15,
                },
                envelope: EnvelopeConfig {
                    attack_ms: 1.0,
                    decay_ms: 45.0,
                    sustain_level: 0.0,
                    release_ms: 20.0,
                },
                lfo: LfoConfig {
                    rate_hz: 0.0,
                    depth: 0.0,
                    target: LfoTarget::FilterCutoff,
                },
                fx_chain: Vec::new(),
            },
            visual_palette: VisualPalette {
                stroke: "#FF2A85".to_string(),
                emissive: "#00F5D4".to_string(),
            },
        };

        [sub, lead, pad, perc]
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
