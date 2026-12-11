//! KRAFTWERK lock-free fixed-topology real-time audio synthesizer.
//!
//! # Real-Time Safety Invariants
//! - Zero heap allocations (`malloc`/`free`), zero mutexes, zero syscalls, and zero
//!   panics inside [`SynthEngineCore::process_block`].
//! - Lock-free SPSC command ingestion via `rtrb` using strictly `Copy` [`DspMessage`]s.
//! - Wait-free visual-only [`AudioTelemetry`] publishing via `triple_buffer`.

pub mod dsp_core;
pub mod params;
pub mod stream;
pub mod telemetry;

pub use dsp_core::SynthEngineCore;
pub use params::{DspMessage, DspSfx, SlotSynthParams, WaveformTag};
pub use stream::{AudioBackendMode, AudioHandle};
pub use telemetry::{AudioTelemetry, FFT_BINS, WAVEFORM_SAMPLES};

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::{DarkScale, PatchCartridge};

    #[test]
    fn starter_cartridges_compile_to_valid_slot_params() {
        let cartridges = PatchCartridge::starter_cartridges();
        assert_eq!(cartridges.len(), 8);
        for patch in &cartridges {
            let params = SlotSynthParams::from_patch(patch);
            assert!(params.cutoff_hz.is_finite());
            assert!(params.cutoff_hz >= 40.0 && params.cutoff_hz <= 16_000.0);
            assert!(params.resonance_q >= 0.0 && params.resonance_q <= 0.92);
            assert!(params.attack_ms >= 0.5);
            assert!(params.decay_ms >= 2.0);
            assert!(params.release_ms >= 2.0);
            assert!(params.delay_feedback <= 0.88);
            assert!(params.delay_mix <= 0.85);
        }
    }

    #[test]
    fn audio_integrity_finite_bounded_and_telemetry_populated() {
        let mut core = SynthEngineCore::new(48_000.0);
        let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(256);
        let (mut telem_in, mut telem_out) =
            triple_buffer::triple_buffer(&AudioTelemetry::default());

        let patches = PatchCartridge::starter_cartridges();
        for (slot, patch) in patches.iter().take(4).enumerate() {
            tx.push(DspMessage::UpdateSlotParams {
                slot: slot as u8,
                params: SlotSynthParams::from_patch(patch),
            })
            .unwrap();
        }

        // Trigger a strong 55 Hz SubBass hit on slot 0 (plus LeadArp accent/slide on slot 1)
        tx.push(DspMessage::TriggerNote {
            slot: 0,
            hz: 55.0,
            velocity: 1.0,
            accent: true,
            slide: false,
            gate_secs: 0.35,
        })
        .unwrap();
        tx.push(DspMessage::TriggerNote {
            slot: 1,
            hz: 220.0,
            velocity: 0.9,
            accent: false,
            slide: false,
            gate_secs: 0.25,
        })
        .unwrap();
        tx.push(DspMessage::TriggerNote {
            slot: 1,
            hz: 330.0,
            velocity: 1.0,
            accent: true,
            slide: true,
            gate_secs: 0.25,
        })
        .unwrap();

        let mut buf = [0.0_f32; 128 * 2];
        let mut max_abs = 0.0_f32;
        let mut non_zero_samples = 0usize;

        for _ in 0..48 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            for &s in &buf {
                assert!(s.is_finite(), "Non-finite sample produced: {s}");
                let a = s.abs();
                if a > max_abs {
                    max_abs = a;
                }
                if a > 1e-4 {
                    non_zero_samples += 1;
                }
                assert!(a <= 1.0, "Sample exceeded 1.0 ceiling: {s}");
            }
        }

        assert!(non_zero_samples > 200, "Expected audible output");
        assert!(max_abs > 0.05 && max_abs <= 0.95);

        let telem = *telem_out.read();
        assert!(
            telem.sub_bass_energy > 0.0,
            "Expected sub_bass_energy > 0 on 55 Hz SubBass hit, got {}",
            telem.sub_bass_energy
        );
        assert!(telem.rms_level > 0.0);
        assert!(telem.slot_envelopes[0] > 0.0);
        assert!(
            telem.fft_bins.iter().any(|&b| b > 0.01),
            "Expected populated FFT bins"
        );
        assert!(
            telem.waveform.iter().any(|&w| w.abs() > 1e-3),
            "Expected populated oscilloscope waveform"
        );

        // Simultaneous 4-drum + 4-synth hits stay clean with peak <= 0.95 and well below flat-top clipping
        for drum in [
            game_data::DrumInstrument::Kick,
            game_data::DrumInstrument::Snare,
            game_data::DrumInstrument::ClosedHat,
            game_data::DrumInstrument::CrashCymbal,
        ] {
            tx.push(DspMessage::TriggerDrum {
                instrument: drum,
                velocity: 1.0,
            })
            .unwrap();
        }
        for slot in 0..4u8 {
            tx.push(DspMessage::TriggerNote {
                slot,
                hz: 55.0 * (slot as f32 + 1.0),
                velocity: 1.0,
                accent: true,
                slide: false,
                gate_secs: 0.25,
            })
            .unwrap();
        }
        let mut dense_max = 0.0_f32;
        let mut flat_top_samples = 0usize;
        for _ in 0..24 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            for &s in &buf {
                assert!(s.is_finite());
                let a = s.abs();
                assert!(a <= 0.95, "Peak exceeded 0.95 ceiling: {s}");
                dense_max = dense_max.max(a);
                if a > 0.92 {
                    flat_top_samples += 1;
                }
            }
        }
        assert!(dense_max > 0.10 && dense_max <= 0.95, "Unexpected dense peak: {dense_max}");
        assert!(
            flat_top_samples < 32,
            "Excessive hard flat-top saturation samples ({flat_top_samples})"
        );
    }

    #[test]
    fn backing_sfx_and_extreme_parameters_remain_finite() {
        let mut core = SynthEngineCore::new(44_100.0);
        let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(256);
        let (mut telem_in, _) = triple_buffer::triple_buffer(&AudioTelemetry::default());

        tx.push(DspMessage::SetZoneMusic {
            bpm: 132.0,
            root_midi: 45,
            scale: DarkScale::Phrygian,
            intensity: 1.0,
            half_time: false,
        })
        .unwrap();
        tx.push(DspMessage::BackingPulse {
            beat_in_bar: 0,
            is_half_time: false,
        })
        .unwrap();
        tx.push(DspMessage::SetMasterVolume(1.5)).unwrap();

        let all_sfx = [
            DspSfx::Dash,
            DspSfx::ParrySuccess,
            DspSfx::ShieldBreak,
            DspSfx::GateBreach,
            DspSfx::EnemyDown,
            DspSfx::PlayerHit,
            DspSfx::DropOverload,
            DspSfx::PickupCartridge,
            DspSfx::ZoneClear,
        ];
        for sfx in all_sfx {
            tx.push(DspMessage::Sfx(sfx)).unwrap();
        }

        // Saturate slot 2 with bitcrusher + high diode drive + ping-pong delay + high resonance
        let extreme = SlotSynthParams {
            resonance_q: 0.92,
            diode_drive_db: 30.0,
            bitcrush_bits: 4.0,
            bitcrush_rate_div: 8.0,
            delay_time_ms: 120.0,
            delay_feedback: 0.85,
            delay_mix: 0.75,
            ..Default::default()
        };
        tx.push(DspMessage::UpdateSlotParams {
            slot: 2,
            params: extreme,
        })
        .unwrap();

        for i in 0..12 {
            tx.push(DspMessage::TriggerNote {
                slot: 2,
                hz: 110.0 * (1.0 + (i % 4) as f32 * 0.5),
                velocity: 1.2,
                accent: true,
                slide: i % 2 == 1,
                gate_secs: 0.3,
            })
            .unwrap();
        }

        let mut buf = [0.0_f32; 256 * 2];
        for _ in 0..40 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            for &s in &buf {
                assert!(s.is_finite() && s.abs() <= 1.0);
            }
        }
    }

    #[test]
    fn audio_handle_starts_gracefully_without_panicking() {
        let mut handle = AudioHandle::start(AudioBackendMode::SharedDefault);
        assert!(handle.sample_rate >= 8_000.0);
        assert!(!handle.backend_name.is_empty());

        let patches = PatchCartridge::starter_cartridges();
        handle.update_patch(0, &patches[0]);
        let _ = handle.send(DspMessage::TriggerNote {
            slot: 0,
            hz: 55.0,
            velocity: 0.8,
            accent: false,
            slide: false,
            gate_secs: 0.1,
        });
        let telem = handle.latest_telemetry();
        assert!(telem.rms_level.is_finite());
    }

    #[test]
    fn all_eleven_drums_produce_finite_bounded_audible_output() {
        use game_data::DrumInstrument;

        for inst in DrumInstrument::ALL {
            let mut core = SynthEngineCore::new(48_000.0);
            let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(32);
            let (mut telem_in, mut telem_out) =
                triple_buffer::triple_buffer(&AudioTelemetry::default());

            tx.push(DspMessage::TriggerDrum {
                instrument: inst,
                velocity: 1.0,
            })
            .unwrap();

            let mut buf = [0.0_f32; 256 * 2];
            let mut max_abs = 0.0_f32;
            let mut non_zero = 0usize;
            for _ in 0..16 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
                for &s in &buf {
                    assert!(s.is_finite(), "{inst:?} produced non-finite sample: {s}");
                    let a = s.abs();
                    assert!(a <= 1.0, "{inst:?} exceeded 1.0 ceiling: {s}");
                    max_abs = max_abs.max(a);
                    if a > 1e-4 {
                        non_zero += 1;
                    }
                }
            }

            assert!(
                max_abs > 0.01 && non_zero > 32,
                "{inst:?} was silent or too quiet (max_abs={max_abs}, non_zero={non_zero})"
            );

            let telem = *telem_out.read();
            assert!(telem.peak_transient > 0.0, "{inst:?} did not drive peak_transient");
            if matches!(inst, DrumInstrument::Kick | DrumInstrument::SubTom808) {
                assert!(
                    telem.sub_bass_energy > 0.0,
                    "{inst:?} did not drive sub_bass_energy"
                );
            }
        }
    }

    #[test]
    fn closed_hat_chokes_open_hat_cleanly() {
        use game_data::DrumInstrument;

        let measure_tail_rms = |choke: bool| -> f32 {
            let mut core = SynthEngineCore::new(48_000.0);
            let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(32);
            let (mut telem_in, _) = triple_buffer::triple_buffer(&AudioTelemetry::default());

            tx.push(DspMessage::TriggerDrum {
                instrument: DrumInstrument::OpenHat,
                velocity: 1.0,
            })
            .unwrap();
            let mut buf = [0.0_f32; 256 * 2];
            // Advance ~25 ms
            for _ in 0..5 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            }
            if choke {
                tx.push(DspMessage::TriggerDrum {
                    instrument: DrumInstrument::ClosedHat,
                    velocity: 0.8,
                })
                .unwrap();
            }
            // Wait ~120 ms so ClosedHat (35 ms) has also decayed, then measure tail energy
            for _ in 0..22 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            }
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
        };

        let unchoked_rms = measure_tail_rms(false);
        let choked_rms = measure_tail_rms(true);
        assert!(
            unchoked_rms > choked_rms * 3.0,
            "Expected ClosedHat to choke OpenHat (unchoked={unchoked_rms}, choked={choked_rms})"
        );
    }

    #[test]
    fn all_eight_waveforms_produce_finite_bounded_audible_output() {
        use game_data::WaveformKind;

        for kind in WaveformKind::ALL {
            let (tag, param) = WaveformTag::from_waveform(kind.default_waveform());
            let mut core = SynthEngineCore::new(48_000.0);
            let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(32);
            let (mut telem_in, _) = triple_buffer::triple_buffer(&AudioTelemetry::default());

            let params = SlotSynthParams {
                osc1_waveform: tag,
                osc1_param: param,
                osc2_waveform: tag,
                osc2_param: param,
                osc2_mix: 0.5,
                cutoff_hz: 8000.0,
                ..Default::default()
            };
            tx.push(DspMessage::UpdateSlotParams { slot: 1, params })
                .unwrap();
            tx.push(DspMessage::TriggerNote {
                slot: 1,
                hz: 110.0,
                velocity: 1.0,
                accent: true,
                slide: false,
                gate_secs: 0.25,
            })
            .unwrap();

            let mut buf = [0.0_f32; 256 * 2];
            let mut max_abs = 0.0_f32;
            for _ in 0..16 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
                for &s in &buf {
                    assert!(s.is_finite() && s.abs() <= 1.0);
                    max_abs = max_abs.max(s.abs());
                }
            }
            assert!(
                max_abs > 0.02,
                "{kind:?} waveform output was too quiet: max_abs={max_abs}"
            );
        }
    }

    #[test]
    fn mix_buses_pause_muffle_and_ambience_behave_cleanly() {
        use game_data::DrumInstrument;

        // 1. Pause muffle attenuates bright CrashCymbal on music bus
        let measure_crash_rms = |paused: bool| -> f32 {
            let mut core = SynthEngineCore::new(48_000.0);
            let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(32);
            let (mut telem_in, _) = triple_buffer::triple_buffer(&AudioTelemetry::default());

            tx.push(DspMessage::SetPauseMuffle(paused)).unwrap();
            let mut buf = [0.0_f32; 256 * 2];
            // Let muffle cutoff settle
            for _ in 0..16 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            }
            tx.push(DspMessage::TriggerDrum {
                instrument: DrumInstrument::CrashCymbal,
                velocity: 1.0,
            })
            .unwrap();
            let mut energy = 0.0_f32;
            for _ in 0..8 {
                core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
                energy += buf.iter().map(|s| s * s).sum::<f32>();
            }
            energy
        };

        let bright_energy = measure_crash_rms(false);
        let muffled_energy = measure_crash_rms(true);
        assert!(
            bright_energy > muffled_energy * 4.0,
            "Expected Pause Muffle to attenuate high frequencies (bright={bright_energy}, muffled={muffled_energy})"
        );

        // 2. Ambience produces bounded audible rain + Hirajoshi pad
        let mut core = SynthEngineCore::new(48_000.0);
        let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(32);
        let (mut telem_in, _) = triple_buffer::triple_buffer(&AudioTelemetry::default());
        tx.push(DspMessage::SetAmbience {
            active: true,
            rain_level: 0.8,
        })
        .unwrap();
        let mut buf = [0.0_f32; 256 * 2];
        let mut max_abs = 0.0_f32;
        for _ in 0..32 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            for &s in &buf {
                assert!(s.is_finite() && s.abs() <= 1.0);
                max_abs = max_abs.max(s.abs());
            }
        }
        assert!(max_abs > 0.002, "Expected audible ambience bed, got max_abs={max_abs}");

        // 3. Muting synth bus silences synth notes while leaving SFX audible
        tx.push(DspMessage::SetMixVolumes {
            master: 1.0,
            synth: 0.0,
            music: 0.0,
            sfx: 1.0,
        })
        .unwrap();
        tx.push(DspMessage::SetAmbience {
            active: false,
            rain_level: 0.0,
        })
        .unwrap();
        for _ in 0..64 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
        }
        tx.push(DspMessage::Sfx(DspSfx::RankFanfare)).unwrap();
        let mut sfx_max = 0.0_f32;
        for _ in 0..8 {
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            for &s in &buf {
                assert!(s.is_finite() && s.abs() <= 1.0);
                sfx_max = sfx_max.max(s.abs());
            }
        }
        assert!(sfx_max > 0.01, "Expected SFX bus to remain audible");
    }

    #[test]
    fn channel_stem_mute_crossfades_smoothly_and_leaves_rain_intact() {
        let mut core = SynthEngineCore::new(48_000.0);
        let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(128);
        let (mut telem_in, mut telem_out) =
            triple_buffer::triple_buffer(&AudioTelemetry::default());

        let patches = PatchCartridge::starter_cartridges();
        for (slot, patch) in patches.iter().take(4).enumerate() {
            tx.push(DspMessage::UpdateSlotParams {
                slot: slot as u8,
                params: SlotSynthParams::from_patch(patch),
            })
            .unwrap();
        }
        tx.push(DspMessage::SetAmbience {
            active: true,
            rain_level: 0.85,
        })
        .unwrap();

        let mut buf = [0.0_f32; 128 * 2];
        // Warm up ambience + trigger Lead & Pad notes
        for block in 0..16 {
            if block % 4 == 0 {
                tx.push(DspMessage::TriggerNote {
                    slot: 1, // Lead -> Channel 0
                    hz: 330.0,
                    velocity: 0.9,
                    accent: false,
                    slide: false,
                    gate_secs: 0.3,
                })
                .unwrap();
                tx.push(DspMessage::TriggerNote {
                    slot: 2, // Pads -> Channel 2
                    hz: 220.0,
                    velocity: 0.9,
                    accent: false,
                    slide: false,
                    gate_secs: 0.4,
                })
                .unwrap();
            }
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }

        let active_telem = *telem_out.read();
        assert!(active_telem.channel_rms[0] > 0.001, "Lead RMS should be audible");
        assert!(active_telem.pad_energy > 0.001, "Pad energy should be audible");

        // Mute Channel 0 (Lead) and Channel 2 (Pads) -> rain noise must remain audible
        tx.push(DspMessage::SetChannelActive {
            channel: 0,
            active: false,
        })
        .unwrap();
        tx.push(DspMessage::SetChannelActive {
            channel: 2,
            active: false,
        })
        .unwrap();
        for block in 0..32 {
            if block % 4 == 0 {
                tx.push(DspMessage::TriggerNote {
                    slot: 1,
                    hz: 330.0,
                    velocity: 0.9,
                    accent: false,
                    slide: false,
                    gate_secs: 0.3,
                })
                .unwrap();
                tx.push(DspMessage::TriggerNote {
                    slot: 2,
                    hz: 220.0,
                    velocity: 0.9,
                    accent: false,
                    slide: false,
                    gate_secs: 0.4,
                })
                .unwrap();
            }
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
            assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }

        let muted_telem = *telem_out.read();
        assert!(
            muted_telem.channel_rms[0] < active_telem.channel_rms[0] * 0.05,
            "Muted Lead channel RMS should crossfade to near zero (before={}, after={})",
            active_telem.channel_rms[0],
            muted_telem.channel_rms[0]
        );
        assert!(
            muted_telem.pad_energy < active_telem.pad_energy * 0.05,
            "Muted Pads channel energy should crossfade to near zero (before={}, after={})",
            active_telem.pad_energy,
            muted_telem.pad_energy
        );
        assert!(
            muted_telem.rms_level > 0.0005,
            "Berlin rain ambience must remain audible when Pads are muted (rms={})",
            muted_telem.rms_level
        );

        // Re-enable all channels via SetChannelMask and verify recovery
        tx.push(DspMessage::SetChannelMask(0b0000_1111)).unwrap();
        for block in 0..16 {
            if block % 4 == 0 {
                tx.push(DspMessage::TriggerNote {
                    slot: 1,
                    hz: 330.0,
                    velocity: 0.9,
                    accent: false,
                    slide: false,
                    gate_secs: 0.3,
                })
                .unwrap();
            }
            core.process_block(&mut buf, 2, &mut rx, &mut telem_in);
        }
        let restored_telem = *telem_out.read();
        assert!(
            restored_telem.channel_rms[0] > 0.001,
            "Restored Lead channel RMS should return cleanly"
        );
    }
}
