//! Fixed-size, `Copy`-safe DSP parameter blocks and lock-free command messages.
//!
//! All types in this module are strictly `Copy` with zero heap allocations so they
//! can safely cross the `rtrb` SPSC ring buffer into the real-time audio callback.

use game_data::{DarkScale, DrumInstrument, FxNode, LfoTarget, PatchCartridge, SynthEngine, Waveform};

/// Parameterless, strictly `Copy` oscillator tag covering all 8 Act I base waveforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaveformTag {
    Sine,
    Sawtooth,
    Square,
    TriangleSub,
    PwmSquare,
    Noise,
    SuperSaw,
    HardSyncAcid,
}

impl WaveformTag {
    /// Extracts a sanitized `(WaveformTag, param)` pair from a [`game_data::Waveform`].
    #[inline]
    pub fn from_waveform(w: Waveform) -> (Self, f32) {
        match w {
            Waveform::Sine => (Self::Sine, 0.5),
            Waveform::Sawtooth => (Self::Sawtooth, 0.5),
            Waveform::Square { pulse_width } => (
                Self::Square,
                finite_clamp(pulse_width, 0.05, 0.95, 0.5),
            ),
            Waveform::TriangleSub => (Self::TriangleSub, 0.5),
            Waveform::PwmSquare { pulse_width } => (
                Self::PwmSquare,
                finite_clamp(pulse_width, 0.05, 0.95, 0.35),
            ),
            Waveform::Noise => (Self::Noise, 0.5),
            Waveform::SuperSaw { spread_cents } => (
                Self::SuperSaw,
                finite_clamp(spread_cents, 0.0, 100.0, 18.0),
            ),
            Waveform::HardSyncAcid { sync_ratio } => (
                Self::HardSyncAcid,
                finite_clamp(sync_ratio, 1.0, 12.0, 2.5),
            ),
        }
    }
}

/// Compiled, fixed-layout synthesis parameters for a single Portable Rack slot.
///
/// Extracted from a [`PatchCartridge`] on the non-real-time thread via
/// [`SlotSynthParams::from_patch`] before being pushed across `rtrb`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotSynthParams {
    pub osc1_waveform: WaveformTag,
    /// Oscillator parameter: pulse width (`Square`/`PwmSquare`), spread cents (`SuperSaw`), or sync ratio (`HardSyncAcid`).
    pub osc1_param: f32,
    pub osc1_detune_cents: f32,
    pub osc1_phase_reset: bool,
    pub osc1_mix: f32,

    pub osc2_waveform: WaveformTag,
    /// Oscillator parameter: pulse width (`Square`/`PwmSquare`), spread cents (`SuperSaw`), or sync ratio (`HardSyncAcid`).
    pub osc2_param: f32,
    pub osc2_detune_cents: f32,
    pub osc2_phase_reset: bool,
    pub osc2_mix: f32,

    pub cutoff_hz: f32,
    pub resonance_q: f32,
    pub key_tracking: f32,

    pub attack_ms: f32,
    pub decay_ms: f32,
    pub sustain_level: f32,
    pub release_ms: f32,

    pub lfo_rate_hz: f32,
    pub lfo_depth: f32,
    pub lfo_target: LfoTarget,

    pub diode_drive_db: f32,
    pub bitcrush_bits: f32,
    pub bitcrush_rate_div: f32,
    pub delay_time_ms: f32,
    pub delay_feedback: f32,
    pub delay_mix: f32,
}

impl Default for SlotSynthParams {
    fn default() -> Self {
        Self {
            osc1_waveform: WaveformTag::Sawtooth,
            osc1_param: 0.5,
            osc1_detune_cents: -5.0,
            osc1_phase_reset: true,
            osc1_mix: 1.0,
            osc2_waveform: WaveformTag::Square,
            osc2_param: 0.5,
            osc2_detune_cents: 5.0,
            osc2_phase_reset: false,
            osc2_mix: 0.35,
            cutoff_hz: 1600.0,
            resonance_q: 0.45,
            key_tracking: 0.4,
            attack_ms: 4.0,
            decay_ms: 180.0,
            sustain_level: 0.25,
            release_ms: 65.0,
            lfo_rate_hz: 3.0,
            lfo_depth: 0.12,
            lfo_target: LfoTarget::FilterCutoff,
            diode_drive_db: 0.0,
            bitcrush_bits: 16.0,
            bitcrush_rate_div: 1.0,
            delay_time_ms: 220.0,
            delay_feedback: 0.0,
            delay_mix: 0.0,
        }
    }
}

