//! Pre-allocated, fixed-topology, zero-allocation real-time synthesizer engine.
//!
//! Architecture (ADR-001):
//! - 4 Portable Rack slots × 8 polyphonic voices = 32 pre-allocated voices.
//! - Per-voice PolyBLEP oscillators, TB-303 slide, 4-pole ZDF ladder filter, ADSR, LFO.
//! - Per-slot FX bus: Diode Clipper, Bitcrusher, pre-allocated Stereo Ping-Pong Delay.
//! - Berlin techno backing generator (kick, dark sub-drone, hi-hat) synced to `BackingPulse`.
//! - 11-instrument pre-allocated Drum Machine (`DrumRack`) triggered by `TriggerDrum`.
//! - 4 independent smoothed volume buses (`master`, `synth`, `music`, `sfx`) + Pause Muffle LP.
//! - Subtle Berlin Rain & Hirajoshi dark pad studio ambience (`AmbienceEngine`).
//! - Fixed-pool procedural SFX synthesizer for all [`DspSfx`] gameplay events.
//! - Perceptual mastering bus (sidechain ducking, high-shelf tamer, brickwall `tanh` limiter).
//! - Pre-allocated 256-point `rustfft` analyzer publishing [`AudioTelemetry`] wait-free.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::sync::Arc;

use game_data::{DarkScale, DrumInstrument, LfoTarget, midi_to_hz};
use rustfft::{Fft, FftPlanner, num_complex::Complex};

use crate::params::{DspMessage, DspSfx, SlotSynthParams, WaveformTag};
use crate::telemetry::{AudioTelemetry, FFT_BINS, WAVEFORM_SAMPLES};

/// Number of Portable Rack slots (`SubBass`, `LeadArp`, `PadTexture`, `PercTrigger`).
pub const NUM_SLOTS: usize = 4;
/// Fixed polyphonic voice count per slot.
pub const VOICES_PER_SLOT: usize = 8;
/// Fixed stereo ping-pong delay buffer length per channel per slot (supports up to 1 s @ 192 kHz).
pub const DELAY_BUFFER_LEN: usize = 192_000;
/// FFT window size in mono samples.
pub const FFT_SIZE: usize = 256;
/// Fixed polyphonic SFX pool capacity.
pub const MAX_SFX_VOICES: usize = 12;

