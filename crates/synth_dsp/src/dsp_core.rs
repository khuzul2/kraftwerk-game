//! Pre-allocated, fixed-topology, zero-allocation real-time synthesizer engine.
//!
//! Architecture (ADR-001):
//! - 4 Portable Rack slots × 8 polyphonic voices = 32 pre-allocated voices.
//! - Per-voice PolyBLEP oscillators, TB-303 slide, 4-pole ZDF ladder filter, ADSR, LFO.
//! - Per-slot FX bus: Diode Clipper, Bitcrusher, pre-allocated Stereo Ping-Pong Delay.
//! - Berlin techno backing generator (kick, dark sub-drone, hi-hat) synced to `BackingPulse`.
//! - Fixed-pool procedural SFX synthesizer for all [`DspSfx`] gameplay events.
//! - Perceptual mastering bus (sidechain ducking, high-shelf tamer, brickwall `tanh` limiter).
//! - Pre-allocated 256-point `rustfft` analyzer publishing [`AudioTelemetry`] wait-free.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use game_data::{DarkScale, LfoTarget, Waveform, midi_to_hz};
use rustfft::{Fft, FftPlanner, num_complex::Complex};

use crate::params::{DspMessage, DspSfx, SlotSynthParams};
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
fn waveform_pw(w: Waveform) -> f32 {
    match w {
        Waveform::Square { pulse_width } => finite_clamp(pulse_width, 0.05, 0.95, 0.5),
        _ => 0.5,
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

#[inline(always)]
fn eval_osc(
    waveform: Waveform,
    phase: f32,
    dt: f32,
    smoothed_pw: f32,
    pw_mod: f32,
    rng: &mut u32,
) -> f32 {
    match waveform {
        Waveform::Sine => (phase * TAU).sin(),
        Waveform::Sawtooth => (2.0 * phase - 1.0) - poly_blep(phase, dt),
        Waveform::Square { .. } => {
            let pw = (smoothed_pw + pw_mod).clamp(0.05, 0.95);
            let raw = if phase < pw { 1.0 } else { -1.0 };
            let mut shifted = phase - pw;
            if shifted < 0.0 {
                shifted += 1.0;
            }
            raw + poly_blep(phase, dt) - poly_blep(shifted, dt)
        }
        Waveform::Noise => xorshift32(rng),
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
    smoothed_osc1_pw: f32,
    smoothed_osc2_pw: f32,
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

        if !self.phase1.is_finite() {
            self.phase1 = 0.0;
        }
        if !self.phase2.is_finite() {
            self.phase2 = 0.0;
        }
        self.phase1 += dt1;
        if self.phase1 >= 1.0 {
            self.phase1 -= 1.0;
        }
        self.phase2 += dt2;
        if self.phase2 >= 1.0 {
            self.phase2 -= 1.0;
        }

        let osc1_mix = finite_clamp(params.osc1_mix, 0.0, 2.0, 1.0);
        let osc2_mix = ctx.smoothed_osc2_mix;
        let s1 = eval_osc(
            params.osc1_waveform,
            self.phase1,
            dt1,
            ctx.smoothed_osc1_pw,
            pw_lfo,
            &mut self.rng_state,
        ) * osc1_mix;
        let s2 = eval_osc(
            params.osc2_waveform,
            self.phase2,
            dt2,
            ctx.smoothed_osc2_pw,
            pw_lfo,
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
    smoothed_osc1_pw: f32,
    smoothed_osc2_pw: f32,
    smoothed_lfo_depth: f32,
    smoothed_delay_time_ms: f32,
    smoothed_delay_feedback: f32,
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
            smoothed_osc1_pw: waveform_pw(params.osc1_waveform),
            smoothed_osc2_pw: waveform_pw(params.osc2_waveform),
            smoothed_lfo_depth: params.lfo_depth,
            smoothed_delay_time_ms: params.delay_time_ms,
            smoothed_delay_feedback: params.delay_feedback,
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
    // Kick state
    kick_active: bool,
    kick_phase: f32,
    kick_env: f32,
    kick_pitch_env: f32,
    // Hi-hat state
    hat_env: f32,
    hat_hp_prev: f32,
    hat_hp_in_prev: f32,
    // Dark sub-drone state
    drone_phase: f32,
    drone_lp: f32,
    rng_state: u32,
}

impl BackingEngine {
    fn new() -> Self {
        Self {
            bpm: 128.0,
            root_midi: 45,
            scale: DarkScale::Hirajoshi,
            intensity: 0.0,
            half_time: false,
            kick_active: false,
            kick_phase: 0.0,
            kick_env: 0.0,
            kick_pitch_env: 0.0,
            hat_env: 0.0,
            hat_hp_prev: 0.0,
            hat_hp_in_prev: 0.0,
            drone_phase: 0.0,
            drone_lp: 0.0,
            rng_state: 0xDEAD_BEEF,
        }
    }

    fn trigger_pulse(&mut self, beat_in_bar: u8, is_half_time: bool) {
        self.half_time = is_half_time;
        let kick_hit = if is_half_time {
            beat_in_bar.is_multiple_of(2)
        } else {
            true
        };
        if kick_hit {
            self.kick_active = true;
            self.kick_phase = 0.0;
            self.kick_env = 1.0;
            self.kick_pitch_env = 1.0;
        }
        if !is_half_time || beat_in_bar % 2 == 1 {
            self.hat_env = 0.45 + 0.35 * self.intensity.clamp(0.0, 1.0);
        }
    }

    #[inline]
    fn process_sample(&mut self, sample_rate: f32, inv_sr: f32) -> (f32, f32, f32) {
        let mut kick_out = 0.0;
        let mut kick_sidechain = 0.0;

        if self.kick_active {
            let sweep_hz = 46.0 + 98.0 * self.kick_pitch_env;
            self.kick_phase += sweep_hz * inv_sr;
            if self.kick_phase >= 1.0 {
                self.kick_phase -= 1.0;
            }
            let body = (self.kick_phase * TAU).sin();
            kick_out = (body * self.kick_env * 1.25).tanh() * 0.38;
            kick_sidechain = self.kick_env;

            let pitch_decay = (-1.0 / (0.042 * sample_rate)).exp();
            let amp_decay = (-1.0 / (0.145 * sample_rate)).exp();
            self.kick_pitch_env = flush_denormal(self.kick_pitch_env * pitch_decay);
            self.kick_env = flush_denormal(self.kick_env * amp_decay);
            if self.kick_env < 1e-4 {
                self.kick_active = false;
                self.kick_env = 0.0;
            }
        }

        // Crisp Berlin offbeat / pulse hi-hat (sample-rate-scaled HP ~1.25 kHz)
        let mut hat_out = 0.0;
        if self.hat_env > 1e-4 && self.intensity > 0.01 {
            let noise = xorshift32(&mut self.rng_state);
            let hp_alpha = (-TAU * 1250.0 * inv_sr).exp().clamp(0.4, 0.96);
            let hp = hp_alpha * (self.hat_hp_prev + noise - self.hat_hp_in_prev);
            self.hat_hp_in_prev = noise;
            self.hat_hp_prev = flush_denormal(hp);
            hat_out = hp * self.hat_env * self.intensity.clamp(0.0, 1.0) * 0.09;
            let hat_decay = (-1.0 / (0.028 * sample_rate)).exp();
            self.hat_env = flush_denormal(self.hat_env * hat_decay);
        }

        // Subtle dark root sub-drone scaled by zone intensity (sample-rate-scaled LP ~195 Hz)
        let mut drone_out = 0.0;
        if self.intensity > 0.02 {
            let root_hz = midi_to_hz(self.root_midi.clamp(24, 60) as f32).min(160.0);
            let dt = root_hz * inv_sr;
            self.drone_phase += dt;
            if self.drone_phase >= 1.0 {
                self.drone_phase -= 1.0;
            }
            let saw = (2.0 * self.drone_phase - 1.0) - poly_blep(self.drone_phase, dt);
            let sine = (self.drone_phase * TAU).sin();
            let raw = 0.65 * sine + 0.35 * saw;
            let drone_alpha = (1.0 - (-TAU * 195.0 * inv_sr).exp()).clamp(0.002, 0.35);
            self.drone_lp = flush_denormal(self.drone_lp + drone_alpha * (raw - self.drone_lp));
            let level = (self.intensity.clamp(0.0, 1.0) * 0.09) * (1.0 - 0.55 * kick_sidechain);
            drone_out = self.drone_lp * level;
        }

        let _ = (self.bpm, self.scale);
        let sum = kick_out + hat_out + drone_out;
        (sum, sum, kick_sidechain)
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
    slots: [SlotState; NUM_SLOTS],
    backing: BackingEngine,
    sfx_pool: [SfxVoice; MAX_SFX_VOICES],
    sfx_cursor: usize,

    // Master bus & perceptual EQ/limiter
    target_master_volume: f32,
    smoothed_master_volume: f32,
    sidechain_env: f32,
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
    peak_transient_env: f32,
    latest_fft_bins: [f32; FFT_BINS],
}

impl SynthEngineCore {
    /// Allocates and initializes the complete fixed-topology DSP engine for `sample_rate`.
    ///
    /// All memory (32 voices, 4 stereo delay lines, SFX pool, and `rustfft` buffers)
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
            slots,
            backing: BackingEngine::new(),
            sfx_pool,
            sfx_cursor: 0,
            target_master_volume: 0.85,
            smoothed_master_volume: 0.85,
            sidechain_env: 0.0,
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
            DspMessage::UpdateSlotParams { slot, params } => {
                if let Some(s) = self.slots.get_mut(slot as usize) {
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
                    self.target_master_volume = vol.clamp(0.0, 1.5);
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

        for frame_idx in 0..frame_count {
            self.smoothed_master_volume = flush_denormal(
                self.smoothed_master_volume
                    + (self.target_master_volume - self.smoothed_master_volume) * self.smooth_coeff,
            );

            let (back_l, back_r, kick_sc) = self.backing.process_sample(self.sample_rate, self.inv_sr);
            self.sidechain_env =
                flush_denormal((self.sidechain_env * sc_decay).max(kick_sc * 0.75));
            let pad_duck = 1.0 - 0.32 * self.sidechain_env;

            let mut mix_l = back_l;
            let mut mix_r = back_r;

            for slot_idx in 0..NUM_SLOTS {
                let slot = &mut self.slots[slot_idx];
                let tgt_cutoff = finite_clamp(slot.params.cutoff_hz, 40.0, 16_000.0, 1600.0);
                let tgt_q = finite_clamp(slot.params.resonance_q, 0.0, 0.92, 0.45);
                let tgt_drive = finite_clamp(slot.params.diode_drive_db, 0.0, 36.0, 0.0);
                let tgt_delay_mix = finite_clamp(slot.params.delay_mix, 0.0, 0.85, 0.0);
                let tgt_osc2_mix = finite_clamp(slot.params.osc2_mix, 0.0, 2.0, 0.35);
                let tgt_osc1_pw = waveform_pw(slot.params.osc1_waveform);
                let tgt_osc2_pw = waveform_pw(slot.params.osc2_waveform);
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
                slot.smoothed_osc1_pw = flush_denormal(
                    slot.smoothed_osc1_pw
                        + (tgt_osc1_pw - slot.smoothed_osc1_pw) * self.smooth_coeff,
                );
                slot.smoothed_osc2_pw = flush_denormal(
                    slot.smoothed_osc2_pw
                        + (tgt_osc2_pw - slot.smoothed_osc2_pw) * self.smooth_coeff,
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
                    smoothed_osc1_pw: slot.smoothed_osc1_pw,
                    smoothed_osc2_pw: slot.smoothed_osc2_pw,
                    smoothed_lfo_depth: slot.smoothed_lfo_depth,
                    lfo_val,
                    sample_rate: self.sample_rate,
                    inv_sr: self.inv_sr,
                    slide_coeff: self.slide_coeff,
                };
                let mut slot_l = 0.0;
                let mut slot_r = 0.0;
                for v in &mut slot.voices {
                    if v.active {
                        let (vl, vr) = v.process_sample(&slot.params, &voice_ctx);
                        slot_l += vl;
                        slot_r += vr;
                    }
                }

                let fx_ctx = SlotFxCtx {
                    smoothed_drive_db: slot.smoothed_drive_db,
                    smoothed_delay_mix: slot.smoothed_delay_mix,
                    smoothed_delay_time_ms: slot.smoothed_delay_time_ms,
                    smoothed_delay_feedback: slot.smoothed_delay_feedback,
                    sample_rate: self.sample_rate,
                    inv_sr: self.inv_sr,
                };
                let (fx_l, fx_r) = slot.fx.process_stereo(slot_l, slot_r, &slot.params, &fx_ctx);

                // PadTexture (slot 2) ducks cleanly under kick/percussion transients
                let duck = if slot_idx == 2 { pad_duck } else { 1.0 };
                let out_l = fx_l * duck;
                let out_r = fx_r * duck;

                let slot_peak = (out_l.abs() + out_r.abs()) * 0.5;
                slot.env_follower = flush_denormal(
                    (slot.env_follower * env_decay).max(slot_peak.min(1.0)),
                );

                mix_l += out_l;
                mix_r += out_r;
            }

            // Procedural SFX pool
            for sfx in &mut self.sfx_pool {
                if sfx.active {
                    let (sl, sr) = sfx.process_sample(self.inv_sr);
                    mix_l += sl;
                    mix_r += sr;
                }
            }

            // Transparent high-shelf tamer (-2.5 dB above ~4.2 kHz prevents harsh 3-5 kHz fizz)
            self.shelf_lp_l = flush_denormal(self.shelf_lp_l + shelf_alpha * (mix_l - self.shelf_lp_l));
            self.shelf_lp_r = flush_denormal(self.shelf_lp_r + shelf_alpha * (mix_r - self.shelf_lp_r));
            let tamed_l = mix_l - 0.25 * (mix_l - self.shelf_lp_l);
            let tamed_r = mix_r - 0.25 * (mix_r - self.shelf_lp_r);

            // Master volume + brickwall soft-tanh limiter (strictly bounded <= 0.95)
            const CEILING: f32 = 0.95;
            let pre_l = tamed_l * self.smoothed_master_volume;
            let pre_r = tamed_r * self.smoothed_master_volume;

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
