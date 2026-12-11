//! Deterministic Patch-to-Physics compiler translating `.patch.ron` synthesis parameters
//! into combat physics stats.

use game_data::{FxNode, PatchCartridge, SlotType, SynthEngine, Waveform};

#[inline]
fn finite_clamp(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

#[inline]
fn sanitize_waveform(waveform: Waveform) -> Waveform {
    match waveform {
        Waveform::Square { pulse_width } => Waveform::Square {
            pulse_width: finite_clamp(pulse_width, 0.05, 0.95, 0.5),
        },
        Waveform::PwmSquare { pulse_width } => Waveform::PwmSquare {
            pulse_width: finite_clamp(pulse_width, 0.08, 0.92, 0.35),
        },
        Waveform::SuperSaw { spread_cents } => Waveform::SuperSaw {
            spread_cents: finite_clamp(spread_cents, 0.0, 60.0, 18.0),
        },
        Waveform::HardSyncAcid { sync_ratio } => Waveform::HardSyncAcid {
            sync_ratio: finite_clamp(sync_ratio, 1.0, 8.0, 2.5),
        },
        other => other,
    }
}

/// Deterministically compiled 3-band spectral profile (`Low: 20..250 Hz`, `Mid: 250..2500 Hz`,
/// `High: 2500..16000 Hz`) from oscillator waveforms, mix, and ladder filter.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CompiledSpectralProfile {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

#[inline]
fn waveform_spectral_weights(waveform: Waveform) -> (f32, f32, f32) {
    match waveform {
        Waveform::Sine => (0.85, 0.22, 0.02),
        Waveform::TriangleSub => (0.80, 0.35, 0.08),
        Waveform::Square { .. } => (0.48, 0.62, 0.38),
        Waveform::PwmSquare { .. } => (0.45, 0.65, 0.45),
        Waveform::Sawtooth => (0.40, 0.68, 0.58),
        Waveform::SuperSaw { .. } => (0.42, 0.75, 0.68),
        Waveform::HardSyncAcid { sync_ratio } => {
            let ratio_boost = ((finite_clamp(sync_ratio, 1.0, 8.0, 2.5) - 1.0) / 7.0) * 0.14;
            (0.28, 0.72, (0.76 + ratio_boost).min(0.95))
        }
        Waveform::Noise => (0.20, 0.55, 0.85),
    }
}

fn compile_spectral_profile(
    slot_type: SlotType,
    osc1_wf: Waveform,
    osc1_mix: f32,
    osc2_wf: Waveform,
    osc2_mix: f32,
    cutoff_hz: f32,
    resonance_q: f32,
) -> CompiledSpectralProfile {
    let (l1, m1, h1) = waveform_spectral_weights(osc1_wf);
    let (l2, m2, h2) = waveform_spectral_weights(osc2_wf);
    let w1 = finite_clamp(osc1_mix, 0.0, 2.0, 1.0);
    let w2 = finite_clamp(osc2_mix, 0.0, 2.0, 0.35);
    let total_w = (w1 + w2).max(0.25);

    let mut low = (l1 * w1 + l2 * w2) / total_w;
    let mut mid = (m1 * w1 + m2 * w2) / total_w;
    let mut high = (h1 * w1 + h2 * w2) / total_w;

    // Register & slot-role emphasis
    match slot_type {
        SlotType::SubBass => {
            low *= 1.25;
            mid *= 0.65;
            high *= 0.35;
        }
        SlotType::LeadArp => {
            low *= 0.55;
            mid *= 1.05;
            high *= 1.05;
        }
        SlotType::PadTexture => {
            low *= 0.80;
            mid *= 1.00;
            high *= 0.75;
        }
        SlotType::PercTrigger => {
            low *= 0.75;
            mid *= 1.00;
            high *= 1.10;
        }
    }

    // 4-pole ladder filter attenuation across 20..250 Hz, 250..2500 Hz, 2500..16000 Hz
    let cut = finite_clamp(cutoff_hz, 40.0, 16_000.0, 1000.0);
    let res = finite_clamp(resonance_q, 0.0, 0.99, 0.4);
    let low_pass = (cut / 180.0).clamp(0.25, 1.0);
    let mid_pass = ((cut - 140.0) / 1100.0).clamp(0.08, 1.0);
    let high_pass = ((cut - 900.0) / 3200.0).clamp(0.02, 1.0);

    low *= low_pass;
    mid *= mid_pass;
    high *= high_pass;

    // Filter resonance peak around cutoff band
    if cut < 350.0 {
        low += res * 0.25;
    } else if cut < 2200.0 {
        mid += res * 0.28;
    } else {
        high += res * 0.28;
    }

    CompiledSpectralProfile {
        low: finite_clamp(low, 0.0, 1.2, 0.0),
        mid: finite_clamp(mid, 0.0, 1.2, 0.0),
        high: finite_clamp(high, 0.0, 1.2, 0.0),
    }
}

/// Deterministically compiled combat stats derived solely from a `PatchCartridge`.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledPatchStats {
    pub slot_type: SlotType,
    pub primary_waveform: Waveform,
    pub cutoff_hz: f32,
    pub release_ms: f32,
    pub spectral_profile: CompiledSpectralProfile,
    pub range: f32,
    pub projectile_speed: f32,
    pub width: f32,
    pub base_damage: f32,
    pub poise_damage: f32,
    pub knockback: f32,
    pub crit_multiplier: f32,
    pub armor_shred: f32,
    pub shield_break_mult: f32,
    pub threshold_power: f32,
    pub windup_ticks: u16,
    pub sustain_ticks: u16,
    pub voice_heat_per_shot: f32,
    pub polyphony_cost: f32,
    pub delay_echo_count: u8,
    pub delay_echo_ticks: u16,
    pub delay_echo_decay: f32,
    pub lfo_rate_hz: f32,
    pub lfo_depth: f32,
    pub allows_harmonic_lock: bool,
    pub stroke_rgba: [u8; 4],
    pub emissive_rgba: [u8; 4],
}

