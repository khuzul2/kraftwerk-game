//! Deterministic Bjorklund Euclidean rhythm generator, Turing Machine shift register, and per-slot sequencer.

use game_data::{midi_to_hz, ArpMode, DarkScale, SequencerConfig};

/// Checks whether step `step` (`0..16`) is active in an MSB-first 16-bit mask.
///
/// Bit 15 corresponds to step 0 and bit 0 corresponds to step 15, matching `.patch.ron` binary masks.
#[inline]
pub fn mask_step(mask: u16, step: u8) -> bool {
    let bit = 15 - (step % 16);
    ((mask >> bit) & 1) != 0
}

/// Computes a Bjorklund Euclidean rhythm `E(pulses, steps, rotation)` packed MSB-first into a `u16`.
///
/// Step `0` sits at bit `15`, step `1` at bit `14`, ..., up to `steps.min(16)`.
pub fn bjorklund(pulses: u8, steps: u8, rotation: u8) -> u16 {
    let n = steps.min(16) as usize;
    if n == 0 || pulses == 0 {
        return 0;
    }

    let k = (pulses as usize).min(n);
    let mut pattern = vec![false; n];

    if k == n {
        pattern.fill(true);
    } else {
        let mut heads: Vec<Vec<bool>> = (0..k).map(|_| vec![true]).collect();
        let mut tails: Vec<Vec<bool>> = (0..(n - k)).map(|_| vec![false]).collect();

        while tails.len() > 1 {
            let pairs = heads.len().min(tails.len());
            let mut next_heads = Vec::with_capacity(pairs);
            for i in 0..pairs {
                let mut combined = heads[i].clone();
                combined.extend_from_slice(&tails[i]);
                next_heads.push(combined);
            }

            let mut next_tails = Vec::new();
            if heads.len() > pairs {
                next_tails.extend_from_slice(&heads[pairs..]);
            } else if tails.len() > pairs {
                next_tails.extend_from_slice(&tails[pairs..]);
            }

            heads = next_heads;
            tails = next_tails;
        }

        let mut raw = Vec::with_capacity(n);
        for h in heads {
            raw.extend(h);
        }
        for t in tails {
            raw.extend(t);
        }

        let rot = (rotation as usize) % n;
        for (i, &val) in raw.iter().enumerate() {
            pattern[(i + rot) % n] = val;
        }
    }

    let mut mask = 0u16;
    for (i, &active) in pattern.iter().enumerate() {
        if active {
            mask |= 1u16 << (15 - i);
        }
    }
    mask
}

/// Deterministic xorshift32-backed 16-step Turing Machine shift register.
#[derive(Debug, Clone)]
pub struct TuringRegister {
    prng_state: u32,
    register: u16,
}

impl TuringRegister {
    /// Creates a new Turing Machine register with a non-zero deterministic seed.
    pub fn new(seed: u32) -> Self {
        Self {
            prng_state: if seed == 0 { 0xA013_0303 } else { seed },
            register: 0b1010_0110_1100_1001,
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.prng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.prng_state = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / ((1u32 << 24) as f32)
    }

    /// Rotates the 16-bit register by one step, mutates the incoming bit with `mutate_prob`,
    /// and returns a deterministic 3-bit scale degree offset (`0..=7`).
    pub fn step_and_sample(&mut self, mutate_prob: f32) -> i32 {
        let msb = (self.register >> 15) & 1;
        let mut next = (self.register << 1) | msb;
        let prob = mutate_prob.clamp(0.0, 1.0);
        if prob > 0.0 && self.next_f32() < prob {
            next ^= 1;
        }
        self.register = next;
        (self.register & 0b111) as i32
    }
}

/// Output event produced by a `SlotSequencer` on an active Euclidean pulse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequencerEvent {
    pub midi_note: u8,
    pub hz: f32,
    pub accent: bool,
    pub slide: bool,
    pub step_idx: u8,
    pub pitch_norm: f32,
}

/// Per-slot deterministic generative sequencer combining Euclidean rhythms, Arp modes,
/// Turing Machine mutation, and TB-303 Accent/Slide masks.
#[derive(Debug, Clone)]
pub struct SlotSequencer {
    pub current_step: u8,
    pub arp_cursor: i32,
    pub arp_dir: i8,
    pub turing: TuringRegister,
    pub last_midi: u8,
}

impl SlotSequencer {
    /// Initializes a deterministic sequencer for a rack slot.
    pub fn new(slot_index: usize) -> Self {
        let seed = 0x51A7_0001_u32.wrapping_add((slot_index as u32).wrapping_mul(0x9E37_79B9));
        Self {
            current_step: 0,
            arp_cursor: 0,
            arp_dir: 1,
            turing: TuringRegister::new(seed),
            last_midi: 60,
        }
    }