#[inline]
fn finite_clamp(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

impl SlotSynthParams {
    /// Extracts a zero-allocation `Copy` DSP parameter block from a [`PatchCartridge`].
    pub fn from_patch(patch: &PatchCartridge) -> Self {
        match &patch.engine {
            SynthEngine::Subtractive {
                osc1,
                osc2,
                filter,
                envelope,
                lfo,
                fx_chain,
            } => {
                let mut diode_drive_db = 0.0;
                let mut bitcrush_bits = 16.0;
                let mut bitcrush_rate_div = 1.0;
                let mut delay_time_ms = 220.0;
                let mut delay_feedback = 0.0;
                let mut delay_mix = 0.0;

                for node in fx_chain {
                    match *node {
                        FxNode::DiodeClipper { drive_db } => {
                            diode_drive_db = finite_clamp(drive_db, 0.0, 36.0, 0.0);
                        }
                        FxNode::Bitcrusher { bits, rate_div } => {
                            bitcrush_bits = finite_clamp(bits, 2.0, 16.0, 16.0);
                            bitcrush_rate_div = finite_clamp(rate_div, 1.0, 64.0, 1.0);
                        }
                        FxNode::StereoPingPongDelay {
                            time_ms,
                            feedback,
                            mix,
                        } => {
                            delay_time_ms = finite_clamp(time_ms, 1.0, 950.0, 220.0);
                            delay_feedback = finite_clamp(feedback, 0.0, 0.88, 0.0);
                            delay_mix = finite_clamp(mix, 0.0, 0.85, 0.0);
                        }
                    }
                }

                let (osc1_waveform, osc1_param) = WaveformTag::from_waveform(osc1.waveform);
                let (osc2_waveform, osc2_param) = WaveformTag::from_waveform(osc2.waveform);

                Self {
                    osc1_waveform,
                    osc1_param,
                    osc1_detune_cents: finite_clamp(osc1.detune_cents, -2400.0, 2400.0, 0.0),
                    osc1_phase_reset: osc1.phase_reset,
                    osc1_mix: finite_clamp(osc1.mix, 0.0, 2.0, 1.0),

                    osc2_waveform,
                    osc2_param,
                    osc2_detune_cents: finite_clamp(osc2.detune_cents, -2400.0, 2400.0, 0.0),
                    osc2_phase_reset: osc2.phase_reset,
                    osc2_mix: finite_clamp(osc2.mix, 0.0, 2.0, 0.35),

                    cutoff_hz: finite_clamp(filter.cutoff_hz, 40.0, 16000.0, 1600.0),
                    resonance_q: finite_clamp(filter.resonance_q, 0.0, 0.92, 0.45),
                    key_tracking: finite_clamp(filter.key_tracking, 0.0, 1.0, 0.4),

                    attack_ms: finite_clamp(envelope.attack_ms, 0.5, 5000.0, 4.0),
                    decay_ms: finite_clamp(envelope.decay_ms, 2.0, 5000.0, 180.0),
                    sustain_level: finite_clamp(envelope.sustain_level, 0.0, 1.0, 0.25),
                    release_ms: finite_clamp(envelope.release_ms, 2.0, 5000.0, 65.0),

                    lfo_rate_hz: finite_clamp(lfo.rate_hz, 0.05, 40.0, 3.0),
                    lfo_depth: finite_clamp(lfo.depth, 0.0, 1.0, 0.12),
                    lfo_target: lfo.target,

                    diode_drive_db,
                    bitcrush_bits,
                    bitcrush_rate_div,
                    delay_time_ms,
                    delay_feedback,
                    delay_mix,
                }
            }
        }
    }
}

/// Non-pitched tactile sound effects synthesized inside the real-time DSP engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DspSfx {
    Dash,
    ParrySuccess,
    ShieldBreak,
    GateBreach,
    EnemyDown,
    PlayerHit,
    DropOverload,
    PickupCartridge,
    ZoneClear,
    PylonEmp,
    CrateBreak,
    UpgradeBuy,
    RankFanfare,
    MidBossPhase,
}

/// Lock-free commands sent from simulation/UI threads to [`crate::SynthEngineCore`].
#[derive(Debug, Clone, Copy)]
pub enum DspMessage {
    TriggerNote {
        slot: u8,
        hz: f32,
        velocity: f32,
        accent: bool,
        slide: bool,
        gate_secs: f32,
    },
    TriggerDrum {
        instrument: DrumInstrument,
        velocity: f32,
    },
    UpdateSlotParams {
        slot: u8,
        params: SlotSynthParams,
    },
    SetZoneMusic {
        bpm: f32,
        root_midi: u8,
        scale: DarkScale,
        intensity: f32,
        half_time: bool,
    },
    BackingPulse {
        beat_in_bar: u8,
        is_half_time: bool,
    },
    Sfx(DspSfx),
    SetMasterVolume(f32),
    SetMixVolumes {
        master: f32,
        synth: f32,
        music: f32,
        sfx: f32,
    },
    SetPauseMuffle(bool),
    SetAmbience {
        active: bool,
        rain_level: f32,
    },
    SetChannelActive {
        channel: u8,
        active: bool,
    },
    SetChannelMask(u8),
}
