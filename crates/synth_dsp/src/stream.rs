//! `cpal` output stream initialization, backend selection, and thread-safe [`AudioHandle`].

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig};
use game_data::PatchCartridge;

use crate::dsp_core::SynthEngineCore;
use crate::params::{DspMessage, SlotSynthParams};
use crate::telemetry::AudioTelemetry;

const RING_CAPACITY: usize = 1024;

/// Audio stream latency / sharing mode selectable at startup or in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioBackendMode {
    /// OS shared mixer (~10–15 ms; preserves Discord, OBS, and desktop audio).
    SharedDefault,
    /// Low-latency 128-sample buffer preference for hardware MIDI performance.
    ExclusiveLowLatency,
}

/// Main/simulation-thread handle to the lock-free real-time [`SynthEngineCore`].
pub struct AudioHandle {
    tx: rtrb::Producer<DspMessage>,
    telemetry_out: triple_buffer::Output<AudioTelemetry>,
    _stream: Option<Stream>,
    pub sample_rate: f32,
    pub backend_name: String,
}

impl AudioHandle {
    fn headless(sample_rate: f32, backend_name: String) -> Self {
        let (tx, _rx) = rtrb::RingBuffer::<DspMessage>::new(RING_CAPACITY);
        let (_telemetry_in, telemetry_out) =
            triple_buffer::triple_buffer(&AudioTelemetry::default());
        Self {
            tx,
            telemetry_out,
            _stream: None,
            sample_rate,
            backend_name,
        }
    }

    /// Starts the real-time `cpal` output stream, adapting to the host audio device
    /// or falling back cleanly to a silent headless handle if no device is available.
    pub fn start(mode: AudioBackendMode) -> Self {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            log::warn!("synth_dsp: no default output audio device found; running in headless mode.");
            return Self::headless(48_000.0, "Headless (No Audio Device)".to_string());
        };

        let device_name = device.to_string();
        let Ok(default_cfg) = device.default_output_config() else {
            log::warn!(
                "synth_dsp: failed to query default output config for '{device_name}'; running headless."
            );
            return Self::headless(48_000.0, format!("Headless ({device_name})"));
        };

        let sample_format = default_cfg.sample_format();
        let mut preferred_cfg: StreamConfig = default_cfg.config();
        preferred_cfg.channels = preferred_cfg.channels.clamp(1, 2);

        // Prefer 48 kHz if the device natively supports it; otherwise keep device default.
        if let Ok(mut ranges) = device.supported_output_configs() {
            if ranges.any(|r| {
                r.channels() >= preferred_cfg.channels
                    && r.sample_format() == sample_format
                    && r.min_sample_rate() <= 48_000
                    && r.max_sample_rate() >= 48_000
            }) {
                preferred_cfg.sample_rate = 48_000;
            }
        }

        preferred_cfg.buffer_size = match mode {
            AudioBackendMode::SharedDefault => BufferSize::Default,
            AudioBackendMode::ExclusiveLowLatency => BufferSize::Fixed(128),
        };

        match try_start_stream(&device, preferred_cfg, sample_format) {
            Ok((stream, active_sr, tx, telemetry_out)) => Self {
                tx,
                telemetry_out,
                _stream: Some(stream),
                sample_rate: active_sr,
                backend_name: format!("{device_name} ({:?} @ {active_sr:.0} Hz)", mode),
            },
            Err(err) => {
                if mode == AudioBackendMode::ExclusiveLowLatency {
                    log::warn!(
                        "synth_dsp: low-latency config failed ({err}); retrying shared default config."
                    );
                    let fallback_cfg = default_cfg.config();
                    match try_start_stream(&device, fallback_cfg, sample_format) {
                        Ok((stream, active_sr, tx, telemetry_out)) => {
                            return Self {
                                tx,
                                telemetry_out,
                                _stream: Some(stream),
                                sample_rate: active_sr,
                                backend_name: format!(
                                    "{device_name} (Fallback Shared @ {active_sr:.0} Hz)"
                                ),
                            };
                        }
                        Err(err2) => {
                            log::warn!(
                                "synth_dsp: fallback stream failed ({err2}); running headless."
                            );
                        }
                    }
                } else {
                    log::warn!("synth_dsp: failed to open output stream ({err}); running headless.");
                }

                Self::headless(
                    default_cfg.sample_rate() as f32,
                    format!("Headless ({device_name})"),
                )
            }
        }
    }

    /// Pushes a lock-free [`DspMessage`] into the `rtrb` SPSC queue.
    ///
    /// Returns `true` if queued, `false` if the ring buffer is temporarily full.
    pub fn send(&mut self, msg: DspMessage) -> bool {
        self.tx.push(msg).is_ok()
    }

    /// Extracts [`SlotSynthParams`] from `patch` on the calling thread and pushes an
    /// allocation-free `UpdateSlotParams` command for `slot` (`0..4`).
    pub fn update_patch(&mut self, slot: usize, patch: &PatchCartridge) {
        if slot >= 4 {
            return;
        }
        let params = SlotSynthParams::from_patch(patch);
        let _ = self.send(DspMessage::UpdateSlotParams {
            slot: slot as u8,
            params,
        });
    }

    /// Reads the latest wait-free visual [`AudioTelemetry`] snapshot.
    pub fn latest_telemetry(&mut self) -> AudioTelemetry {
        *self.telemetry_out.read()
    }

    /// Returns `true` if a live `cpal` audio output stream is active.
    pub fn is_live(&self) -> bool {
        self._stream.is_some()
    }
}

