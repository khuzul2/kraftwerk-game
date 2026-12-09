//! Deterministic Bjorklund Euclidean rhythm generator, Turing Machine shift register,
//! and 4-beat × 2-octave Dark Scale Piano Roll sequencer.

use game_data::{
    midi_to_hz, DarkScale, PatchCartridge, PianoRollStep, SequencerConfig, SlotType,
};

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

/// Output event produced by a `SlotSequencer` on an active Piano Roll step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequencerEvent {
    pub midi_note: u8,
    pub hz: f32,
    pub accent: bool,
    pub slide: bool,
    pub step_idx: u8,
    pub pitch_norm: f32,
}

/// Per-slot deterministic 4-beat × 2-octave Piano Roll sequencer with Dark Scale quantization.
#[derive(Debug, Clone)]
pub struct SlotSequencer {
    pub slot_type: SlotType,
    pub current_step: u8,
    pub last_step_idx: u8,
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
            slot_type: SlotType::from_index(slot_index).unwrap_or(SlotType::LeadArp),
            current_step: 0,
            last_step_idx: 0,
            arp_cursor: 0,
            arp_dir: 1,
            turing: TuringRegister::new(seed),
            last_midi: 60,
        }
    }

    /// Evaluates step `step_16 % 16` against the patch's 4-beat × 2-octave `PianoRollPattern`.
    ///
    /// When `force_trigger` is `true` and `step_16` is a rest, scans forward for the next active
    /// step (or falls back to degree `0`) so Frame-1 taps always respond immediately.
    #[allow(clippy::too_many_arguments)]
    pub fn step_piano_roll(
        &mut self,
        cfg: &SequencerConfig,
        slot_type: SlotType,
        step_16: u8,
        root_midi: u8,
        district_scale: DarkScale,
        free_pitch_override: bool,
        force_trigger: bool,
        force_accent: bool,
    ) -> Option<SequencerEvent> {
        let roll = cfg.effective_piano_roll(slot_type);
        let base_step = step_16 % 16;

        let (chosen_idx, chosen_step) = if roll.steps[base_step as usize].degree.is_some() {
            (base_step, roll.steps[base_step as usize])
        } else if force_trigger {
            let mut found = None;
            for offset in 1..16u8 {
                let candidate_idx = (base_step + offset) % 16;
                let candidate = roll.steps[candidate_idx as usize];
                if candidate.degree.is_some() {
                    found = Some((candidate_idx, candidate));
                    break;
                }
            }
            found.unwrap_or((
                base_step,
                PianoRollStep {
                    degree: Some(0),
                    accent: force_accent,
                    slide: false,
                },
            ))
        } else {
            self.last_step_idx = base_step;
            self.current_step = (base_step + 1) % 16;
            return None;
        };

        self.last_step_idx = chosen_idx;
        self.current_step = (chosen_idx + 1) % 16;

        let scale = cfg.scale_override.unwrap_or(district_scale);
        let max_deg = (scale.intervals().len() * 2).saturating_sub(1).min(15) as u8;
        let deg = chosen_step.degree.unwrap_or(0).min(max_deg);

        // Advance Turing register deterministically even when Piano Roll governs notes
        if cfg.turing_mutate > 0.01 {
            let _ = self.turing.step_and_sample(cfg.turing_mutate);
        }

        let midi_note = if free_pitch_override {
            (i32::from(root_midi) + i32::from(cfg.octave_offset) * 12 + i32::from(deg))
                .clamp(24, 108) as u8
        } else {
            scale.quantize_degree(root_midi, i32::from(deg), cfg.octave_offset)
        };
        self.last_midi = midi_note;

        let accent = force_accent || chosen_step.accent;
        let slide = chosen_step.slide;
        let hz = midi_to_hz(midi_note as f32);
        let pitch_norm = ((midi_note as f32 - 24.0) / 84.0).clamp(0.0, 1.0);

        Some(SequencerEvent {
            midi_note,
            hz,
            accent,
            slide,
            step_idx: chosen_idx,
            pitch_norm,
        })
    }

    /// Evaluates a `PatchCartridge` directly at 16th-note index `step_16`.
    #[allow(clippy::too_many_arguments)]
    pub fn step_patch(
        &mut self,
        patch: &PatchCartridge,
        step_16: u8,
        root_midi: u8,
        district_scale: DarkScale,
        free_pitch_override: bool,
        force_trigger: bool,
        force_accent: bool,
    ) -> Option<SequencerEvent> {
        self.step_piano_roll(
            &patch.sequencer,
            patch.slot_type,
            step_16,
            root_midi,
            district_scale,
            free_pitch_override,
            force_trigger,
            force_accent,
        )
    }

    /// Advances the sequencer by one 16th-note step using its internal cursor.
    pub fn advance_step(
        &mut self,
        cfg: &SequencerConfig,
        root_midi: u8,
        district_scale: DarkScale,
    ) -> Option<SequencerEvent> {
        self.step_piano_roll(
            cfg,
            self.slot_type,
            self.current_step,
            root_midi,
            district_scale,
            false,
            false,
            false,
        )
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
        self.step_piano_roll(
            cfg,
            self.slot_type,
            self.current_step,
            root_midi,
            district_scale,
            false,
            true,
            force_accent,
        )
        .expect("force_trigger always yields a SequencerEvent")
    }
}
