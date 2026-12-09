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
pub use params::{DspMessage, DspSfx, SlotSynthParams};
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
}