#[inline(always)]
fn flush_denormal(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn finite_clamp(x: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if x.is_finite() {
        x.clamp(min, max)
    } else {
        fallback
    }
}

#[inline(always)]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 || dt >= 0.5 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[inline(always)]
fn poly_square(phase: f32, dt: f32, pw: f32) -> f32 {
    let raw = if phase < pw { 1.0 } else { -1.0 };
    let mut shifted = phase - pw;
    if shifted < 0.0 {
        shifted += 1.0;
    }
    raw + poly_blep(phase, dt) - poly_blep(shifted, dt)
}

#[inline(always)]
fn xorshift32(state: &mut u32) -> f32 {
    let mut x = *state;
    if x == 0 {
        x = 0x9E37_79B9;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    // Map u32 to [-1.0, 1.0]
    (x as f32) * (2.0 / u32::MAX as f32) - 1.0
}

#[derive(Debug, Clone, Copy, Default)]
struct Svf2Pole {
    ic1eq: f32,
    ic2eq: f32,
}

impl Svf2Pole {
    #[inline(always)]
    fn step(&mut self, x: f32, fc: f32, q: f32, sample_rate: f32, inv_sr: f32) -> (f32, f32, f32) {
        let safe_fc = fc.clamp(25.0, sample_rate * 0.44);
        let g = (PI * safe_fc * inv_sr).tan();
        let k = 1.0 / q.max(0.5);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);

        let lp = v2;
        let bp = k * v1;
        let hp = x - k * v1 - v2;
        (lp, bp, hp)
    }

    #[inline(always)]
    fn process_lp(&mut self, x: f32, fc: f32, q: f32, sample_rate: f32, inv_sr: f32) -> f32 {
        self.step(x, fc, q, sample_rate, inv_sr).0
    }

    #[inline(always)]
    fn process_bp(&mut self, x: f32, fc: f32, q: f32, sample_rate: f32, inv_sr: f32) -> f32 {
        self.step(x, fc, q, sample_rate, inv_sr).1
    }

    #[inline(always)]
    fn process_hp(&mut self, x: f32, fc: f32, q: f32, sample_rate: f32, inv_sr: f32) -> f32 {
        self.step(x, fc, q, sample_rate, inv_sr).2
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn eval_osc_channel(
    tag: WaveformTag,
    phase: &mut f32,
    extra_a: &mut f32,
    extra_b: &mut f32,
    sub_phase: &mut f32,
    dt: f32,
    param: f32,
    pw_lfo: f32,
    lfo_val: f32,
    lfo_depth: f32,
    filter_env: f32,
    rng: &mut u32,
) -> f32 {
    if !phase.is_finite() {
        *phase = 0.0;
    }
    if !extra_a.is_finite() {
        *extra_a = 0.0;
    }
    if !extra_b.is_finite() {
        *extra_b = 0.0;
    }
    if !sub_phase.is_finite() {
        *sub_phase = 0.0;
    }

    *sub_phase += 0.5 * dt;
    if *sub_phase >= 1.0 {
        *sub_phase -= 1.0;
    }

    if tag == WaveformTag::HardSyncAcid {
        let base_ratio = finite_clamp(param, 1.0, 12.0, 2.5);
        let sync_ratio =
            (base_ratio + filter_env * 2.4 + lfo_val * lfo_depth * 1.6).clamp(1.0, 14.0);
        let slave_dt = (dt * sync_ratio).min(0.45);
        let next_master = *phase + dt;
        if next_master >= 1.0 {
            let wrapped_frac = ((next_master - 1.0) / dt.max(1e-6)).clamp(0.0, 1.0);
            *phase = next_master - 1.0;
            *extra_a = (wrapped_frac * slave_dt).fract();
        } else {
            *phase = next_master;
            *extra_a += slave_dt;
            if *extra_a >= 1.0 {
                *extra_a -= 1.0;
            }
        }
        let slave_saw = (2.0 * *extra_a - 1.0) - poly_blep(*extra_a, slave_dt);
        let master_fund = (2.0 * *phase - 1.0) - poly_blep(*phase, dt);
        return 0.80 * slave_saw + 0.22 * master_fund;
    }

    *phase += dt;
    if *phase >= 1.0 {
        *phase -= 1.0;
    }

    match tag {
        WaveformTag::Sine => (*phase * TAU).sin(),
        WaveformTag::Sawtooth => (2.0 * *phase - 1.0) - poly_blep(*phase, dt),
        WaveformTag::Square => {
            let pw = (param + pw_lfo).clamp(0.05, 0.95);
            poly_square(*phase, dt, pw)
        }
        WaveformTag::TriangleSub => {
            let tri = 1.0 - 4.0 * (*phase - 0.5).abs();
            let sub = (*sub_phase * TAU).sin();
            0.78 * tri + 0.30 * sub
        }
        WaveformTag::PwmSquare => {
            // Built-in rich LFO pulse-width modulation plus explicit PulseWidth LFO depth
            let auto_pwm = lfo_val * (0.26 + 0.14 * lfo_depth);
            let pw = (param + auto_pwm + pw_lfo).clamp(0.06, 0.94);
            poly_square(*phase, dt, pw)
        }
        WaveformTag::Noise => xorshift32(rng),
        WaveformTag::SuperSaw => {
            let spread_cents = finite_clamp(param, 0.0, 100.0, 18.0);
            let ratio = 2.0_f32.powf(spread_cents / 1200.0);
            let dt_lo = (dt / ratio).clamp(0.0, 0.45);
            let dt_hi = (dt * ratio).clamp(0.0, 0.45);

            *extra_a += dt_lo;
            if *extra_a >= 1.0 {
                *extra_a -= 1.0;
            }
            *extra_b += dt_hi;
            if *extra_b >= 1.0 {
                *extra_b -= 1.0;
            }

            let s0 = (2.0 * *phase - 1.0) - poly_blep(*phase, dt);
            let sa = (2.0 * *extra_a - 1.0) - poly_blep(*extra_a, dt_lo);
            let sb = (2.0 * *extra_b - 1.0) - poly_blep(*extra_b, dt_hi);
            (s0 + 0.85 * sa + 0.85 * sb) * 0.44
        }
        WaveformTag::HardSyncAcid => unreachable!(),
    }
}

fn alloc_delay_buffer() -> Box<[f32; DELAY_BUFFER_LEN]> {
    vec![0.0_f32; DELAY_BUFFER_LEN]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!("exact length vector"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Debug, Clone, Copy)]
struct VoiceRenderCtx {
    smoothed_cutoff: f32,
    smoothed_q: f32,
    smoothed_osc2_mix: f32,
    smoothed_osc1_param: f32,
    smoothed_osc2_param: f32,
    smoothed_lfo_depth: f32,
    lfo_val: f32,
    sample_rate: f32,
    inv_sr: f32,
    slide_coeff: f32,
}

#[derive(Debug, Clone, Copy)]
struct Voice {
    active: bool,
    age_samples: u64,
    phase1: f32,
    phase2: f32,
    phase_extra_a: f32,
    phase_extra_b: f32,
    phase2_extra_a: f32,
    phase2_extra_b: f32,
    sub_phase1: f32,
    sub_phase2: f32,
    current_hz: f32,
    target_hz: f32,
    slide_active: bool,
    velocity: f32,
    accent: bool,
    gate_samples_remaining: u32,
    env_stage: EnvStage,
    env_level: f32,
    filter_env_level: f32,
    // 4-pole ZDF ladder filter state
    s1: f32,
    s2: f32,
    s3: f32,
    s4: f32,
    rng_state: u32,
    pan: f32,
}

impl Voice {
    fn new(seed: u32, pan: f32) -> Self {
        Self {
            active: false,
            age_samples: 0,
            phase1: 0.0,
            phase2: 0.0,
            phase_extra_a: 0.33,
            phase_extra_b: 0.67,
            phase2_extra_a: 0.25,
            phase2_extra_b: 0.75,
            sub_phase1: 0.0,
            sub_phase2: 0.0,
            current_hz: 110.0,
            target_hz: 110.0,
            slide_active: false,
            velocity: 0.0,
            accent: false,
            gate_samples_remaining: 0,
            env_stage: EnvStage::Idle,
            env_level: 0.0,
            filter_env_level: 0.0,
            s1: 0.0,
            s2: 0.0,
            s3: 0.0,
            s4: 0.0,
            rng_state: seed.max(1),
            pan,
        }
    }

    #[inline]
    fn step_adsr(&mut self, params: &SlotSynthParams, sample_rate: f32) {
        if !self.env_level.is_finite() || !self.filter_env_level.is_finite() {
            self.env_level = 0.0;
            self.filter_env_level = 0.0;
            self.env_stage = EnvStage::Idle;
            self.active = false;
            return;
        }

        if self.env_stage != EnvStage::Release && self.env_stage != EnvStage::Idle {
            if self.gate_samples_remaining > 0 {
                self.gate_samples_remaining -= 1;
            } else {
                self.env_stage = EnvStage::Release;
            }
        }

        let atk_ms = finite_clamp(params.attack_ms, 0.5, 5000.0, 4.0);
        let dec_ms = finite_clamp(params.decay_ms, 2.0, 5000.0, 180.0);
        let rel_ms = finite_clamp(params.release_ms, 2.0, 5000.0, 65.0);
        let sustain = finite_clamp(params.sustain_level, 0.0, 1.0, 0.25);

        let atk_samps = (atk_ms * 0.001 * sample_rate).max(1.0);
        let dec_samps = (dec_ms * 0.001 * sample_rate).max(1.0);
        let rel_samps = (rel_ms * 0.001 * sample_rate).max(1.0);

        match self.env_stage {
            EnvStage::Idle => {
                self.env_level = 0.0;
                self.active = false;
            }
            EnvStage::Attack => {
                self.env_level += 1.0 / atk_samps;
                if self.env_level >= 1.0 {
                    self.env_level = 1.0;
                    self.env_stage = EnvStage::Decay;
                }
            }
            EnvStage::Decay => {
                let coeff = 1.0 - (-4.5 / dec_samps).exp();
                self.env_level += (sustain - self.env_level) * coeff;
                if (self.env_level - sustain).abs() < 1e-4 {
                    self.env_level = sustain;
                    self.env_stage = EnvStage::Sustain;
                }
            }
            EnvStage::Sustain => {
                let coeff = 1.0 - (-4.5 / dec_samps).exp();
                self.env_level += (sustain - self.env_level) * coeff;
            }
            EnvStage::Release => {
                let coeff = 1.0 - (-5.0 / rel_samps).exp();
                self.env_level -= self.env_level * coeff;
                if self.env_level < 1e-4 {
                    self.env_level = 0.0;
                    self.env_stage = EnvStage::Idle;
                    self.active = false;
                }
            }
        }
        self.env_level = flush_denormal(self.env_level);

        // Exponential filter envelope (sharper snap for acid/percussion)
        let filt_decay = (dec_ms.max(15.0) * 0.001 * sample_rate).max(1.0);
        let filt_coeff = (-3.8 / filt_decay).exp();
        self.filter_env_level = flush_denormal(self.filter_env_level * filt_coeff);
    }

    #[inline]
    fn process_sample(
        &mut self,
        params: &SlotSynthParams,
        ctx: &VoiceRenderCtx,
    ) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        self.age_samples = self.age_samples.saturating_add(1);
        self.step_adsr(params, ctx.sample_rate);
        if !self.active {
            return (0.0, 0.0);
        }

        if !self.current_hz.is_finite() || !self.target_hz.is_finite() {
            self.current_hz = 110.0;
            self.target_hz = 110.0;
            self.slide_active = false;
        }

        // TB-303 pitch slide
        if self.slide_active {
            self.current_hz += (self.target_hz - self.current_hz) * ctx.slide_coeff;
            if (self.target_hz - self.current_hz).abs() < 0.05 {
                self.current_hz = self.target_hz;
                self.slide_active = false;
            }
        }

        let pitch_lfo_cents = if params.lfo_target == LfoTarget::PitchCents {
            ctx.lfo_val * ctx.smoothed_lfo_depth * 60.0
        } else {
            0.0
        };
        let pw_lfo = if params.lfo_target == LfoTarget::PulseWidth {
            ctx.lfo_val * ctx.smoothed_lfo_depth * 0.35
        } else {
            0.0
        };

        let detune1 = finite_clamp(params.osc1_detune_cents, -2400.0, 2400.0, 0.0);
        let detune2 = finite_clamp(params.osc2_detune_cents, -2400.0, 2400.0, 0.0);
        let f1 = (self.current_hz * 2.0_f32.powf((detune1 + pitch_lfo_cents) / 1200.0))
            .clamp(15.0, ctx.sample_rate * 0.45);
        let f2 = (self.current_hz * 2.0_f32.powf((detune2 + pitch_lfo_cents) / 1200.0))
            .clamp(15.0, ctx.sample_rate * 0.45);

        let dt1 = f1 * ctx.inv_sr;
        let dt2 = f2 * ctx.inv_sr;

        let osc1_mix = finite_clamp(params.osc1_mix, 0.0, 2.0, 1.0);
        let osc2_mix = ctx.smoothed_osc2_mix;
        let s1 = eval_osc_channel(
            params.osc1_waveform,
            &mut self.phase1,
            &mut self.phase_extra_a,
            &mut self.phase_extra_b,
            &mut self.sub_phase1,
            dt1,
            ctx.smoothed_osc1_param,
            pw_lfo,
            ctx.lfo_val,
            ctx.smoothed_lfo_depth,
            self.filter_env_level,
            &mut self.rng_state,
        ) * osc1_mix;
        let s2 = eval_osc_channel(
            params.osc2_waveform,
            &mut self.phase2,
            &mut self.phase2_extra_a,
            &mut self.phase2_extra_b,
            &mut self.sub_phase2,
            dt2,
            ctx.smoothed_osc2_param,
            pw_lfo,
            ctx.lfo_val,
            ctx.smoothed_lfo_depth,
            self.filter_env_level,
            &mut self.rng_state,
        ) * osc2_mix;

        let mix_norm = (osc1_mix + osc2_mix).max(1.0);
        let osc_sum = (s1 + s2) / mix_norm;

        // Filter cutoff: base + key tracking + envelope + accent + LFO
        let key_ratio = (self.current_hz / 261.63).clamp(0.125, 8.0);
        let key_track = finite_clamp(params.key_tracking, 0.0, 1.0, 0.4);
        let key_scale = 1.0 + (key_ratio - 1.0) * key_track;
        let lfo_cutoff_mult = if params.lfo_target == LfoTarget::FilterCutoff {
            1.0 + ctx.lfo_val * ctx.smoothed_lfo_depth * 0.65
        } else {
            1.0
        };
        let env_sweep_hz = if self.accent { 2800.0 } else { 1100.0 } * self.filter_env_level;
        let max_fc = (ctx.sample_rate * 0.44).min(16_000.0);
        let fc = (ctx.smoothed_cutoff * key_scale * lfo_cutoff_mult + env_sweep_hz)
            .clamp(40.0, max_fc);

        // 4-pole zero-delay-feedback (TPT) resonant ladder filter
        let g = (PI * fc * ctx.inv_sr).tan().min(1.5);
        let cap_g = g / (1.0 + g);
        let g2 = cap_g * cap_g;
        let g3 = g2 * cap_g;
        let g4 = g2 * g2;

        let res = ctx.smoothed_q.clamp(0.0, 0.92);
        let k = res * 3.82;
        let feedback_sum = g3 * self.s1 + g2 * self.s2 + cap_g * self.s3 + self.s4;
        let mut u = (osc_sum - k * feedback_sum) / (1.0 + k * g4);
        // Gentle non-linear ladder saturation keeps self-oscillation musical and bounded
        u = (u * 1.15).tanh();

        let v1 = (u - self.s1) * cap_g;
        let y1 = v1 + self.s1;
        self.s1 = flush_denormal(y1 + v1);

        let v2 = (y1 - self.s2) * cap_g;
        let y2 = v2 + self.s2;
        self.s2 = flush_denormal(y2 + v2);

        let v3 = (y2 - self.s3) * cap_g;
        let y3 = v3 + self.s3;
        self.s3 = flush_denormal(y3 + v3);

        let v4 = (y3 - self.s4) * cap_g;
        let y4 = v4 + self.s4;
        self.s4 = flush_denormal(y4 + v4);

        let amp_lfo = if params.lfo_target == LfoTarget::Amp {
            (1.0 - ctx.smoothed_lfo_depth * 0.45 * (0.5 - 0.5 * ctx.lfo_val)).clamp(0.15, 1.0)
        } else {
            1.0
        };

        let accent_gain = if self.accent { 1.18 } else { 1.0 };
        let amp = self.env_level * self.velocity * accent_gain * amp_lfo * 0.42;
        let mono = flush_denormal(y4 * amp);

        let pan_l = ((1.0 - self.pan) * 0.5).clamp(0.0, 1.0).sqrt();
        let pan_r = ((1.0 + self.pan) * 0.5).clamp(0.0, 1.0).sqrt();
        (mono * pan_l, mono * pan_r)
    }
}

#[derive(Debug, Clone, Copy)]
struct SlotFxCtx {
    smoothed_drive_db: f32,
    smoothed_delay_mix: f32,
    smoothed_delay_time_ms: f32,
    smoothed_delay_feedback: f32,
    sample_rate: f32,
    inv_sr: f32,
}

struct SlotFxState {
    delay_l: Box<[f32; DELAY_BUFFER_LEN]>,
    delay_r: Box<[f32; DELAY_BUFFER_LEN]>,
    delay_write_idx: usize,
    delay_fb_lp_l: f32,
    delay_fb_lp_r: f32,
    bitcrush_hold_l: f32,
    bitcrush_hold_r: f32,
    bitcrush_counter: u32,
}

impl SlotFxState {
    fn new() -> Self {
        Self {
            delay_l: alloc_delay_buffer(),
            delay_r: alloc_delay_buffer(),
            delay_write_idx: 0,
            delay_fb_lp_l: 0.0,
            delay_fb_lp_r: 0.0,
            bitcrush_hold_l: 0.0,
            bitcrush_hold_r: 0.0,
            bitcrush_counter: 0,
        }
    }

    #[inline]
    fn process_stereo(
        &mut self,
        in_l: f32,
        in_r: f32,
        params: &SlotSynthParams,
        ctx: &SlotFxCtx,
    ) -> (f32, f32) {
        let mut l = flush_denormal(in_l);
        let mut r = flush_denormal(in_r);

        // 1. Diode Clipper soft saturation
        let drive_db = finite_clamp(ctx.smoothed_drive_db, 0.0, 36.0, 0.0);
        if drive_db > 0.02 {
            let drive_lin = 10.0_f32.powf(drive_db / 20.0);
            let comp = 1.0 / (1.0 + 0.14 * (drive_db / 12.0));
            l = (l * drive_lin + 0.04 * l * l).tanh() * comp;
            r = (r * drive_lin + 0.04 * r * r).tanh() * comp;
        }

        // 2. Bitcrusher (sample-rate reduction + bit quantization)
        let rate_div_f = finite_clamp(params.bitcrush_rate_div, 1.0, 64.0, 1.0);
        let rate_div = (rate_div_f.round() as u32).max(1);
        let bits = finite_clamp(params.bitcrush_bits, 2.0, 16.0, 16.0);
        if rate_div > 1 || bits < 15.8 {
            if self.bitcrush_counter == 0 {
                self.bitcrush_hold_l = l;
                self.bitcrush_hold_r = r;
            }
            self.bitcrush_counter += 1;
            if self.bitcrush_counter >= rate_div {
                self.bitcrush_counter = 0;
            }
            let levels = 2.0_f32.powf(bits - 1.0);
            l = (self.bitcrush_hold_l * levels).round() / levels;
            r = (self.bitcrush_hold_r * levels).round() / levels;
        } else {
            self.bitcrush_counter = 0;
            self.bitcrush_hold_l = l;
            self.bitcrush_hold_r = r;
        }

        // 3. Stereo Ping-Pong Delay (smoothed delay time & feedback)
        let delay_ms = finite_clamp(ctx.smoothed_delay_time_ms, 1.0, 950.0, 220.0);
        let delay_samps = ((delay_ms * 0.001) * ctx.sample_rate)
            .clamp(1.0, (DELAY_BUFFER_LEN - 2) as f32);
        let delay_int = (delay_samps.floor() as usize).clamp(1, DELAY_BUFFER_LEN - 2);
        let frac = (delay_samps - delay_int as f32).clamp(0.0, 1.0);
        let idx0 = (self.delay_write_idx + DELAY_BUFFER_LEN - delay_int) % DELAY_BUFFER_LEN;
        let idx1 = (idx0 + DELAY_BUFFER_LEN - 1) % DELAY_BUFFER_LEN;

        let tap_l = flush_denormal(
            self.delay_l[idx0] + (self.delay_l[idx1] - self.delay_l[idx0]) * frac,
        );
        let tap_r = flush_denormal(
            self.delay_r[idx0] + (self.delay_r[idx1] - self.delay_r[idx0]) * frac,
        );

        let delay_mix = finite_clamp(ctx.smoothed_delay_mix, 0.0, 0.85, 0.0);
        let fb = finite_clamp(ctx.smoothed_delay_feedback, 0.0, 0.88, 0.0);
        if delay_mix > 0.001 || fb > 0.001 {
            // Sample-rate-scaled warm tape damping (~5.5 kHz) on cross-fed ping-pong taps
            let lp_alpha = (1.0 - (-TAU * 5500.0 * ctx.inv_sr).exp()).clamp(0.05, 0.98);
            self.delay_fb_lp_l = flush_denormal(self.delay_fb_lp_l + lp_alpha * (tap_r - self.delay_fb_lp_l));
            self.delay_fb_lp_r = flush_denormal(self.delay_fb_lp_r + lp_alpha * (tap_l - self.delay_fb_lp_r));

            self.delay_l[self.delay_write_idx] = flush_denormal(l + self.delay_fb_lp_l * fb);
            self.delay_r[self.delay_write_idx] = flush_denormal(r + self.delay_fb_lp_r * fb);

            l = l * (1.0 - delay_mix * 0.35) + tap_l * delay_mix;
            r = r * (1.0 - delay_mix * 0.35) + tap_r * delay_mix;
        } else {
            self.delay_fb_lp_l = 0.0;
            self.delay_fb_lp_r = 0.0;
            self.delay_l[self.delay_write_idx] = 0.0;
            self.delay_r[self.delay_write_idx] = 0.0;
        }

        self.delay_write_idx = (self.delay_write_idx + 1) % DELAY_BUFFER_LEN;
        (flush_denormal(l), flush_denormal(r))
    }
}

struct SlotState {
    params: SlotSynthParams,
    smoothed_cutoff: f32,
    smoothed_q: f32,
    smoothed_drive_db: f32,
    smoothed_delay_mix: f32,
    smoothed_osc2_mix: f32,
    smoothed_osc1_param: f32,
    smoothed_osc2_param: f32,
    smoothed_lfo_depth: f32,
    smoothed_delay_time_ms: f32,
    smoothed_delay_feedback: f32,
    smoothed_poly_gain: f32,
    lfo_phase: f32,
    last_note_hz: f32,
    voices: [Voice; VOICES_PER_SLOT],
    fx: SlotFxState,
    env_follower: f32,
}

impl SlotState {
    fn new(slot_idx: usize) -> Self {
        let params = SlotSynthParams::default();
        let spread = if slot_idx == 0 { 0.0 } else { 0.16 };
        let voices = std::array::from_fn(|v| {
            let pan = if spread == 0.0 {
                0.0
            } else {
                let norm = (v as f32 / (VOICES_PER_SLOT - 1) as f32) * 2.0 - 1.0;
                norm * spread
            };
            let seed = 0x1357_2468_u32
                .wrapping_add((slot_idx as u32) * 7919)
                .wrapping_add((v as u32) * 104729);
            Voice::new(seed, pan)
        });

        Self {
            smoothed_cutoff: params.cutoff_hz,
            smoothed_q: params.resonance_q,
            smoothed_drive_db: params.diode_drive_db,
            smoothed_delay_mix: params.delay_mix,
            smoothed_osc2_mix: params.osc2_mix,
            smoothed_osc1_param: params.osc1_param,
            smoothed_osc2_param: params.osc2_param,
            smoothed_lfo_depth: params.lfo_depth,
            smoothed_delay_time_ms: params.delay_time_ms,
            smoothed_delay_feedback: params.delay_feedback,
            smoothed_poly_gain: 0.56,
            params,
            lfo_phase: 0.0,
            last_note_hz: 110.0,
            voices,
            fx: SlotFxState::new(),
            env_follower: 0.0,
        }
    }

    fn trigger_note(
        &mut self,
        hz: f32,
        velocity: f32,
        accent: bool,
        slide: bool,
        gate_secs: f32,
        sample_rate: f32,
    ) {
        let clamped_hz = finite_clamp(hz, 20.0, 18_000.0, 110.0);
        let clamped_vel = finite_clamp(velocity, 0.05, 1.5, 0.8);
        let safe_gate = finite_clamp(gate_secs, 0.01, 10.0, 0.15);
        let gate_samples = (safe_gate * sample_rate).round() as u32;

        // 1. Free voice
        let mut chosen = self.voices.iter().position(|v| !v.active);
        // 2. Otherwise prefer voice in Release with smallest level, or oldest voice
        if chosen.is_none() {
            let mut best_idx = 0usize;
            let mut best_score = f32::MAX;
            for (i, v) in self.voices.iter().enumerate() {
                let release_bonus = if v.env_stage == EnvStage::Release { -10.0 } else { 0.0 };
                let score = release_bonus + v.env_level - (v.age_samples as f32 * 1e-7);
                if score < best_score {
                    best_score = score;
                    best_idx = i;
                }
            }
            chosen = Some(best_idx);
        }

        if let Some(idx) = chosen {
            let v = &mut self.voices[idx];
            let was_idle = !v.active;
            v.active = true;
            v.age_samples = 0;

            if slide && self.last_note_hz > 20.0 {
                v.current_hz = self.last_note_hz;
                v.target_hz = clamped_hz;
                v.slide_active = true;
            } else {
                v.current_hz = clamped_hz;
                v.target_hz = clamped_hz;
                v.slide_active = false;
            }
            self.last_note_hz = clamped_hz;

            // Only reset oscillator & filter state when starting from idle (avoids click on voice steal)
            if was_idle {
                v.phase1 = 0.0;
                v.phase2 = 0.0;
                v.phase_extra_a = 0.33;
                v.phase_extra_b = 0.67;
                v.phase2_extra_a = 0.25;
                v.phase2_extra_b = 0.75;
                v.sub_phase1 = 0.0;
                v.sub_phase2 = 0.0;
                v.s1 = 0.0;
                v.s2 = 0.0;
                v.s3 = 0.0;
                v.s4 = 0.0;
                v.env_level = 0.0;
            }

            v.velocity = clamped_vel;
            v.accent = accent;
            v.gate_samples_remaining = gate_samples;
            v.env_stage = EnvStage::Attack;
            v.filter_env_level = if accent { 1.0 } else { 0.65 };
        }
    }
}

struct BackingEngine {
    bpm: f32,
    root_midi: u8,
    scale: DarkScale,
    intensity: f32,
    half_time: bool,
    // Dark sub-drone state
    drone_phase: f32,
    drone_fifth_phase: f32,
    drone_lp: f32,
    smoothed_level: f32,
}

impl BackingEngine {
    fn new() -> Self {
        Self {
            bpm: 128.0,
            root_midi: 45,
            scale: DarkScale::Hirajoshi,
            intensity: 0.0,
            half_time: false,
            drone_phase: 0.0,
            drone_fifth_phase: 0.0,
            drone_lp: 0.0,
            smoothed_level: 0.0,
        }
    }

    fn trigger_pulse(&mut self, _beat_in_bar: u8, is_half_time: bool) {
        self.half_time = is_half_time;
    }

    #[inline]
    fn process_sample(&mut self, sample_rate: f32, inv_sr: f32) -> (f32, f32, f32) {
        // Strictly a warm dark-scale harmonic sub-drone bed (0.0 when intensity <= 0.12
        // in quiet menus/Studio) so the player's 4-Bar DrumRack owns 100% of the beat.
        let target_norm = if self.intensity.is_finite() && self.intensity > 0.12 {
            ((self.intensity - 0.12) / 0.88).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let level_coeff = 1.0 - (-1.0 / (0.040 * sample_rate)).exp();
        self.smoothed_level = flush_denormal(
            self.smoothed_level + (target_norm - self.smoothed_level) * level_coeff,
        );

        let mut drone_out = 0.0;
        if self.smoothed_level > 1e-4 {
            let root_hz = midi_to_hz(self.root_midi.clamp(24, 60) as f32).min(160.0);
            let fifth_midi = self.scale.quantize_degree(self.root_midi.clamp(24, 60), 4, 0);
            let fifth_hz = midi_to_hz(fifth_midi as f32).min(240.0);

            let dt = root_hz * inv_sr;
            let dt_fifth = fifth_hz * inv_sr;
            self.drone_phase = (self.drone_phase + dt).fract();
            self.drone_fifth_phase = (self.drone_fifth_phase + dt_fifth).fract();

            let saw = (2.0 * self.drone_phase - 1.0) - poly_blep(self.drone_phase, dt);
            let sine = (self.drone_phase * TAU).sin();
            let fifth_sine = (self.drone_fifth_phase * TAU).sin();
            let raw = 0.58 * sine + 0.27 * saw + 0.15 * fifth_sine;

            let drone_alpha = (1.0 - (-TAU * 195.0 * inv_sr).exp()).clamp(0.002, 0.35);
            self.drone_lp = flush_denormal(self.drone_lp + drone_alpha * (raw - self.drone_lp));
            drone_out = self.drone_lp * (self.smoothed_level * 0.085);
        }

        let _ = self.bpm;
        (drone_out, drone_out, 0.0)
    }
}

#[inline(always)]
fn pan_stereo(mono: f32, pan: f32) -> (f32, f32) {
    let pan_l = ((1.0 - pan) * 0.5).clamp(0.0, 1.0).sqrt();
    let pan_r = ((1.0 + pan) * 0.5).clamp(0.0, 1.0).sqrt();
    (mono * pan_l, mono * pan_r)
}

#[inline(always)]
fn step_metallic_bank(phases: &mut [f32; 6], freqs: &[f32; 6], inv_sr: f32) -> f32 {
    let mut sum = 0.0;
    for i in 0..6 {
        let dt = (freqs[i] * inv_sr).min(0.45);
        phases[i] += dt;
        if phases[i] >= 1.0 {
            phases[i] -= 1.0;
        }
        sum += poly_square(phases[i], dt, 0.5);
    }
    sum * (1.0 / 6.0)
}

const HAT_FREQS: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
const CYMBAL_FREQS: [f32; 6] = [280.0, 415.0, 562.0, 745.0, 910.0, 1280.0];

#[derive(Debug, Clone, Copy, Default)]
struct PitchDrumVoice {
    active: bool,
    phase: f32,
    env: f32,
    pitch_env: f32,
    click_env: f32,
    vel: f32,
    elapsed: f32,
}

#[derive(Debug, Clone, Copy, Default)]
struct MetallicVoice {
    active: bool,
    phases: [f32; 6],
    ping_phase: f32,
    env: f32,
    ping_env: f32,
    vel: f32,
    elapsed: f32,
    choking: bool,
    filter_l: Svf2Pole,
    filter_r: Svf2Pole,
}

/// 11-instrument pre-allocated, zero-allocation Berlin Drum Machine (`DrumRack`).
struct DrumRack {
    kick: PitchDrumVoice,
    sub_tom: PitchDrumVoice,
    // Snare
    snare_active: bool,
    snare_phase: f32,
    snare_env: f32,
    snare_noise_env: f32,
    snare_pitch_env: f32,
    snare_vel: f32,
    snare_elapsed: f32,
    snare_bp: Svf2Pole,
    // Hats & cymbals
    closed_hat: MetallicVoice,
    open_hat: MetallicVoice,
    ride: MetallicVoice,
    crash: MetallicVoice,
    // Rimshot
    rim_active: bool,
    rim_phase_lo: f32,
    rim_phase_hi: f32,
    rim_env: f32,
    rim_click_env: f32,
    rim_vel: f32,
    // Cowbell 808
    cow_active: bool,
    cow_phase_a: f32,
    cow_phase_b: f32,
    cow_env: f32,
    cow_snap_env: f32,
    cow_vel: f32,
    cow_bp: Svf2Pole,
    // Clap 909
    clap_active: bool,
    clap_elapsed: f32,
    clap_tail_env: f32,
    clap_vel: f32,
    clap_bp_l: Svf2Pole,
    clap_bp_r: Svf2Pole,
    // Metallic Clank (FM anvil)
    clank_active: bool,
    clank_carrier_phase: f32,
    clank_mod_phase: f32,
    clank_env: f32,
    clank_vel: f32,
    clank_bp: Svf2Pole,
    // Shared noise generators
    rng_a: u32,
    rng_b: u32,
}

impl DrumRack {
    fn new() -> Self {
        Self {
            kick: PitchDrumVoice::default(),
            sub_tom: PitchDrumVoice::default(),
            snare_active: false,
            snare_phase: 0.0,
            snare_env: 0.0,
            snare_noise_env: 0.0,
            snare_pitch_env: 0.0,
            snare_vel: 0.0,
            snare_elapsed: 0.0,
            snare_bp: Svf2Pole::default(),
            closed_hat: MetallicVoice::default(),
            open_hat: MetallicVoice::default(),
            ride: MetallicVoice::default(),
            crash: MetallicVoice::default(),
            rim_active: false,
            rim_phase_lo: 0.0,
            rim_phase_hi: 0.0,
            rim_env: 0.0,
            rim_click_env: 0.0,
            rim_vel: 0.0,
            cow_active: false,
            cow_phase_a: 0.0,
            cow_phase_b: 0.0,
            cow_env: 0.0,
            cow_snap_env: 0.0,
            cow_vel: 0.0,
            cow_bp: Svf2Pole::default(),
            clap_active: false,
            clap_elapsed: 0.0,
            clap_tail_env: 0.0,
            clap_vel: 0.0,
            clap_bp_l: Svf2Pole::default(),
            clap_bp_r: Svf2Pole::default(),
            clank_active: false,
            clank_carrier_phase: 0.0,
            clank_mod_phase: 0.0,
            clank_env: 0.0,
            clank_vel: 0.0,
            clank_bp: Svf2Pole::default(),
            rng_a: 0xBADC_0FFE,
            rng_b: 0xFACE_B00C,
        }
    }

    fn trigger(&mut self, instrument: DrumInstrument, velocity: f32) {
        let vel = finite_clamp(velocity, 0.05, 1.5, 0.9);
        match instrument {
            DrumInstrument::Kick => {
                self.kick.active = true;
                self.kick.phase = 0.0;
                self.kick.env = 1.0;
                self.kick.pitch_env = 1.0;
                self.kick.click_env = 1.0;
                self.kick.vel = vel;
                self.kick.elapsed = 0.0;
            }
            DrumInstrument::Snare => {
                self.snare_active = true;
                self.snare_phase = 0.0;
                self.snare_env = 1.0;
                self.snare_noise_env = 1.0;
                self.snare_pitch_env = 1.0;
                self.snare_vel = vel;
                self.snare_elapsed = 0.0;
            }
            DrumInstrument::ClosedHat => {
                self.closed_hat.active = true;
                self.closed_hat.env = 1.0;
                self.closed_hat.vel = vel;
                self.closed_hat.elapsed = 0.0;
                self.closed_hat.choking = false;
                // Cleanly choke open hi-hat
                if self.open_hat.active {
                    self.open_hat.choking = true;
                }
            }
            DrumInstrument::OpenHat => {
                self.open_hat.active = true;
                self.open_hat.env = 1.0;
                self.open_hat.vel = vel;
                self.open_hat.elapsed = 0.0;
                self.open_hat.choking = false;
            }
            DrumInstrument::Rimshot => {
                self.rim_active = true;
                self.rim_phase_lo = 0.0;
                self.rim_phase_hi = 0.0;
                self.rim_env = 1.0;
                self.rim_click_env = 1.0;
                self.rim_vel = vel;
            }
            DrumInstrument::Cowbell808 => {
                self.cow_active = true;
                self.cow_phase_a = 0.0;
                self.cow_phase_b = 0.0;
                self.cow_env = 1.0;
                self.cow_snap_env = 1.0;
                self.cow_vel = vel;
            }
            DrumInstrument::Clap909 => {
                self.clap_active = true;
                self.clap_elapsed = 0.0;
                self.clap_tail_env = 1.0;
                self.clap_vel = vel;
            }
            DrumInstrument::RideCymbal => {
                self.ride.active = true;
                self.ride.env = 1.0;
                self.ride.ping_env = 1.0;
                self.ride.ping_phase = 0.0;
                self.ride.vel = vel;
                self.ride.elapsed = 0.0;
            }
            DrumInstrument::CrashCymbal => {
                self.crash.active = true;
                self.crash.env = 1.0;
                self.crash.vel = vel;
                self.crash.elapsed = 0.0;
            }
            DrumInstrument::MetallicClank => {
                self.clank_active = true;
                self.clank_carrier_phase = 0.0;
                self.clank_mod_phase = 0.0;
                self.clank_env = 1.0;
                self.clank_vel = vel;
            }
            DrumInstrument::SubTom808 => {
                self.sub_tom.active = true;
                self.sub_tom.phase = 0.0;
                self.sub_tom.env = 1.0;
                self.sub_tom.pitch_env = 1.0;
                self.sub_tom.vel = vel;
                self.sub_tom.elapsed = 0.0;
            }
        }
    }

    #[inline]
    fn process_sample(&mut self, sample_rate: f32, inv_sr: f32) -> (f32, f32, f32) {
        let mut out_l = 0.0_f32;
        let mut out_r = 0.0_f32;
        let mut sidechain = 0.0_f32;

        // 1. Berlin 909/808 Kick (165 Hz -> 44 Hz + click + warm saturation)
        if self.kick.active {
            let sweep_hz = 44.0 + 121.0 * self.kick.pitch_env;
            self.kick.phase = (self.kick.phase + sweep_hz * inv_sr).fract();
            let atk = (self.kick.elapsed * 2000.0).min(1.0);
            let body = (self.kick.phase * TAU).sin() * self.kick.env;
            let click_noise = xorshift32(&mut self.rng_a);
            let click = ((self.kick.phase * TAU * 4.5).sin() * 0.65 + click_noise * 0.35)
                * self.kick.click_env
                * 0.36;
            let s = ((body * 1.45 + click) * atk).tanh() * 0.56 * self.kick.vel;
            out_l += s;
            out_r += s;
            sidechain = sidechain.max(self.kick.env * self.kick.vel.min(1.0));

            self.kick.elapsed += inv_sr;
            self.kick.pitch_env =
                flush_denormal(self.kick.pitch_env * (-1.0 / (0.036 * sample_rate)).exp());
            self.kick.click_env =
                flush_denormal(self.kick.click_env * (-1.0 / (0.0018 * sample_rate)).exp());
            self.kick.env =
                flush_denormal(self.kick.env * (-1.0 / (0.165 * sample_rate)).exp());
            if self.kick.env < 1e-4 {
                self.kick.active = false;
                self.kick.env = 0.0;
            }
        }

        // 2. Analog Snare (195 Hz -> 120 Hz body + 1850 Hz band-passed noise)
        if self.snare_active {
            let body_hz = 120.0 + 75.0 * self.snare_pitch_env;
            self.snare_phase = (self.snare_phase + body_hz * inv_sr).fract();
            let body = (self.snare_phase * TAU).sin() * self.snare_env * 0.62;
            let raw_noise = xorshift32(&mut self.rng_a);
            let bp_noise =
                self.snare_bp
                    .process_bp(raw_noise, 1850.0, 1.25, sample_rate, inv_sr);
            let atk = (self.snare_elapsed * 2000.0).min(1.0);
            let s = ((body + bp_noise * self.snare_noise_env * 0.90) * atk).tanh()
                * 0.48
                * self.snare_vel;
            out_l += s;
            out_r += s;

            self.snare_elapsed += inv_sr;
            self.snare_pitch_env =
                flush_denormal(self.snare_pitch_env * (-1.0 / (0.025 * sample_rate)).exp());
            self.snare_env =
                flush_denormal(self.snare_env * (-1.0 / (0.072 * sample_rate)).exp());
            self.snare_noise_env =
                flush_denormal(self.snare_noise_env * (-1.0 / (0.125 * sample_rate)).exp());
            if self.snare_noise_env < 1e-4 && self.snare_env < 1e-4 {
                self.snare_active = false;
            }
        }

        // 3. Closed Hi-Hat (6-osc metallic + noise, HP ~6.8 kHz, 35 ms decay)
        if self.closed_hat.active {
            let metal = step_metallic_bank(&mut self.closed_hat.phases, &HAT_FREQS, inv_sr);
            let raw = metal * 0.72 + xorshift32(&mut self.rng_a) * 0.35;
            let hp = self
                .closed_hat
                .filter_l
                .process_hp(raw, 6800.0, 0.85, sample_rate, inv_sr);
            let atk = (self.closed_hat.elapsed * 2000.0).min(1.0);
            let mono = hp * self.closed_hat.env * atk * 0.32 * self.closed_hat.vel;
            let (l, r) = pan_stereo(mono, 0.16);
            out_l += l;
            out_r += r;

            self.closed_hat.elapsed += inv_sr;
            self.closed_hat.env =
                flush_denormal(self.closed_hat.env * (-1.0 / (0.035 * sample_rate)).exp());
            if self.closed_hat.env < 1e-4 {
                self.closed_hat.active = false;
            }
        }

        // 4. Open Hi-Hat (same shimmer, 260 ms decay, choked cleanly by ClosedHat)
        if self.open_hat.active {
            let metal = step_metallic_bank(&mut self.open_hat.phases, &HAT_FREQS, inv_sr);
            let raw = metal * 0.72 + xorshift32(&mut self.rng_b) * 0.35;
            let hp = self
                .open_hat
                .filter_l
                .process_hp(raw, 6400.0, 0.85, sample_rate, inv_sr);
            let atk = (self.open_hat.elapsed * 1400.0).min(1.0);
            let mono = hp * self.open_hat.env * atk * 0.30 * self.open_hat.vel;
            let (l, r) = pan_stereo(mono, 0.22);
            out_l += l;
            out_r += r;

            self.open_hat.elapsed += inv_sr;
            let tau = if self.open_hat.choking { 0.003 } else { 0.260 };
            self.open_hat.env =
                flush_denormal(self.open_hat.env * (-1.0 / (tau * sample_rate)).exp());
            if self.open_hat.env < 1e-4 {
                self.open_hat.active = false;
                self.open_hat.choking = false;
            }
        }

        // 5. Rimshot (450 Hz + 1650 Hz woody resonant knock)
        if self.rim_active {
            self.rim_phase_lo = (self.rim_phase_lo + 450.0 * inv_sr).fract();
            self.rim_phase_hi = (self.rim_phase_hi + 1650.0 * inv_sr).fract();
            let lo = (self.rim_phase_lo * TAU).sin();
            let hi = (self.rim_phase_hi * TAU).sin();
            let click = xorshift32(&mut self.rng_a) * self.rim_click_env * 0.35;
            let mono = ((0.55 * lo + 0.45 * hi) * self.rim_env + click).tanh()
                * 0.44
                * self.rim_vel;
            let (l, r) = pan_stereo(mono, -0.16);
            out_l += l;
            out_r += r;

            self.rim_click_env =
                flush_denormal(self.rim_click_env * (-1.0 / (0.003 * sample_rate)).exp());
            self.rim_env =
                flush_denormal(self.rim_env * (-1.0 / (0.032 * sample_rate)).exp());
            if self.rim_env < 1e-4 {
                self.rim_active = false;
            }
        }

        // 6. 808 Cowbell (540 Hz + 800 Hz square oscillators through 760 Hz band-pass)
        if self.cow_active {
            let dt_a = (540.0 * inv_sr).min(0.45);
            let dt_b = (800.0 * inv_sr).min(0.45);
            self.cow_phase_a = (self.cow_phase_a + dt_a).fract();
            self.cow_phase_b = (self.cow_phase_b + dt_b).fract();
            let raw = poly_square(self.cow_phase_a, dt_a, 0.5) * 0.5
                + poly_square(self.cow_phase_b, dt_b, 0.5) * 0.5;
            let bp = self
                .cow_bp
                .process_bp(raw, 760.0, 2.2, sample_rate, inv_sr);
            let env = 0.65 * self.cow_snap_env + 0.35 * self.cow_env;
            let mono = (bp * env * 1.35).tanh() * 0.38 * self.cow_vel;
            let (l, r) = pan_stereo(mono, -0.12);
            out_l += l;
            out_r += r;

            self.cow_snap_env =
                flush_denormal(self.cow_snap_env * (-1.0 / (0.018 * sample_rate)).exp());
            self.cow_env =
                flush_denormal(self.cow_env * (-1.0 / (0.140 * sample_rate)).exp());
            if self.cow_env < 1e-4 {
                self.cow_active = false;
            }
        }

        // 7. 909 Clap (triple micro-burst 0 / 11 / 22 ms + diffused tail)
        if self.clap_active {
            let t = self.clap_elapsed;
            let burst_env = if t < 0.033 {
                let local_t = t % 0.011;
                (-local_t / 0.0042).exp()
            } else {
                0.0
            };
            let tail_gate = if t >= 0.022 { 0.42 } else { 0.12 };
            let env = (burst_env + self.clap_tail_env * tail_gate).min(1.25);
            let nl = xorshift32(&mut self.rng_a);
            let nr = xorshift32(&mut self.rng_b);
            let bpl = self
                .clap_bp_l
                .process_bp(nl, 1250.0, 1.55, sample_rate, inv_sr);
            let bpr = self
                .clap_bp_r
                .process_bp(nr, 1290.0, 1.55, sample_rate, inv_sr);
            out_l += (bpl * env * 1.1).tanh() * 0.42 * self.clap_vel;
            out_r += (bpr * env * 1.1).tanh() * 0.42 * self.clap_vel;

            self.clap_elapsed += inv_sr;
            if t >= 0.022 {
                self.clap_tail_env =
                    flush_denormal(self.clap_tail_env * (-1.0 / (0.175 * sample_rate)).exp());
            }
            if t > 0.035 && self.clap_tail_env < 1e-4 {
                self.clap_active = false;
            }
        }

        // 8. Ride Cymbal (shimmering metallic HP + bell ping, 550 ms decay)
        if self.ride.active {
            let metal = step_metallic_bank(&mut self.ride.phases, &CYMBAL_FREQS, inv_sr);
            self.ride.ping_phase = (self.ride.ping_phase + 3150.0 * inv_sr).fract();
            let ping = (self.ride.ping_phase * TAU).sin() * self.ride.ping_env * 0.35;
            let raw = metal * 0.65 + xorshift32(&mut self.rng_a) * 0.25;
            let hp = self
                .ride
                .filter_l
                .process_hp(raw, 4200.0, 0.85, sample_rate, inv_sr);
            let atk = (self.ride.elapsed * 800.0).min(1.0);
            let mono = (hp * self.ride.env + ping) * atk * 0.28 * self.ride.vel;
            let (l, r) = pan_stereo(mono, 0.26);
            out_l += l;
            out_r += r;

            self.ride.elapsed += inv_sr;
            self.ride.ping_env =
                flush_denormal(self.ride.ping_env * (-1.0 / (0.095 * sample_rate)).exp());
            self.ride.env =
                flush_denormal(self.ride.env * (-1.0 / (0.550 * sample_rate)).exp());
            if self.ride.env < 1e-4 {
                self.ride.active = false;
            }
        }

        // 9. Crash Cymbal (wide stereo metallic/noise splash, 900 ms explosive decay)
        if self.crash.active {
            let metal = step_metallic_bank(&mut self.crash.phases, &CYMBAL_FREQS, inv_sr);
            let raw_l = metal * 0.55 + xorshift32(&mut self.rng_a) * 0.55;
            let raw_r = metal * 0.55 + xorshift32(&mut self.rng_b) * 0.55;
            let hp_l = self
                .crash
                .filter_l
                .process_hp(raw_l, 3400.0, 0.78, sample_rate, inv_sr);
            let hp_r = self
                .crash
                .filter_r
                .process_hp(raw_r, 3550.0, 0.78, sample_rate, inv_sr);
            let atk = (self.crash.elapsed * 450.0).min(1.0);
            let gain = self.crash.env * atk * 0.32 * self.crash.vel;
            out_l += (hp_l * gain).tanh() * 0.85;
            out_r += (hp_r * gain).tanh() * 0.85;

            self.crash.elapsed += inv_sr;
            self.crash.env =
                flush_denormal(self.crash.env * (-1.0 / (0.900 * sample_rate)).exp());
            if self.crash.env < 1e-4 {
                self.crash.active = false;
            }
        }

        // 10. Metallic Clank (Berlin industrial FM anvil 1 : 1.414 + resonant ring)
        if self.clank_active {
            self.clank_carrier_phase = (self.clank_carrier_phase + 290.0 * inv_sr).fract();
            self.clank_mod_phase = (self.clank_mod_phase + (290.0 * 1.414) * inv_sr).fract();
            let mod_val = (self.clank_mod_phase * TAU).sin();
            let fm_idx = 3.8 * self.clank_env + 0.8;
            let fm = ((self.clank_carrier_phase * TAU) + fm_idx * mod_val).sin();
            let ring = self
                .clank_bp
                .process_bp(fm, 1180.0, 3.5, sample_rate, inv_sr);
            let mono = ((fm * 0.45 + ring * 0.65) * self.clank_env * 1.25).tanh()
                * 0.38
                * self.clank_vel;
            let (l, r) = pan_stereo(mono, -0.22);
            out_l += l;
            out_r += r;

            self.clank_env =
                flush_denormal(self.clank_env * (-1.0 / (0.260 * sample_rate)).exp());
            if self.clank_env < 1e-4 {
                self.clank_active = false;
            }
        }

        // 11. Sub-Tom 808 (125 Hz -> 58 Hz deep booming floor tom)
        if self.sub_tom.active {
            let sweep_hz = 58.0 + 67.0 * self.sub_tom.pitch_env;
            self.sub_tom.phase = (self.sub_tom.phase + sweep_hz * inv_sr).fract();
            let atk = (self.sub_tom.elapsed * 1600.0).min(1.0);
            let body = (self.sub_tom.phase * TAU).sin() * self.sub_tom.env * atk;
            let s = (body * 1.35).tanh() * 0.50 * self.sub_tom.vel;
            out_l += s;
            out_r += s;
            sidechain = sidechain.max(self.sub_tom.env * 0.5 * self.sub_tom.vel.min(1.0));

            self.sub_tom.elapsed += inv_sr;
            self.sub_tom.pitch_env =
                flush_denormal(self.sub_tom.pitch_env * (-1.0 / (0.055 * sample_rate)).exp());
            self.sub_tom.env =
                flush_denormal(self.sub_tom.env * (-1.0 / (0.310 * sample_rate)).exp());
            if self.sub_tom.env < 1e-4 {
                self.sub_tom.active = false;
            }
        }

        (
            flush_denormal(out_l * 0.50),
            flush_denormal(out_r * 0.50),
            sidechain,
        )
    }
}

/// Subtle filtered pink-noise Berlin rain + warm Hirajoshi dark pad bed for Main Menu & Studio.
struct AmbienceEngine {
    active: bool,
    target_rain_level: f32,
    smoothed_env: f32,
    smoothed_rain: f32,
    pink_l: [f32; 3],
    pink_r: [f32; 3],
    rain_filter_l: Svf2Pole,
    rain_filter_r: Svf2Pole,
    pad_phases: [f32; 3],
    pad_lfo_phase: f32,
    pad_lp: f32,
    rng_l: u32,
    rng_r: u32,
}

impl AmbienceEngine {
    fn new() -> Self {
        Self {
            active: false,
            target_rain_level: 0.45,
            smoothed_env: 0.0,
            smoothed_rain: 0.45,
            pink_l: [0.0; 3],
            pink_r: [0.0; 3],
            rain_filter_l: Svf2Pole::default(),
            rain_filter_r: Svf2Pole::default(),
            pad_phases: [0.0, 0.33, 0.67],
            pad_lfo_phase: 0.0,
            pad_lp: 0.0,
            rng_l: 0x3141_5926,
            rng_r: 0x2718_2818,
        }
    }

    #[inline]
    fn pink_step(state: &mut [f32; 3], white: f32) -> f32 {
        state[0] = flush_denormal(0.99765 * state[0] + white * 0.0990460);
        state[1] = flush_denormal(0.96300 * state[1] + white * 0.2965164);
        state[2] = flush_denormal(0.57000 * state[2] + white * 1.0526913);
        (state[0] + state[1] + state[2] + white * 0.1848) * 0.15
    }

    #[inline]
    fn process_sample(&mut self, sample_rate: f32, inv_sr: f32) -> (f32, f32, f32, f32) {
        let tgt_env = if self.active { 1.0 } else { 0.0 };
        let env_coeff = 1.0 - (-1.0 / (0.140 * sample_rate)).exp();
        self.smoothed_env = flush_denormal(self.smoothed_env + (tgt_env - self.smoothed_env) * env_coeff);
        self.smoothed_rain =
            flush_denormal(self.smoothed_rain + (self.target_rain_level - self.smoothed_rain) * env_coeff);

        if self.smoothed_env < 1e-4 {
            return (0.0, 0.0, 0.0, 0.0);
        }

        // 1. Berlin street rain (filtered stereo pink/brown noise)
        let wl = xorshift32(&mut self.rng_l);
        let wr = xorshift32(&mut self.rng_r);
        let pl = Self::pink_step(&mut self.pink_l, wl);
        let pr = Self::pink_step(&mut self.pink_r, wr);
        let rain_l = self
            .rain_filter_l
            .process_bp(pl, 950.0, 0.65, sample_rate, inv_sr)
            * 0.065
            * self.smoothed_rain;
        let rain_r = self
            .rain_filter_r
            .process_bp(pr, 990.0, 0.65, sample_rate, inv_sr)
            * 0.065
            * self.smoothed_rain;

        // 2. Soft Hirajoshi dark pad bed (A2 = 110 Hz, E3 = 164.81 Hz, F3 = 174.61 Hz)
        const PAD_HZ: [f32; 3] = [110.0, 164.81, 174.61];
        self.pad_lfo_phase = (self.pad_lfo_phase + 0.14 * inv_sr).fract();
        let breath = 0.65 + 0.35 * (self.pad_lfo_phase * TAU).sin();
        let mut pad_raw = 0.0;
        for (i, &hz) in PAD_HZ.iter().enumerate() {
            self.pad_phases[i] = (self.pad_phases[i] + hz * inv_sr).fract();
            let p = self.pad_phases[i];
            let sine = (p * TAU).sin();
            let tri = 1.0 - 4.0 * (p - 0.5).abs();
            pad_raw += 0.7 * sine + 0.3 * tri;
        }
        pad_raw *= 1.0 / 3.0;
        let lp_fc = 320.0 + 180.0 * breath;
        let lp_alpha = (1.0 - (-TAU * lp_fc * inv_sr).exp()).clamp(0.002, 0.4);
        self.pad_lp = flush_denormal(self.pad_lp + lp_alpha * (pad_raw - self.pad_lp));
        let pad_out = self.pad_lp * 0.048 * breath * self.smoothed_env;

        (
            flush_denormal(rain_l * self.smoothed_env),
            flush_denormal(rain_r * self.smoothed_env),
            flush_denormal(pad_out),
            flush_denormal(pad_out),
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct SfxVoice {
    active: bool,
    kind: DspSfx,
    elapsed_secs: f32,
    duration_secs: f32,
    phase_a: f32,
    phase_b: f32,
    rng: u32,
}

impl SfxVoice {
    fn new(seed: u32) -> Self {
        Self {
            active: false,
            kind: DspSfx::Dash,
            elapsed_secs: 0.0,
            duration_secs: 0.1,
            phase_a: 0.0,
            phase_b: 0.0,
            rng: seed.max(1),
        }
    }

    fn trigger(&mut self, kind: DspSfx) {
        self.active = true;
        self.kind = kind;
        self.elapsed_secs = 0.0;
        self.phase_a = 0.0;
        self.phase_b = 0.0;
        self.duration_secs = match kind {
            DspSfx::Dash => 0.14,
            DspSfx::ParrySuccess => 0.28,
            DspSfx::ShieldBreak => 0.34,
            DspSfx::GateBreach => 0.45,
            DspSfx::EnemyDown => 0.24,
            DspSfx::PlayerHit => 0.22,
            DspSfx::DropOverload => 0.55,
            DspSfx::PickupCartridge => 0.38,
            DspSfx::ZoneClear => 0.72,
            DspSfx::PylonEmp => 0.36,
            DspSfx::CrateBreak => 0.22,
            DspSfx::UpgradeBuy => 0.28,
            DspSfx::RankFanfare => 0.78,
            DspSfx::MidBossPhase => 0.62,
        };
    }

    #[inline]
    fn process_sample(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let t = (self.elapsed_secs / self.duration_secs).clamp(0.0, 1.0);
        let env = (1.0 - t).powf(1.8);
        let atk = (self.elapsed_secs * 250.0).min(1.0);
        let gain = env * atk;

        let (freq_a, freq_b, noise_mix, tone_mix) = match self.kind {
            DspSfx::Dash => (680.0 - 440.0 * t, 140.0, 0.45, 0.55),
            DspSfx::ParrySuccess => (1320.0 + 440.0 * (1.0 - t), 1980.0, 0.10, 0.90),
            DspSfx::ShieldBreak => (280.0 - 180.0 * t, 540.0 * (1.0 - t), 0.55, 0.55),
            DspSfx::GateBreach => (110.0 + 330.0 * t, 220.0 + 660.0 * t, 0.25, 0.85),
            DspSfx::EnemyDown => (320.0 - 250.0 * t, 160.0 - 110.0 * t, 0.35, 0.75),
            DspSfx::PlayerHit => (150.0 - 90.0 * t, 95.0, 0.60, 0.50),
            DspSfx::DropOverload => (90.0 + 60.0 * (1.0 - t), 180.0 - 120.0 * t, 0.35, 0.85),
            DspSfx::PickupCartridge => {
                let step = if t < 0.33 { 523.25 } else if t < 0.66 { 659.25 } else { 783.99 };
                (step, step * 1.5, 0.05, 0.95)
            }
            DspSfx::ZoneClear => {
                let step = if t < 0.25 {
                    440.0
                } else if t < 0.50 {
                    523.25
                } else if t < 0.75 {
                    659.25
                } else {
                    880.0
                };
                (step, step * 1.25, 0.05, 0.95)
            }
            DspSfx::PylonEmp => (1480.0 - 1260.0 * t, 740.0 - 620.0 * t, 0.30, 0.80),
            DspSfx::CrateBreak => (240.0 - 165.0 * t, 110.0, 0.65, 0.45),
            DspSfx::UpgradeBuy => {
                let step = if t < 0.45 { 587.33 } else { 880.0 };
                (step, step * 1.5, 0.04, 0.96)
            }
            DspSfx::RankFanfare => {
                let step = if t < 0.25 {
                    440.0
                } else if t < 0.50 {
                    493.88
                } else if t < 0.75 {
                    659.25
                } else {
                    880.0
                };
                (step, step * 2.0, 0.05, 0.95)
            }
            DspSfx::MidBossPhase => (110.0 - 55.0 * t, 155.56 + 110.0 * t, 0.35, 0.80),
        };

        self.phase_a = (self.phase_a + freq_a.max(25.0) * inv_sr).fract();
        self.phase_b = (self.phase_b + freq_b.max(25.0) * inv_sr).fract();

        let tone = ((self.phase_a * TAU).sin() + 0.5 * (self.phase_b * TAU).sin()) * tone_mix;
        let noise = xorshift32(&mut self.rng) * noise_mix;
        let sample = (tone + noise) * gain * 0.22;

        self.elapsed_secs += inv_sr;
        if self.elapsed_secs >= self.duration_secs {
            self.active = false;
        }
        (sample, sample)
    }
}

/// Hard real-time, fixed-topology, zero-allocation KRAFTWERK synthesizer core.
pub struct SynthEngineCore {
    sample_rate: f32,
    inv_sr: f32,
    slide_coeff: f32,
    smooth_coeff: f32,
    channel_smooth_coeff: f32,
    muffle_smooth_coeff: f32,
    slots: [SlotState; NUM_SLOTS],
    backing: BackingEngine,
    drum_rack: DrumRack,
    ambience: AmbienceEngine,
    sfx_pool: [SfxVoice; MAX_SFX_VOICES],
    sfx_cursor: usize,

    // Live 1-8 Channel Stems (15 ms click-free crossfade; Stems 5-8 reserved)
    target_channel_gain: [f32; 8],
    smoothed_channel_gain: [f32; 8],

    // 4 independent smoothed volume buses + Pause Muffle + perceptual EQ/limiter
    target_master_vol: f32,
    smoothed_master_vol: f32,
    target_synth_vol: f32,
    smoothed_synth_vol: f32,
    target_music_vol: f32,
    smoothed_music_vol: f32,
    target_sfx_vol: f32,
    smoothed_sfx_vol: f32,

    target_muffle_cutoff: f32,
    smoothed_muffle_cutoff: f32,
    muffle_filter_l: Svf2Pole,
    muffle_filter_r: Svf2Pole,

    sidechain_env: f32,
    comp_env: f32,
    shelf_lp_l: f32,
    shelf_lp_r: f32,

    // Pre-allocated FFT & visual telemetry state
    fft: Arc<dyn Fft<f32>>,
    fft_input_ring: [f32; FFT_SIZE],
    fft_buffer: [Complex<f32>; FFT_SIZE],
    fft_scratch: Box<[Complex<f32>]>,
    hann_window: [f32; FFT_SIZE],
    fft_write_pos: usize,

    waveform_ring: [f32; WAVEFORM_SAMPLES],
    waveform_write_pos: usize,
    waveform_decim: u8,

    // Time-domain multi-band energy followers (accurate down to 20 Hz!)
    sub_lp1: f32,
    sub_lp2: f32,
    mid_lp: f32,
    sub_energy_env: f32,
    mid_energy_env: f32,
    high_energy_env: f32,
    rms_accum: f32,
    channel_sq_accum: [f32; 4],
    peak_transient_env: f32,
    latest_fft_bins: [f32; FFT_BINS],
}

impl SynthEngineCore {
    /// Allocates and initializes the complete fixed-topology DSP engine for `sample_rate`.
    ///
    /// All memory (32 voices, 4 stereo delay lines, DrumRack, SFX pool, and `rustfft` buffers)
    /// is allocated here so [`SynthEngineCore::process_block`] performs zero allocations.
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() {
            sample_rate.clamp(8_000.0, 192_000.0)
        } else {
            48_000.0
        };
        let inv_sr = 1.0 / sr;
        let slide_coeff = 1.0 - (-1.0 / (0.055 * sr)).exp();
        let smooth_coeff = 1.0 - (-1.0 / (0.005 * sr)).exp();
        let channel_smooth_coeff = 1.0 - (-1.0 / (0.015 * sr)).exp();
        let muffle_smooth_coeff = 1.0 - (-1.0 / (0.025 * sr)).exp();

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let scratch_len = fft.get_inplace_scratch_len();
        let fft_scratch = vec![Complex::new(0.0_f32, 0.0_f32); scratch_len].into_boxed_slice();

        let mut hann_window = [0.0_f32; FFT_SIZE];
        for (i, w) in hann_window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (TAU * i as f32 / (FFT_SIZE - 1) as f32).cos());
        }

        let slots = std::array::from_fn(SlotState::new);
        let sfx_pool = std::array::from_fn(|i| SfxVoice::new(0xCAFE_0001_u32 + i as u32 * 97));

        Self {
            sample_rate: sr,
            inv_sr,
            slide_coeff,
            smooth_coeff,
            channel_smooth_coeff,
            muffle_smooth_coeff,
            slots,
            backing: BackingEngine::new(),
            drum_rack: DrumRack::new(),
            ambience: AmbienceEngine::new(),
            sfx_pool,
            sfx_cursor: 0,
            target_channel_gain: [1.0; 8],
            smoothed_channel_gain: [1.0; 8],
            target_master_vol: 0.85,
            smoothed_master_vol: 0.85,
            target_synth_vol: 1.0,
            smoothed_synth_vol: 1.0,
            target_music_vol: 1.0,
            smoothed_music_vol: 1.0,
            target_sfx_vol: 1.0,
            smoothed_sfx_vol: 1.0,
            target_muffle_cutoff: 18_000.0,
            smoothed_muffle_cutoff: 18_000.0,
            muffle_filter_l: Svf2Pole::default(),
            muffle_filter_r: Svf2Pole::default(),
            sidechain_env: 0.0,
            comp_env: 0.0,
            shelf_lp_l: 0.0,
            shelf_lp_r: 0.0,
            fft,
            fft_input_ring: [0.0; FFT_SIZE],
            fft_buffer: [Complex::new(0.0, 0.0); FFT_SIZE],
            fft_scratch,
            hann_window,
            fft_write_pos: 0,
            waveform_ring: [0.0; WAVEFORM_SAMPLES],
            waveform_write_pos: 0,
            waveform_decim: 0,
            sub_lp1: 0.0,
            sub_lp2: 0.0,
            mid_lp: 0.0,
            sub_energy_env: 0.0,
            mid_energy_env: 0.0,
            high_energy_env: 0.0,
            rms_accum: 0.0,
            channel_sq_accum: [0.0; 4],
            peak_transient_env: 0.0,
            latest_fft_bins: [0.0; FFT_BINS],
        }
    }

    /// Returns the configured sample rate in Hz.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    #[inline]
    fn handle_message(&mut self, msg: DspMessage) {
        match msg {
            DspMessage::TriggerNote {
                slot,
                hz,
                velocity,
                accent,
                slide,
                gate_secs,
            } => {
                if let Some(s) = self.slots.get_mut(slot as usize) {
                    s.trigger_note(hz, velocity, accent, slide, gate_secs, self.sample_rate);
                    if slot == 3 {
                        // Percussion slot transient feeds sidechain & transient envelope cleanly
                        self.sidechain_env = self.sidechain_env.max(0.45);
                        self.peak_transient_env = self.peak_transient_env.max(0.85);
                    }
                }
            }
            DspMessage::TriggerDrum {
                instrument,
                velocity,
            } => {
                let vel = finite_clamp(velocity, 0.05, 1.5, 0.9);
                self.drum_rack.trigger(instrument, vel);
                let vel_norm = vel.min(1.0);
                match instrument {
                    DrumInstrument::Kick => {
                        self.sidechain_env = self.sidechain_env.max(0.75 * vel_norm);
                        self.peak_transient_env = self.peak_transient_env.max(0.90 * vel_norm);
                    }
                    DrumInstrument::SubTom808 => {
                        self.sidechain_env = self.sidechain_env.max(0.50 * vel_norm);
                        self.peak_transient_env = self.peak_transient_env.max(0.78 * vel_norm);
                    }
                    DrumInstrument::Snare
                    | DrumInstrument::Clap909
                    | DrumInstrument::CrashCymbal => {
                        self.peak_transient_env = self.peak_transient_env.max(0.80 * vel_norm);
                    }
                    _ => {
                        self.peak_transient_env = self.peak_transient_env.max(0.55 * vel_norm);
                    }
                }
            }
            DspMessage::UpdateSlotParams { slot, params } => {
                if let Some(s) = self.slots.get_mut(slot as usize) {
                    if s.params.osc1_waveform != params.osc1_waveform {
                        s.smoothed_osc1_param = params.osc1_param;
                    }
                    if s.params.osc2_waveform != params.osc2_waveform {
                        s.smoothed_osc2_param = params.osc2_param;
                    }
                    s.params = params;
                }
            }
            DspMessage::SetZoneMusic {
                bpm,
                root_midi,
                scale,
                intensity,
                half_time,
            } => {
                self.backing.bpm = if bpm.is_finite() { bpm.clamp(60.0, 220.0) } else { 128.0 };
                self.backing.root_midi = root_midi;
                self.backing.scale = scale;
                self.backing.intensity = if intensity.is_finite() {
                    intensity.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.backing.half_time = half_time;
            }
            DspMessage::BackingPulse {
                beat_in_bar,
                is_half_time,
            } => {
                self.backing.trigger_pulse(beat_in_bar, is_half_time);
            }
            DspMessage::Sfx(kind) => {
                let idx = self
                    .sfx_pool
                    .iter()
                    .position(|v| !v.active)
                    .unwrap_or_else(|| {
                        let cur = self.sfx_cursor;
                        self.sfx_cursor = (self.sfx_cursor + 1) % MAX_SFX_VOICES;
                        cur
                    });
                self.sfx_pool[idx].trigger(kind);
            }
            DspMessage::SetMasterVolume(vol) => {
                if vol.is_finite() {
                    self.target_master_vol = vol.clamp(0.0, 1.5);
                }
            }
            DspMessage::SetMixVolumes {
                master,
                synth,
                music,
                sfx,
            } => {
                if master.is_finite() {
                    self.target_master_vol = master.clamp(0.0, 1.5);
                }
                if synth.is_finite() {
                    self.target_synth_vol = synth.clamp(0.0, 1.5);
                }
                if music.is_finite() {
                    self.target_music_vol = music.clamp(0.0, 1.5);
                }
                if sfx.is_finite() {
                    self.target_sfx_vol = sfx.clamp(0.0, 1.5);
                }
            }
            DspMessage::SetPauseMuffle(paused) => {
                self.target_muffle_cutoff = if paused { 420.0 } else { 18_000.0 };
            }
            DspMessage::SetAmbience { active, rain_level } => {
                self.ambience.active = active;
                self.ambience.target_rain_level = finite_clamp(rain_level, 0.0, 1.0, 0.45);
            }
            DspMessage::SetChannelActive { channel, active } => {
                if let Some(tgt) = self.target_channel_gain.get_mut(channel as usize) {
                    *tgt = if active { 1.0 } else { 0.0 };
                }
            }
            DspMessage::SetChannelMask(mask) => {
                for (ch, tgt) in self.target_channel_gain.iter_mut().enumerate() {
                    *tgt = if ((mask >> ch) & 1) != 0 { 1.0 } else { 0.0 };
                }
            }
        }
    }

    #[inline]
    fn analyze_and_publish(&mut self, telemetry_in: &mut triple_buffer::Input<AudioTelemetry>) {
        // Window + forward FFT (zero heap allocations via pre-allocated scratch)
        for i in 0..FFT_SIZE {
            self.fft_buffer[i] = Complex::new(self.fft_input_ring[i] * self.hann_window[i], 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.fft_buffer, &mut self.fft_scratch);

        // Log-scaled magnitude spectrum capped to <=22.05 kHz across 64 display buckets
        let norm = 1.0 / (FFT_SIZE as f32 * 0.35);
        let max_bin = (22_050.0 / (0.5 * self.sample_rate)).min(1.0) * (FFT_SIZE / 2 - 1) as f32;
        let span = (max_bin - 0.5).max(0.5);
        for k in 0..FFT_BINS {
            let frac = k as f32 / (FFT_BINS - 1) as f32;
            let bin_f = 0.5 + span * (frac.powf(1.65));
            let b0 = (bin_f.floor() as usize).min(FFT_SIZE / 2 - 1);
            let b1 = (b0 + 1).min(FFT_SIZE / 2 - 1);
            let t = bin_f - b0 as f32;
            let mag0 = self.fft_buffer[b0].norm() * norm;
            let mag1 = self.fft_buffer[b1].norm() * norm;
            let mag = mag0 + (mag1 - mag0) * t;
            let db_norm = ((20.0 * (mag + 1e-5).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
            self.latest_fft_bins[k] =
                flush_denormal(self.latest_fft_bins[k] * 0.45 + db_norm * 0.55);
        }

        let rms_level = (self.rms_accum / FFT_SIZE as f32).sqrt().clamp(0.0, 1.0);
        self.rms_accum = 0.0;

        let inv_fft_n = 1.0 / FFT_SIZE as f32;
        let mut channel_rms = [0.0_f32; 4];
        for (i, dst) in channel_rms.iter_mut().enumerate() {
            *dst = (self.channel_sq_accum[i] * inv_fft_n).sqrt().clamp(0.0, 1.0);
            self.channel_sq_accum[i] = 0.0;
        }

        let mut ordered_wave = [0.0_f32; WAVEFORM_SAMPLES];
        for (i, dst) in ordered_wave.iter_mut().enumerate() {
            let idx = (self.waveform_write_pos + i) % WAVEFORM_SAMPLES;
            *dst = self.waveform_ring[idx];
        }

        let telemetry = AudioTelemetry {
            waveform: ordered_wave,
            fft_bins: self.latest_fft_bins,
            rms_level,
            peak_transient: self.peak_transient_env.clamp(0.0, 1.0),
            sub_bass_energy: (self.sub_energy_env.sqrt() * 2.4).clamp(0.0, 1.0),
            mid_energy: (self.mid_energy_env.sqrt() * 2.4).clamp(0.0, 1.0),
            high_energy: (self.high_energy_env.sqrt() * 2.8).clamp(0.0, 1.0),
            slot_envelopes: [
                self.slots[0].env_follower.clamp(0.0, 1.0),
                self.slots[1].env_follower.clamp(0.0, 1.0),
                self.slots[2].env_follower.clamp(0.0, 1.0),
                self.slots[3].env_follower.clamp(0.0, 1.0),
            ],
            beat_energy: channel_rms[3],
            pad_energy: channel_rms[2],
            channel_rms,
        };
        telemetry_in.write(telemetry);
    }

    /// Renders an interleaved audio block while draining lock-free DSP commands and
    /// publishing visual telemetry every 256 samples.
    ///
    /// **Real-Time Invariant:** Zero heap allocations, zero mutexes, zero syscalls, zero panics.
    pub fn process_block(
        &mut self,
        out_interleaved: &mut [f32],
        channels: usize,
        rx: &mut rtrb::Consumer<DspMessage>,
        telemetry_in: &mut triple_buffer::Input<AudioTelemetry>,
    ) {
        if channels == 0 || out_interleaved.is_empty() {
            return;
        }

        // Drain all pending lock-free messages
        while let Ok(msg) = rx.pop() {
            self.handle_message(msg);
        }

        let frame_count = out_interleaved.len() / channels;
        // Sample-rate-scaled 1-pole filter & envelope coefficients
        let sub_alpha = (1.0 - (-TAU * 120.0 * self.inv_sr).exp()).clamp(0.001, 0.35);
        let mid_alpha = (1.0 - (-TAU * 2500.0 * self.inv_sr).exp()).clamp(0.01, 0.65);
        let shelf_alpha = (1.0 - (-TAU * 4200.0 * self.inv_sr).exp()).clamp(0.05, 0.75);
        let energy_decay = (-1.0 / (0.0026 * self.sample_rate)).exp();
        let energy_attack = 1.0 - energy_decay;
        let env_decay = (-1.0 / (0.045 * self.sample_rate)).exp();
        let peak_decay = (-1.0 / (0.080 * self.sample_rate)).exp();
        let sc_decay = (-1.0 / (0.110 * self.sample_rate)).exp();
        let comp_atk = 1.0 - (-1.0 / (0.003 * self.sample_rate)).exp();
        let comp_rel = 1.0 - (-1.0 / (0.080 * self.sample_rate)).exp();

        for frame_idx in 0..frame_count {
            self.smoothed_master_vol = flush_denormal(
                self.smoothed_master_vol
                    + (self.target_master_vol - self.smoothed_master_vol) * self.smooth_coeff,
            );
            self.smoothed_synth_vol = flush_denormal(
                self.smoothed_synth_vol
                    + (self.target_synth_vol - self.smoothed_synth_vol) * self.smooth_coeff,
            );
            self.smoothed_music_vol = flush_denormal(
                self.smoothed_music_vol
                    + (self.target_music_vol - self.smoothed_music_vol) * self.smooth_coeff,
            );
            self.smoothed_sfx_vol = flush_denormal(
                self.smoothed_sfx_vol
                    + (self.target_sfx_vol - self.smoothed_sfx_vol) * self.smooth_coeff,
            );
            self.smoothed_muffle_cutoff = flush_denormal(
                self.smoothed_muffle_cutoff
                    + (self.target_muffle_cutoff - self.smoothed_muffle_cutoff)
                        * self.muffle_smooth_coeff,
            );

            for i in 0..8 {
                self.smoothed_channel_gain[i] = flush_denormal(
                    self.smoothed_channel_gain[i]
                        + (self.target_channel_gain[i] - self.smoothed_channel_gain[i])
                            * self.channel_smooth_coeff,
                );
            }
            let g_lead = self.smoothed_channel_gain[0];
            let g_bass = self.smoothed_channel_gain[1];
            let g_pads = self.smoothed_channel_gain[2];
            let g_beat = self.smoothed_channel_gain[3];

            // Oscillators/drums/backing keep advancing continuously while muted for click-free re-entry
            let (raw_back_l, raw_back_r, kick_sc) =
                self.backing.process_sample(self.sample_rate, self.inv_sr);
            let (raw_drum_l, raw_drum_r, drum_sc) =
                self.drum_rack.process_sample(self.sample_rate, self.inv_sr);
            let (rain_l, rain_r, raw_amb_pad_l, raw_amb_pad_r) =
                self.ambience.process_sample(self.sample_rate, self.inv_sr);

            let back_l = raw_back_l * g_bass;
            let back_r = raw_back_r * g_bass;
            let drum_l = raw_drum_l * g_beat;
            let drum_r = raw_drum_r * g_beat;
            let amb_pad_l = raw_amb_pad_l * g_pads;
            let amb_pad_r = raw_amb_pad_r * g_pads;
            let amb_l = rain_l + amb_pad_l;
            let amb_r = rain_r + amb_pad_r;

            self.sidechain_env = flush_denormal(
                (self.sidechain_env * sc_decay)
                    .max(kick_sc * g_bass * 0.75)
                    .max(drum_sc * g_beat * 0.75),
            );
            let pad_duck = 1.0 - 0.32 * self.sidechain_env;

            // Music / Drum / Ambience bus with optional Pause 2-pole Low-Pass Muffle
            let music_raw_l = back_l + drum_l + amb_l;
            let music_raw_r = back_r + drum_r + amb_r;
            let (music_l, music_r) = if self.smoothed_muffle_cutoff < 17_500.0 {
                let ml = self.muffle_filter_l.process_lp(
                    music_raw_l,
                    self.smoothed_muffle_cutoff,
                    FRAC_1_SQRT_2,
                    self.sample_rate,
                    self.inv_sr,
                );
                let mr = self.muffle_filter_r.process_lp(
                    music_raw_r,
                    self.smoothed_muffle_cutoff,
                    FRAC_1_SQRT_2,
                    self.sample_rate,
                    self.inv_sr,
                );
                (ml, mr)
            } else {
                // Keep filter state gently tracking so engaging pause has zero pop
                let _ = self.muffle_filter_l.process_lp(
                    music_raw_l,
                    18_000.0,
                    FRAC_1_SQRT_2,
                    self.sample_rate,
                    self.inv_sr,
                );
                let _ = self.muffle_filter_r.process_lp(
                    music_raw_r,
                    18_000.0,
                    FRAC_1_SQRT_2,
                    self.sample_rate,
                    self.inv_sr,
                );
                (music_raw_l, music_raw_r)
            };

            let mut synth_l = 0.0_f32;
            let mut synth_r = 0.0_f32;
            let mut slot_out_mono = [0.0_f32; NUM_SLOTS];

            for slot_idx in 0..NUM_SLOTS {
                let slot = &mut self.slots[slot_idx];
                let tgt_cutoff = finite_clamp(slot.params.cutoff_hz, 40.0, 16_000.0, 1600.0);
                let tgt_q = finite_clamp(slot.params.resonance_q, 0.0, 0.92, 0.45);
                let tgt_drive = finite_clamp(slot.params.diode_drive_db, 0.0, 36.0, 0.0);
                let tgt_delay_mix = finite_clamp(slot.params.delay_mix, 0.0, 0.85, 0.0);
                let tgt_osc2_mix = finite_clamp(slot.params.osc2_mix, 0.0, 2.0, 0.35);
                let tgt_osc1_param = finite_clamp(slot.params.osc1_param, 0.0, 100.0, 0.5);
                let tgt_osc2_param = finite_clamp(slot.params.osc2_param, 0.0, 100.0, 0.5);
                let tgt_lfo_depth = finite_clamp(slot.params.lfo_depth, 0.0, 1.0, 0.12);
                let tgt_delay_ms = finite_clamp(slot.params.delay_time_ms, 1.0, 950.0, 220.0);
                let tgt_delay_fb = finite_clamp(slot.params.delay_feedback, 0.0, 0.88, 0.0);

                slot.smoothed_cutoff = flush_denormal(
                    slot.smoothed_cutoff + (tgt_cutoff - slot.smoothed_cutoff) * self.smooth_coeff,
                );
                slot.smoothed_q = flush_denormal(
                    slot.smoothed_q + (tgt_q - slot.smoothed_q) * self.smooth_coeff,
                );
                slot.smoothed_drive_db = flush_denormal(
                    slot.smoothed_drive_db + (tgt_drive - slot.smoothed_drive_db) * self.smooth_coeff,
                );
                slot.smoothed_delay_mix = flush_denormal(
                    slot.smoothed_delay_mix
                        + (tgt_delay_mix - slot.smoothed_delay_mix) * self.smooth_coeff,
                );
                slot.smoothed_osc2_mix = flush_denormal(
                    slot.smoothed_osc2_mix
                        + (tgt_osc2_mix - slot.smoothed_osc2_mix) * self.smooth_coeff,
                );
                slot.smoothed_osc1_param = flush_denormal(
                    slot.smoothed_osc1_param
                        + (tgt_osc1_param - slot.smoothed_osc1_param) * self.smooth_coeff,
                );
                slot.smoothed_osc2_param = flush_denormal(
                    slot.smoothed_osc2_param
                        + (tgt_osc2_param - slot.smoothed_osc2_param) * self.smooth_coeff,
                );
                slot.smoothed_lfo_depth = flush_denormal(
                    slot.smoothed_lfo_depth
                        + (tgt_lfo_depth - slot.smoothed_lfo_depth) * self.smooth_coeff,
                );
                slot.smoothed_delay_time_ms = flush_denormal(
                    slot.smoothed_delay_time_ms
                        + (tgt_delay_ms - slot.smoothed_delay_time_ms) * self.smooth_coeff,
                );
                slot.smoothed_delay_feedback = flush_denormal(
                    slot.smoothed_delay_feedback
                        + (tgt_delay_fb - slot.smoothed_delay_feedback) * self.smooth_coeff,
                );

                let lfo_rate = finite_clamp(slot.params.lfo_rate_hz, 0.05, 40.0, 3.0);
                slot.lfo_phase += lfo_rate * self.inv_sr;
                if slot.lfo_phase >= 1.0 {
                    slot.lfo_phase -= 1.0;
                }
                let lfo_val = (slot.lfo_phase * TAU).sin();

                let voice_ctx = VoiceRenderCtx {
                    smoothed_cutoff: slot.smoothed_cutoff,
                    smoothed_q: slot.smoothed_q,
                    smoothed_osc2_mix: slot.smoothed_osc2_mix,
                    smoothed_osc1_param: slot.smoothed_osc1_param,
                    smoothed_osc2_param: slot.smoothed_osc2_param,
                    smoothed_lfo_depth: slot.smoothed_lfo_depth,
                    lfo_val,
                    sample_rate: self.sample_rate,
                    inv_sr: self.inv_sr,
                    slide_coeff: self.slide_coeff,
                };
                let mut slot_l = 0.0;
                let mut slot_r = 0.0;
                let mut active_count = 0u32;
                for v in &mut slot.voices {
                    if v.active {
                        active_count += 1;
                        let (vl, vr) = v.process_sample(&slot.params, &voice_ctx);
                        slot_l += vl;
                        slot_r += vr;
                    }
                }
                let target_poly_gain = 0.56 / (1.0 + 0.35 * active_count.saturating_sub(1) as f32);
                slot.smoothed_poly_gain = flush_denormal(
                    slot.smoothed_poly_gain
                        + (target_poly_gain - slot.smoothed_poly_gain) * self.channel_smooth_coeff,
                );
                slot_l *= slot.smoothed_poly_gain;
                slot_r *= slot.smoothed_poly_gain;

                let fx_ctx = SlotFxCtx {
                    smoothed_drive_db: slot.smoothed_drive_db,
                    smoothed_delay_mix: slot.smoothed_delay_mix,
                    smoothed_delay_time_ms: slot.smoothed_delay_time_ms,
                    smoothed_delay_feedback: slot.smoothed_delay_feedback,
                    sample_rate: self.sample_rate,
                    inv_sr: self.inv_sr,
                };
                let (fx_l, fx_r) = slot.fx.process_stereo(slot_l, slot_r, &slot.params, &fx_ctx);

                // PadTexture (slot 2) ducks cleanly under kick/percussion transients;
                // apply post-FX channel stem gain so delay/filter tails crossfade cleanly.
                let duck = if slot_idx == 2 { pad_duck } else { 1.0 };
                let ch_gain = match slot_idx {
                    0 => g_bass,
                    1 => g_lead,
                    2 => g_pads,
                    _ => g_beat,
                };
                let out_l = fx_l * duck * ch_gain;
                let out_r = fx_r * duck * ch_gain;

                let slot_peak = (out_l.abs() + out_r.abs()) * 0.5;
                slot.env_follower = flush_denormal(
                    (slot.env_follower * env_decay).max((slot_peak * self.smoothed_synth_vol).min(1.0)),
                );

                slot_out_mono[slot_idx] = 0.5 * (out_l + out_r);
                synth_l += out_l;
                synth_r += out_r;
            }

            // Per-channel RMS energy accumulation (Lead, Bass, Pads, Beat) — zero allocation
            let lead_m = slot_out_mono[1] * self.smoothed_synth_vol;
            let bass_m = slot_out_mono[0] * self.smoothed_synth_vol
                + 0.5 * (back_l + back_r) * self.smoothed_music_vol;
            let pads_m = slot_out_mono[2] * self.smoothed_synth_vol
                + 0.5 * (amb_pad_l + amb_pad_r) * self.smoothed_music_vol;
            let beat_m = slot_out_mono[3] * self.smoothed_synth_vol
                + 0.5 * (drum_l + drum_r) * self.smoothed_music_vol;
            self.channel_sq_accum[0] += lead_m * lead_m;
            self.channel_sq_accum[1] += bass_m * bass_m;
            self.channel_sq_accum[2] += pads_m * pads_m;
            self.channel_sq_accum[3] += beat_m * beat_m;

            // Procedural SFX pool
            let mut sfx_l = 0.0_f32;
            let mut sfx_r = 0.0_f32;
            for sfx in &mut self.sfx_pool {
                if sfx.active {
                    let (sl, sr) = sfx.process_sample(self.inv_sr);
                    sfx_l += sl;
                    sfx_r += sr;
                }
            }

            // Sum independent smoothed buses
            let mix_l = synth_l * self.smoothed_synth_vol
                + music_l * self.smoothed_music_vol
                + sfx_l * self.smoothed_sfx_vol;
            let mix_r = synth_r * self.smoothed_synth_vol
                + music_r * self.smoothed_music_vol
                + sfx_r * self.smoothed_sfx_vol;

            // Transparent high-shelf tamer (-2.5 dB above ~4.2 kHz prevents harsh 3-5 kHz fizz)
            self.shelf_lp_l = flush_denormal(self.shelf_lp_l + shelf_alpha * (mix_l - self.shelf_lp_l));
            self.shelf_lp_r = flush_denormal(self.shelf_lp_r + shelf_alpha * (mix_r - self.shelf_lp_r));
            let tamed_l = mix_l - 0.25 * (mix_l - self.shelf_lp_l);
            let tamed_r = mix_r - 0.25 * (mix_r - self.shelf_lp_r);

            // Soft-knee stereo bus compressor (threshold 0.62, 4:1, 3 ms atk / 80 ms rel)
            // before the 0.95 safety tanh ceiling to prevent multi-bus clipping.
            const CEILING: f32 = 0.95;
            const COMP_THRESH: f32 = 0.62;
            const COMP_KNEE: f32 = 0.14;
            let mut pre_l = tamed_l * self.smoothed_master_vol;
            let mut pre_r = tamed_r * self.smoothed_master_vol;

            let peak = pre_l.abs().max(pre_r.abs());
            let comp_coeff = if peak > self.comp_env { comp_atk } else { comp_rel };
            self.comp_env = flush_denormal(self.comp_env + (peak - self.comp_env) * comp_coeff);
            let comp_gain = if self.comp_env > COMP_THRESH - COMP_KNEE {
                let over = self.comp_env - (COMP_THRESH - COMP_KNEE);
                let knee_end = 2.0 * COMP_KNEE;
                let compressed_over = if self.comp_env < COMP_THRESH + COMP_KNEE {
                    let t = over / knee_end;
                    over - 0.75 * 0.5 * knee_end * t * t
                } else {
                    COMP_KNEE + (self.comp_env - COMP_THRESH) * 0.25
                };
                let target_level = (COMP_THRESH - COMP_KNEE) + compressed_over;
                (target_level / self.comp_env.max(1e-6)).clamp(0.15, 1.0)
            } else {
                1.0
            };
            pre_l *= comp_gain;
            pre_r *= comp_gain;

            let mut out_l = CEILING * (pre_l / CEILING).tanh();
            let mut out_r = CEILING * (pre_r / CEILING).tanh();
            if !out_l.is_finite() {
                out_l = 0.0;
            }
            if !out_r.is_finite() {
                out_r = 0.0;
            }
            out_l = out_l.clamp(-0.99, 0.99);
            out_r = out_r.clamp(-0.99, 0.99);

            // Write interleaved output frame
            let base = frame_idx * channels;
            match channels {
                1 => {
                    out_interleaved[base] = 0.5 * (out_l + out_r);
                }
                2 => {
                    out_interleaved[base] = out_l;
                    out_interleaved[base + 1] = out_r;
                }
                _ => {
                    out_interleaved[base] = out_l;
                    out_interleaved[base + 1] = out_r;
                    for ch in 2..channels {
                        out_interleaved[base + ch] = 0.0;
                    }
                }
            }

            // Visual telemetry extraction (zero heap allocations)
            let mono = 0.5 * (out_l + out_r);
            self.rms_accum += mono * mono;
            self.peak_transient_env =
                flush_denormal((self.peak_transient_env * peak_decay).max(mono.abs()));

            // 2-pole sub-bass (0..120 Hz) + mid/high band followers
            self.sub_lp1 = flush_denormal(self.sub_lp1 + sub_alpha * (mono - self.sub_lp1));
            self.sub_lp2 = flush_denormal(self.sub_lp2 + sub_alpha * (self.sub_lp1 - self.sub_lp2));
            self.mid_lp = flush_denormal(self.mid_lp + mid_alpha * (mono - self.mid_lp));

            let sub_sq = self.sub_lp2 * self.sub_lp2;
            let mid_band = self.mid_lp - self.sub_lp2;
            let high_band = mono - self.mid_lp;
            self.sub_energy_env =
                flush_denormal(self.sub_energy_env * energy_decay + sub_sq * energy_attack);
            self.mid_energy_env = flush_denormal(
                self.mid_energy_env * energy_decay + (mid_band * mid_band) * energy_attack,
            );
            self.high_energy_env = flush_denormal(
                self.high_energy_env * energy_decay + (high_band * high_band) * energy_attack,
            );

            self.waveform_decim = self.waveform_decim.wrapping_add(1);
            if self.waveform_decim & 1 == 0 {
                self.waveform_ring[self.waveform_write_pos] = mono;
                self.waveform_write_pos = (self.waveform_write_pos + 1) % WAVEFORM_SAMPLES;
            }

            self.fft_input_ring[self.fft_write_pos] = mono;
            self.fft_write_pos += 1;
            if self.fft_write_pos >= FFT_SIZE {
                self.fft_write_pos = 0;
                self.analyze_and_publish(telemetry_in);
            }
        }
    }
}