type StartedStream = (
    Stream,
    f32,
    rtrb::Producer<DspMessage>,
    triple_buffer::Output<AudioTelemetry>,
);

fn try_start_stream(
    device: &cpal::Device,
    config: StreamConfig,
    sample_format: SampleFormat,
) -> Result<StartedStream, String> {
    let (tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(RING_CAPACITY);
    let (mut telemetry_in, telemetry_out) =
        triple_buffer::triple_buffer(&AudioTelemetry::default());

    let sample_rate = config.sample_rate as f32;
    let channels = config.channels as usize;
    let err_cb = |err| {
        log::error!("synth_dsp audio stream error: {err}");
    };

    let stream_res = match sample_format {
        SampleFormat::F32 => {
            let mut engine = SynthEngineCore::new(sample_rate);
            device.build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    engine.process_block(data, channels, &mut rx, &mut telemetry_in);
                },
                err_cb,
                None,
            )
        }
        SampleFormat::I16 => {
            let mut engine = SynthEngineCore::new(sample_rate);
            device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    let mut scratch = [0.0_f32; 1024];
                    if channels == 0 || channels > scratch.len() {
                        data.fill(0);
                        return;
                    }
                    let mut offset = 0;
                    let frame_align = channels;
                    let max_chunk = (scratch.len() / frame_align) * frame_align;
                    while offset < data.len() {
                        let chunk_len = (data.len() - offset).min(max_chunk);
                        engine.process_block(
                            &mut scratch[..chunk_len],
                            channels,
                            &mut rx,
                            &mut telemetry_in,
                        );
                        for (dst, &src) in data[offset..offset + chunk_len]
                            .iter_mut()
                            .zip(scratch[..chunk_len].iter())
                        {
                            *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                        offset += chunk_len;
                    }
                },
                err_cb,
                None,
            )
        }
        SampleFormat::U16 => {
            let mut engine = SynthEngineCore::new(sample_rate);
            device.build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    let mut scratch = [0.0_f32; 1024];
                    if channels == 0 || channels > scratch.len() {
                        data.fill(0);
                        return;
                    }
                    let mut offset = 0;
                    let frame_align = channels;
                    let max_chunk = (scratch.len() / frame_align) * frame_align;
                    while offset < data.len() {
                        let chunk_len = (data.len() - offset).min(max_chunk);
                        engine.process_block(
                            &mut scratch[..chunk_len],
                            channels,
                            &mut rx,
                            &mut telemetry_in,
                        );
                        for (dst, &src) in data[offset..offset + chunk_len]
                            .iter_mut()
                            .zip(scratch[..chunk_len].iter())
                        {
                            *dst = ((src.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16;
                        }
                        offset += chunk_len;
                    }
                },
                err_cb,
                None,
            )
        }
        other => {
            return Err(format!("Unsupported cpal sample format: {other:?}"));
        }
    };

    let stream = stream_res.map_err(|e| format!("build_output_stream failed: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("stream.play() failed: {e}"))?;
    Ok((stream, sample_rate, tx, telemetry_out))
}