impl CompiledPatchStats {
    /// Compiles a `PatchCartridge` into deterministic combat stats with two-sided trade-offs
    /// (including full `fx_chain` nodes).
    pub fn compile(patch: &PatchCartridge) -> Self {
        Self::compile_internal(patch, true)
    }

    /// Compiles a `PatchCartridge` under Act I's pure Base Synthesis policy: ignores all
    /// `fx_chain` entries (`delay_echo_count = 0`, zero overdrive/bitcrush FX bonus).
    pub fn compile_act1(patch: &PatchCartridge) -> Self {
        Self::compile_internal(patch, false)
    }

    fn compile_internal(patch: &PatchCartridge, include_fx: bool) -> Self {
        let stroke_rgba = game_data::VisualPalette::parse_hex_rgba(&patch.visual_palette.stroke);
        let emissive_rgba =
            game_data::VisualPalette::parse_hex_rgba(&patch.visual_palette.emissive);

        let SynthEngine::Subtractive {
            osc1,
            osc2,
            filter,
            envelope,
            lfo,
            fx_chain,
        } = &patch.engine;

        // Normalized synthesis dimensions (sanitized against NaN/Inf in custom RON files)
        let cutoff_hz = finite_clamp(filter.cutoff_hz, 120.0, 6000.0, 1000.0);
        let cutoff_norm =
            finite_clamp((cutoff_hz / 120.0).ln() / (6000.0_f32 / 120.0).ln(), 0.0, 1.0, 0.5);
        let res_q = finite_clamp(filter.resonance_q, 0.0, 0.99, 0.4);
        let attack_ms = finite_clamp(envelope.attack_ms, 0.5, 400.0, 5.0);
        let attack_norm = finite_clamp((attack_ms - 1.0) / 199.0, 0.0, 1.0, 0.02);
        let sustain_norm = finite_clamp(envelope.sustain_level, 0.0, 1.0, 0.25);
        let decay_norm = finite_clamp(
            finite_clamp(envelope.decay_ms, 20.0, 800.0, 180.0) / 800.0,
            0.0,
            1.0,
            0.22,
        );
        let release_ms = finite_clamp(envelope.release_ms, 10.0, 600.0, 60.0);
        let release_norm = finite_clamp(release_ms / 600.0, 0.0, 1.0, 0.1);
        let pulses = patch.sequencer.euclidean.pulses.max(1) as f32;

        // Cutoff trade-off: High = long/fast/narrow; Low = short/slow/wide/high-poise
        let mut range = 2.4 + cutoff_norm * 7.6;
        let projectile_speed = 6.0 + cutoff_norm * 18.0;
        let mut width = 2.6 - cutoff_norm * 1.9;
        let pulse_poise_split = finite_clamp(4.0 / pulses, 0.45, 1.35, 1.0);
        let mut poise_damage = ((1.0 - cutoff_norm) * 26.0 + 10.0) * pulse_poise_split;

        // Resonance Q trade-off: crit + shred vs Voice Heat
        let mut crit_multiplier = 1.15 + res_q * 1.15;
        let mut armor_shred = res_q * 0.55;
        let mut voice_heat_per_shot = 2.0 + res_q * 8.5;

        // Envelope Attack trade-off: slow attack -> windup commitment + huge damage & threshold breach
        let windup_ticks = if attack_ms <= 20.0 || patch.slot_type == SlotType::PadTexture {
            0
        } else {
            finite_clamp((attack_ms - 20.0) / 10.0, 1.0, 30.0, 1.0).round() as u16
        };

        let osc1_mix = finite_clamp(osc1.mix, 0.0, 1.0, 1.0);
        let mut base_damage = (16.0 + attack_norm * 42.0) * (0.55 + 0.45 * osc1_mix);
        let mut threshold_power = 12.0 + attack_norm * 68.0;
        let mut knockback = 2.2;
        let mut shield_break_mult = 1.0;
        let mut polyphony_cost = 1.0 + (pulses * 0.25) + sustain_norm * 1.2 + release_norm * 0.8;
        let mut allows_harmonic_lock = true;

        // Primary oscillator character across all 8 Act I base waveforms
        let primary_waveform = sanitize_waveform(osc1.waveform);
        match primary_waveform {
            Waveform::Sine => {
                knockback += 3.2;
                width *= 1.22;
                poise_damage += 6.0;
                armor_shred *= 0.55;
            }
            Waveform::Sawtooth => {
                base_damage *= 1.15;
                armor_shred += 0.35;
                width *= 0.85;
                knockback *= 0.7;
            }
            Waveform::Square { pulse_width } => {
                shield_break_mult += 0.85;
                width *= 1.05 + (pulse_width - 0.5).abs() * 0.4;
                polyphony_cost += 0.8;
                poise_damage += 4.0;
            }
            Waveform::TriangleSub => {
                poise_damage += 12.0;
                voice_heat_per_shot *= 0.72;
                base_damage *= 1.08;
                knockback += 1.6;
                width *= 1.12;
            }
            Waveform::PwmSquare { pulse_width } => {
                // Enhanced shield breaker (1.75x base + PW boost) + wider beam
                shield_break_mult = shield_break_mult * 1.75 + 0.35;
                width *= 1.22 + (pulse_width - 0.5).abs() * 0.35;
                polyphony_cost += 0.9;
                poise_damage += 5.0;
            }
            Waveform::Noise => {
                base_damage *= 0.75;
                width *= 1.35;
                shield_break_mult += 0.25;
                allows_harmonic_lock = false;
            }
            Waveform::SuperSaw { spread_cents } => {
                base_damage *= 1.25;
                width *= 1.20 + (spread_cents / 60.0) * 0.15;
                polyphony_cost += 1.6;
                armor_shred += 0.25;
            }
            Waveform::HardSyncAcid { sync_ratio } => {
                crit_multiplier += 0.55;
                armor_shred += 0.45 + (sync_ratio - 1.0) * 0.04;
                voice_heat_per_shot += 4.5;
                base_damage *= 1.08;
            }
        }

        // Secondary oscillator subtle layering across all 8 variants
        let osc2_mix = finite_clamp(osc2.mix, 0.0, 1.0, 0.5);
        let secondary_waveform = sanitize_waveform(osc2.waveform);
        match secondary_waveform {
            Waveform::Sine => {
                knockback += 1.2 * osc2_mix;
            }
            Waveform::Sawtooth => {
                armor_shred += 0.15 * osc2_mix;
            }
            Waveform::Square { .. } => {
                shield_break_mult += 0.35 * osc2_mix;
            }
            Waveform::TriangleSub => {
                poise_damage += 4.5 * osc2_mix;
                voice_heat_per_shot *= 1.0 - 0.10 * osc2_mix;
            }
            Waveform::PwmSquare { .. } => {
                shield_break_mult += 0.50 * osc2_mix;
                width *= 1.0 + 0.08 * osc2_mix;
            }
            Waveform::Noise => {
                width *= 1.0 + 0.12 * osc2_mix;
            }
            Waveform::SuperSaw { .. } => {
                base_damage *= 1.0 + 0.10 * osc2_mix;
                polyphony_cost += 0.5 * osc2_mix;
            }
            Waveform::HardSyncAcid { .. } => {
                crit_multiplier += 0.20 * osc2_mix;
                armor_shred += 0.20 * osc2_mix;
                voice_heat_per_shot += 1.5 * osc2_mix;
            }
        }

        // Slot-role scaling
        match patch.slot_type {
            SlotType::SubBass => {
                base_damage *= 1.25;
                poise_damage *= 1.35;
                range = (range * 0.72).max(2.6);
                width *= 1.25;
                threshold_power += 8.0;
            }
            SlotType::LeadArp => {
                range *= 1.15;
            }
            SlotType::PadTexture => {
                base_damage *= 0.65;
                range = range.max(4.5);
                width = width.max(3.6);
                polyphony_cost += 1.4;
            }
            SlotType::PercTrigger => {
                base_damage *= 0.9;
                poise_damage += 12.0;
                voice_heat_per_shot *= 0.4;
            }
        }

        // FX chain contributions (disabled under Act I pure Base Synthesis policy)
        let mut delay_echo_count = 0u8;
        let mut delay_echo_ticks = 0u16;
        let mut delay_echo_decay = 0.0f32;

        if include_fx {
            for node in fx_chain {
                match *node {
                    FxNode::DiodeClipper { drive_db } => {
                        let clean_drive = finite_clamp(drive_db, 0.0, 30.0, 0.0);
                        let drive_norm = finite_clamp(clean_drive / 18.0, 0.0, 1.5, 0.0);
                        base_damage *= 1.0 + drive_norm * 0.16;
                        shield_break_mult += drive_norm * 0.95;
                        threshold_power += drive_norm * 10.0;
                        voice_heat_per_shot += drive_norm * 6.0;
                    }
                    FxNode::Bitcrusher { bits, rate_div } => {
                        let clean_bits = finite_clamp(bits, 2.0, 16.0, 16.0);
                        let clean_rate = finite_clamp(rate_div, 1.0, 16.0, 1.0);
                        let crush_norm = finite_clamp((16.0 - clean_bits) / 14.0, 0.0, 1.0, 0.0)
                            * (1.0 + finite_clamp(clean_rate - 1.0, 0.0, 4.0, 0.0) * 0.12);
                        armor_shred += crush_norm * 0.45;
                        shield_break_mult += crush_norm * 0.75;
                        voice_heat_per_shot += crush_norm * 5.0;
                    }
                    FxNode::StereoPingPongDelay {
                        time_ms,
                        feedback,
                        mix,
                    } => {
                        let clean_mix = finite_clamp(mix, 0.0, 1.0, 0.0);
                        let clean_feedback = finite_clamp(feedback, 0.0, 0.95, 0.35);
                        let clean_time = finite_clamp(time_ms, 40.0, 1200.0, 220.0);
                        if clean_mix > 0.05 {
                            delay_echo_count = if clean_feedback >= 0.55 && clean_mix >= 0.40 {
                                3
                            } else if clean_feedback >= 0.35 && clean_mix >= 0.24 {
                                2
                            } else {
                                1
                            };
                            delay_echo_ticks =
                                finite_clamp((clean_time / 1000.0) * 120.0, 4.0, 72.0, 24.0).round()
                                    as u16;
                            delay_echo_decay = finite_clamp(clean_feedback, 0.2, 0.72, 0.35);
                            polyphony_cost += 1.0 + delay_echo_count as f32 * 0.75;
                        }
                    }
                }
            }
        }

        let sustain_ticks = (6.0 + decay_norm * 18.0 + sustain_norm * 18.0).round() as u16;
        let lfo_rate_hz = finite_clamp(lfo.rate_hz, 0.0, 40.0, 1.0);
        let lfo_depth = finite_clamp(lfo.depth, 0.0, 1.0, 0.0);
        let polyphony_cost = (polyphony_cost * 0.65).max(0.5);
        let spectral_profile = compile_spectral_profile(
            patch.slot_type,
            primary_waveform,
            osc1.mix,
            secondary_waveform,
            osc2.mix,
            cutoff_hz,
            res_q,
        );

        Self {
            slot_type: patch.slot_type,
            primary_waveform,
            cutoff_hz,
            release_ms,
            spectral_profile,
            range,
            projectile_speed,
            width,
            base_damage,
            poise_damage,
            knockback,
            crit_multiplier,
            armor_shred,
            shield_break_mult,
            threshold_power,
            windup_ticks,
            sustain_ticks,
            voice_heat_per_shot,
            polyphony_cost,
            delay_echo_count,
            delay_echo_ticks,
            delay_echo_decay,
            lfo_rate_hz,
            lfo_depth,
            allows_harmonic_lock,
            stroke_rgba,
            emissive_rgba,
        }
    }
}
