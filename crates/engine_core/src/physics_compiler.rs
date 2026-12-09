//! Deterministic Patch-to-Physics compiler translating `.patch.ron` synthesis parameters into combat physics stats.

use game_data::{FxNode, PatchCartridge, SlotType, SynthEngine, Waveform};

#[inline]
fn finite_clamp(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback.clamp(min, max)
    }
}

/// Deterministically compiled combat stats derived solely from a `PatchCartridge`.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledPatchStats {
    pub slot_type: SlotType,
    pub primary_waveform: Waveform,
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
    /// Compiles a `PatchCartridge` into deterministic combat stats with two-sided trade-offs.
    pub fn compile(patch: &PatchCartridge) -> Self {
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
        let decay_norm =
            finite_clamp(finite_clamp(envelope.decay_ms, 20.0, 800.0, 180.0) / 800.0, 0.0, 1.0, 0.22);
        let release_norm =
            finite_clamp(finite_clamp(envelope.release_ms, 10.0, 600.0, 60.0) / 600.0, 0.0, 1.0, 0.1);
        let pulses = patch.sequencer.euclidean.pulses.max(1) as f32;

        // Cutoff trade-off: High = long/fast/narrow; Low = short/slow/wide/high-poise
        let mut range = 2.4 + cutoff_norm * 7.6;
        let projectile_speed = 6.0 + cutoff_norm * 18.0;
        let mut width = 2.6 - cutoff_norm * 1.9;
        let pulse_poise_split = finite_clamp(4.0 / pulses, 0.45, 1.35, 1.0);
        let mut poise_damage = ((1.0 - cutoff_norm) * 26.0 + 10.0) * pulse_poise_split;

        // Resonance Q trade-off: crit + shred vs Voice Heat
        let crit_multiplier = 1.15 + res_q * 1.15;
        let mut armor_shred = res_q * 0.55;
        let mut voice_heat_per_shot = 2.0 + res_q * 8.5;

        // Envelope Attack trade-off: slow attack -> windup commitment + huge damage & threshold breach
        let windup_ticks = if attack_ms <= 20.0 || patch.slot_type == SlotType::PadTexture {
            0
        } else {
            finite_clamp((attack_ms - 20.0) / 10.0, 1.0, 30.0, 1.0).round() as u16
        };

        let mut base_damage = 16.0 + attack_norm * 42.0;
        let mut threshold_power = 12.0 + attack_norm * 68.0;
        let mut knockback = 2.2;
        let mut shield_break_mult = 1.0;
        let mut polyphony_cost = 1.0 + (pulses * 0.25) + sustain_norm * 1.2 + release_norm * 0.8;
        let mut allows_harmonic_lock = true;

        // Primary & secondary oscillator character
        let primary_waveform = match osc1.waveform {
            Waveform::Square { pulse_width } => Waveform::Square {
                pulse_width: finite_clamp(pulse_width, 0.05, 0.95, 0.5),
            },
            other => other,
        };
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
            Waveform::Noise => {
                base_damage *= 0.75;
                width *= 1.35;
                shield_break_mult += 0.25;
                allows_harmonic_lock = false;
            }
        }

        // Secondary oscillator subtle layering
        let osc2_mix = finite_clamp(osc2.mix, 0.0, 1.0, 0.5);
        match osc2.waveform {
            Waveform::Square { .. } => {
                shield_break_mult += 0.35 * osc2_mix;
            }
            Waveform::Sawtooth => {
                armor_shred += 0.15 * osc2_mix;
            }
            Waveform::Sine => {
                knockback += 1.2 * osc2_mix;
            }
            Waveform::Noise => {
                width *= 1.0 + 0.12 * osc2_mix;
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

        // FX chain contributions
        let mut delay_echo_count = 0u8;
        let mut delay_echo_ticks = 0u16;
        let mut delay_echo_decay = 0.0f32;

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
                            finite_clamp((clean_time / 1000.0) * 120.0, 4.0, 72.0, 24.0).round() as u16;
                        delay_echo_decay = finite_clamp(clean_feedback, 0.2, 0.72, 0.35);
                        polyphony_cost += 1.0 + delay_echo_count as f32 * 0.75;
                    }
                }
            }
        }

        let sustain_ticks = (6.0 + decay_norm * 18.0 + sustain_norm * 18.0).round() as u16;
        let lfo_rate_hz = finite_clamp(lfo.rate_hz, 0.0, 40.0, 1.0);
        let lfo_depth = finite_clamp(lfo.depth, 0.0, 1.0, 0.0);

        Self {
            slot_type: patch.slot_type,
            primary_waveform,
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
