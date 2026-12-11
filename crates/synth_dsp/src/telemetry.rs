//! Wait-free visual-only audio telemetry published from the DSP callback.
//!
//! Per ADR-002, `AudioTelemetry` is consumed exclusively by `vector_render` for
//! oscilloscope displacement, floor bass ripples, and diegetic jacket VU meters —
//! never by `engine_core` gameplay physics.

/// Number of mono oscilloscope samples stored in [`AudioTelemetry::waveform`].
pub const WAVEFORM_SAMPLES: usize = 128;

/// Number of log-scaled magnitude buckets stored in [`AudioTelemetry::fft_bins`].
pub const FFT_BINS: usize = 64;

/// Lock-free / wait-free visual audio snapshot published via `triple_buffer`.
#[derive(Debug, Clone, Copy)]
pub struct AudioTelemetry {
    /// Downsampled mono time-domain oscilloscope ring.
    pub waveform: [f32; WAVEFORM_SAMPLES],
    /// Normalized `0.0..=1.0` log-scaled FFT magnitude spectrum.
    pub fft_bins: [f32; FFT_BINS],
    /// Overall stereo-mix RMS amplitude (`0.0..=1.0`).
    pub rms_level: f32,
    /// Decaying transient peak level (drives percussion stroke widening).
    pub peak_transient: f32,
    /// Sub-bass `0..120 Hz` energy (drives isometric wet-floor shockwave ripples).
    pub sub_bass_energy: f32,
    /// Mid-band `120..2500 Hz` energy.
    pub mid_energy: f32,
    /// High-band `>2500 Hz` energy.
    pub high_energy: f32,
    /// Per-slot live VU amplitude (`0.0..=1.0`) for Aoi's jacket / Portable Rack meters.
    pub slot_envelopes: [f32; 4],
    /// Percussive / Drum Machine RMS energy (`0.0..=1.0`).
    pub beat_energy: f32,
    /// Harmonic Pad bus RMS energy (`0.0..=1.0`).
    pub pad_energy: f32,
    /// Per-channel RMS energy for Stems `1–4` (`[Lead, Bass, Pads, Beat]`, `0.0..=1.0`).
    pub channel_rms: [f32; 4],
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self {
            waveform: [0.0; WAVEFORM_SAMPLES],
            fft_bins: [0.0; FFT_BINS],
            rms_level: 0.0,
            peak_transient: 0.0,
            sub_bass_energy: 0.0,
            mid_energy: 0.0,
            high_energy: 0.0,
            slot_envelopes: [0.0; 4],
            beat_energy: 0.0,
            pad_energy: 0.0,
            channel_rms: [0.0; 4],
        }
    }
}