    /// Advances the sequencer by one 16th-note step and emits a `SequencerEvent` if active.
    pub fn advance_step(
        &mut self,
        cfg: &SequencerConfig,
        root_midi: u8,
        district_scale: DarkScale,
    ) -> Option<SequencerEvent> {
        let steps = cfg.euclidean.steps.clamp(1, 16);
        let step_idx = self.current_step % steps;
        self.current_step = (step_idx + 1) % steps;

        let euclid_mask = bjorklund(cfg.euclidean.pulses, steps, cfg.euclidean.rotation);
        if !mask_step(euclid_mask, step_idx) {
            return None;
        }

        Some(self.build_event(cfg, step_idx, root_midi, district_scale, false))
    }

    /// Forces an immediate trigger event (used for Frame-1 tap responsiveness) while keeping
    /// sequencer state deterministic.
    pub fn trigger_immediate(
        &mut self,
        cfg: &SequencerConfig,
        root_midi: u8,
        district_scale: DarkScale,
        force_accent: bool,
    ) -> SequencerEvent {
        let steps = cfg.euclidean.steps.clamp(1, 16);
        let step_idx = self.current_step % steps;
        self.current_step = (step_idx + 1) % steps;
        self.build_event(cfg, step_idx, root_midi, district_scale, force_accent)
    }

    fn build_event(
        &mut self,
        cfg: &SequencerConfig,
        step_idx: u8,
        root_midi: u8,
        district_scale: DarkScale,
        force_accent: bool,
    ) -> SequencerEvent {
        let scale = cfg.scale_override.unwrap_or(district_scale);
        let scale_len = scale.intervals().len() as i32;

        let turing_val = self.turing.step_and_sample(cfg.turing_mutate);
        let base_degree = self.next_arp_degree(cfg.arp_mode, scale_len, step_idx);

        // Apply Turing offset gently based on mutation depth; PedalRoot keeps downbeats anchored.
        let degree = if cfg.turing_mutate <= 0.01 {
            base_degree
        } else if cfg.arp_mode == ArpMode::PedalRoot && step_idx.is_multiple_of(2) {
            0
        } else {
            let scaled_offset = ((turing_val % scale_len) as f32 * cfg.turing_mutate).round() as i32;
            base_degree + scaled_offset
        };

        let midi_note = scale.quantize_degree(root_midi, degree, cfg.octave_offset);
        self.last_midi = midi_note;

        let accent = force_accent || mask_step(cfg.accent_mask, step_idx);
        let slide = mask_step(cfg.slide_mask, step_idx);
        let hz = midi_to_hz(midi_note as f32);
        let pitch_norm = ((midi_note as f32 - 24.0) / 84.0).clamp(0.0, 1.0);

        SequencerEvent {
            midi_note,
            hz,
            accent,
            slide,
            step_idx,
            pitch_norm,
        }
    }

    fn next_arp_degree(&mut self, mode: ArpMode, scale_len: i32, step_idx: u8) -> i32 {
        let span = scale_len.max(1);
        match mode {
            ArpMode::Up => {
                let d = self.arp_cursor.rem_euclid(span);
                self.arp_cursor = (self.arp_cursor + 1) % span;
                d
            }
            ArpMode::Down => {
                let d = (span - 1 - self.arp_cursor.rem_euclid(span)).max(0);
                self.arp_cursor = (self.arp_cursor + 1) % span;
                d
            }
            ArpMode::UpDown => {
                let d = self.arp_cursor.clamp(0, span - 1);
                if span > 1 {
                    if self.arp_dir >= 0 {
                        if self.arp_cursor >= span - 1 {
                            self.arp_dir = -1;
                            self.arp_cursor = span - 2;
                        } else {
                            self.arp_cursor += 1;
                        }
                    } else if self.arp_cursor <= 0 {
                        self.arp_dir = 1;
                        self.arp_cursor = 1;
                    } else {
                        self.arp_cursor -= 1;
                    }
                }
                d
            }
            ArpMode::OctaveBounce => {
                if step_idx.is_multiple_of(2) {
                    self.arp_cursor.rem_euclid(span)
                } else {
                    let next = self.arp_cursor.rem_euclid(span) + span;
                    self.arp_cursor = (self.arp_cursor + 1) % span;
                    next
                }
            }
            ArpMode::PedalRoot => {
                if step_idx.is_multiple_of(2) {
                    0
                } else {
                    let d = 1 + (self.arp_cursor.rem_euclid((span - 1).max(1)));
                    self.arp_cursor = (self.arp_cursor + 1) % (span - 1).max(1);
                    d
                }
            }
        }
    }
}
