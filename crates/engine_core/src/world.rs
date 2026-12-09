//! Deterministic 120 Hz `bevy_ecs`-backed simulation world for KRAFTWERK Act I.

use bevy_ecs::prelude::*;
use game_data::{
    Act1ZoneId, AoiAnimState, AoiExpression, EnemyKind, MacroControls, PatchCartridge, SlotType,
    SynthEngine, Waveform,
};
use glam::Vec2;
use kurbo::{Line, Point};

use crate::audio_cmd::{AudioCommand, SfxKind};
use crate::clock::{BeatQuality, MasterClock, SIM_DT};
use crate::physics_compiler::CompiledPatchStats;
use crate::sequencer::SlotSequencer;

const PLAYER_BASE_SPEED: f32 = 6.8;
const PLAYER_DASH_SPEED: f32 = 17.5;
const POLYPHONY_BUDGET: f32 = 16.0;
const HALF_TIME_DURATION_SECS: f32 = 8.0;
const NOISE_GATE_THRESHOLD: f32 = 32.0;

/// Per-tick deterministic input snapshot passed from `app_runner` or tests.
#[derive(Debug, Clone, Default)]
pub struct SimInput {
    pub move_vec: Vec2,
    pub aim_world: Vec2,
    pub slot_held: [bool; 4],
    pub slot_just_pressed: [bool; 4],
    pub dash_pressed: bool,
    pub drop_overload_pressed: bool,
    pub bank_next_pressed: bool,
    pub interact_pressed: bool,
    pub workbench_open: bool,
    pub macro_cutoff_delta: f32,
    pub macro_drive_delta: f32,
}

#[derive(Component, Debug, Clone)]
struct SimId(u64);

#[derive(Component, Debug, Clone)]
struct Player {
    pos: Vec2,
    vel: Vec2,
    aim_dir: Vec2,
    hp: f32,
    max_hp: f32,
    voice_heat: f32,
    overheated_ticks: u16,
    crowd_resonance: f32,
    polyphony_used: f32,
    harmonic_lock_active: bool,
    dash_cooldown_ticks: u16,
    dash_active_ticks: u16,
    dash_dir: Vec2,
    invuln_ticks: u16,
    parry_window_ticks: u16,
    anim_state: AoiAnimState,
    anim_timer_ticks: u16,
    expression: AoiExpression,
    hit_flash_ticks: u16,
    charge_slot: Option<usize>,
    charge_ticks_remaining: u16,
    charge_total_ticks: u16,
    charge_beat_quality: BeatQuality,
}

#[derive(Component, Debug, Clone)]
struct Enemy {
    kind: EnemyKind,
    pos: Vec2,
    vel: Vec2,
    radius: f32,
    hp: f32,
    max_hp: f32,
    shield: f32,
    max_shield: f32,
    gate_threshold: f32,
    gate_breached: bool,
    gate_breach_ticks: u16,
    poise: f32,
    max_poise: f32,
    stagger_ticks: u16,
    boss_phase: u8,
    telegraph_ticks: u16,
    telegraph_max_ticks: u16,
    telegraph_accum: f32,
    action_cooldown_ticks: u16,
    cooldown_accum: f32,
    hit_flash_ticks: u16,
    phase_shift_accum: f32,
}

#[derive(Component, Debug, Clone)]
struct ActiveAttack {
    slot: usize,
    is_radial_wave: bool,
    polyphony_cost: f32,
    waveform: Waveform,
    origin: Vec2,
    pos: Vec2,
    dir: Vec2,
    range: f32,
    speed: f32,
    width: f32,
    damage: f32,
    poise_damage: f32,
    knockback: f32,
    shield_break_mult: f32,
    armor_shred: f32,
    threshold_power: f32,
    accent: bool,
    slide: bool,
    is_echo: bool,
    ticks_alive: u16,
    max_ticks: u16,
    stroke_rgba: [u8; 4],
    emissive_rgba: [u8; 4],
    hit_enemy_ids: Vec<u64>,
}

/// Enemy projectile or shockwave hazard kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HazardKind {
    SineRing,
    StaticBolt,
    TransformerArc,
    SubWave,
}

#[derive(Component, Debug, Clone)]
struct EnemyHazard {
    kind: HazardKind,
    origin: Vec2,
    pos: Vec2,
    vel: Vec2,
    radius: f32,
    max_radius: f32,
    damage: f32,
    ticks_alive: u16,
    life_accum: f32,
    max_ticks: u16,
    parried: bool,
}

#[derive(Component, Debug, Clone)]
struct SlideRibbon {
    slot: usize,
    start: Vec2,
    end: Vec2,
    damage: f32,
    poise_damage: f32,
    stroke_rgba: [u8; 4],
    emissive_rgba: [u8; 4],
    ticks_remaining: u16,
    max_ticks: u16,
    hit_enemy_ids: Vec<u64>,
}

#[derive(Component, Debug, Clone)]
struct PadField {
    center: Vec2,
    radius: f32,
    polyphony_cost: f32,
    ticks_remaining: u16,
    max_ticks: u16,
    stroke_rgba: [u8; 4],
    emissive_rgba: [u8; 4],
}

#[derive(Component, Debug, Clone)]
struct CartridgePickup {
    pos: Vec2,
    cartridge_index: usize,
    label: String,
}

#[derive(Debug, Clone, Copy)]
struct PendingHit {
    attack_sim_id: u64,
    enemy_id: u64,
    damage: f32,
    poise_damage: f32,
    shield_break_mult: f32,
    armor_shred: f32,
    threshold_power: f32,
    impulse: Vec2,
    accent: bool,
}

#[derive(Debug, Clone)]
struct DelayedEcho {
    trigger_at_tick: u64,
    slot: usize,
    origin: Vec2,
    dir: Vec2,
    stats: CompiledPatchStats,
    damage_scale: f32,
    accent: bool,
}

#[derive(Debug, Clone)]
struct FloatingTextItem {
    id: u64,
    pos: Vec2,
    text: String,
    color: [u8; 4],
    ticks_remaining: u16,
}

#[derive(Debug, Clone)]
struct SoundcheckHit {
    tick: u64,
    damage: f32,
    poise_damage: f32,
    threshold_power: f32,
}

/// Live Soundcheck Dummy DPS and poise telemetry shown in the Hub / Workbench.
#[derive(Debug, Clone, Default)]
pub struct SoundcheckTelemetry {
    pub live_dps: f32,
    pub last_hit_damage: f32,
    pub last_poise_damage: f32,
    pub last_threshold_power: f32,
    pub dummy_poise_ratio: f32,
    pub total_hits: u32,
}

#[derive(Resource, Debug, Clone)]
struct RackState {
    banks: [[PatchCartridge; 4]; 3],
    inventory: Vec<PatchCartridge>,
    active_bank: usize,
    compiled: [CompiledPatchStats; 4],
    sequencers: [SlotSequencer; 4],
    last_shot_end: [Option<(Vec2, u64)>; 4],
    slot_cooldown_ticks: [u16; 4],
    last_midi_notes: [u8; 4],
}

impl RackState {
    fn new_starter() -> Self {
        let all = PatchCartridge::starter_cartridges();
        let s0 = all[0].clone();
        let s1 = all[1].clone();
        let s2 = all[2].clone();
        let s3 = all[3].clone();

        let bank0 = [s0.clone(), s1.clone(), s2.clone(), s3.clone()];
        let bank1 = [s0.clone(), s1.clone(), s2.clone(), s3.clone()];
        let bank2 = [s0, s1, s2, s3];

        let compiled = [
            CompiledPatchStats::compile(&bank0[0]),
            CompiledPatchStats::compile(&bank0[1]),
            CompiledPatchStats::compile(&bank0[2]),
            CompiledPatchStats::compile(&bank0[3]),
        ];

        Self {
            banks: [bank0, bank1, bank2],
            inventory: all[0..4].to_vec(),
            active_bank: 0,
            compiled,
            sequencers: [
                SlotSequencer::new(0),
                SlotSequencer::new(1),
                SlotSequencer::new(2),
                SlotSequencer::new(3),
            ],
            last_shot_end: [None, None, None, None],
            slot_cooldown_ticks: [0; 4],
            last_midi_notes: [33, 57, 57, 69],
        }
    }

    fn active_slots(&self) -> &[PatchCartridge; 4] {
        &self.banks[self.active_bank]
    }

    fn recompile_all(&mut self) {
        for i in 0..4 {
            self.compiled[i] = CompiledPatchStats::compile(&self.banks[self.active_bank][i]);
        }
    }
}

#[derive(Resource, Debug, Clone)]
struct SimState {
    next_id: u64,
    zone: Act1ZoneId,
    wave_index: u8,
    total_waves: u8,
    arena_half_size: Vec2,
    portal_pos: Option<Vec2>,
    portal_open: bool,
    workbench_pos: Option<Vec2>,
    eviction_notice_pos: Option<Vec2>,
    workbench_open: bool,
    dialogue_index: usize,
    zone_ticks: u64,
    delayed_echoes: Vec<DelayedEcho>,
    floating_texts: Vec<FloatingTextItem>,
    soundcheck_hits: Vec<SoundcheckHit>,
    soundcheck_total_hits: u32,
    soundcheck_last_dmg: f32,
    soundcheck_last_poise: f32,
    soundcheck_last_threshold: f32,
    collected_indices: Vec<usize>,
}

/// Read-only snapshot of Aoi's current state for `vector_render` and `anim_rig`.
#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub pos: Vec2,
    pub vel: Vec2,
    pub aim_dir: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub voice_heat: f32,
    pub overheated: bool,
    pub crowd_resonance: f32,
    pub polyphony_used: f32,
    pub polyphony_budget: f32,
    pub harmonic_lock_active: bool,
    pub active_bank: usize,
    pub anim_state: AoiAnimState,
    pub anim_timer_ticks: u16,
    pub expression: AoiExpression,
    pub is_dashing: bool,
    pub is_parrying: bool,
    pub hit_flash: bool,
    pub charge_progress: Option<(usize, f32)>,
}

/// Read-only snapshot of a single Rack slot for HUD & Workbench rendering.
#[derive(Debug, Clone)]
pub struct SlotHudSnapshot {
    pub slot_type: SlotType,
    pub patch_name: String,
    pub stroke_rgba: [u8; 4],
    pub emissive_rgba: [u8; 4],
    pub current_step: u8,
    pub total_steps: u8,
    pub range: f32,
    pub base_damage: f32,
    pub threshold_power: f32,
    pub shield_break_mult: f32,
    pub polyphony_cost: f32,
}

/// Read-only snapshot of an enemy or the Soundcheck Dummy.
#[derive(Debug, Clone)]
pub struct EnemySnapshot {
    pub id: u64,
    pub kind: EnemyKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub shield: f32,
    pub max_shield: f32,
    pub gate_threshold: f32,
    pub gate_breached: bool,
    pub poise: f32,
    pub max_poise: f32,
    pub staggered: bool,
    pub boss_phase: u8,
    pub telegraph_ratio: f32,
    pub hit_flash: bool,
}

/// Read-only snapshot of an active player waveform projectile or slash.
#[derive(Debug, Clone)]
pub struct AttackSnapshot {
    pub id: u64,
    pub slot: usize,
    pub waveform: Waveform,
    pub origin: Vec2,
    pub pos: Vec2,
    pub dir: Vec2,
    pub width: f32,
    pub accent: bool,
    pub slide: bool,
    pub is_echo: bool,
    pub age_norm: f32,
    pub stroke_rgba: [u8; 4],
    pub emissive_rgba: [u8; 4],
}

/// Read-only snapshot of a continuous TB-303 slide Bézier arc.
#[derive(Debug, Clone)]
pub struct SlideRibbonSnapshot {
    pub id: u64,
    pub slot: usize,
    pub start: Vec2,
    pub end: Vec2,
    pub alpha: f32,
    pub stroke_rgba: [u8; 4],
    pub emissive_rgba: [u8; 4],
}

/// Read-only snapshot of a `PadTexture` time-dilation/regen dome.
#[derive(Debug, Clone)]
pub struct PadFieldSnapshot {
    pub id: u64,
    pub center: Vec2,
    pub radius: f32,
    pub alpha: f32,
    pub stroke_rgba: [u8; 4],
    pub emissive_rgba: [u8; 4],
}

/// Read-only snapshot of an enemy hazard projectile or ring.
#[derive(Debug, Clone)]
pub struct HazardSnapshot {
    pub id: u64,
    pub kind: HazardKind,
    pub origin: Vec2,
    pub pos: Vec2,
    pub radius: f32,
    pub parried: bool,
    pub age_norm: f32,
}

/// Read-only snapshot of a collectible `.patch.ron` cartridge pickup.
#[derive(Debug, Clone)]
pub struct PickupSnapshot {
    pub id: u64,
    pub pos: Vec2,
    pub cartridge_index: usize,
    pub label: String,
}

/// Read-only snapshot of floating combat telemetry text.
#[derive(Debug, Clone)]
pub struct FloatingTextSnapshot {
    pub id: u64,
    pub pos: Vec2,
    pub text: String,
    pub color: [u8; 4],
    pub alpha: f32,
}

/// Read-only snapshot of the Master BPM clock.
#[derive(Debug, Clone, Copy)]
pub struct ClockSnapshot {
    pub bpm: f32,
    pub beat_phase: f64,
    pub beat_in_bar: u8,
    pub beat_pulse: f32,
    pub sixteenth_index: u64,
    pub bar_index: u64,
    pub half_time_remaining: f32,
    pub is_half_time: bool,
}

/// Complete immutable snapshot consumed by `vector_render` and `anim_rig`.
#[derive(Debug, Clone)]
pub struct RenderSnapshot {
    pub tick: u64,
    pub zone: Act1ZoneId,
    pub wave_index: u8,
    pub total_waves: u8,
    pub arena_half_size: Vec2,
    pub portal_pos: Option<Vec2>,
    pub portal_open: bool,
    pub workbench_pos: Option<Vec2>,
    pub eviction_notice_pos: Option<Vec2>,
    pub player: PlayerSnapshot,
    pub rack_slots: [SlotHudSnapshot; 4],
    pub enemies: Vec<EnemySnapshot>,
    pub attacks: Vec<AttackSnapshot>,
    pub slide_ribbons: Vec<SlideRibbonSnapshot>,
    pub pad_fields: Vec<PadFieldSnapshot>,
    pub hazards: Vec<HazardSnapshot>,
    pub pickups: Vec<PickupSnapshot>,
    pub floating_texts: Vec<FloatingTextSnapshot>,
    pub narrative_speaker: &'static str,
    pub narrative_text: &'static str,
    pub clock: ClockSnapshot,
    pub soundcheck: SoundcheckTelemetry,
    pub workbench_open: bool,
}

/// Deterministic 120 Hz simulation world backed by `bevy_ecs::World`.
pub struct GameWorld {
    ecs: World,
    clock: MasterClock,
    pending_audio: Vec<AudioCommand>,
    cached_snapshot: RenderSnapshot,
}

impl GameWorld {
    /// Creates a new `GameWorld` starting at `TitleIntro` (or transition cleanly to Hub).
    pub fn new() -> Self {
        Self::with_zone(Act1ZoneId::TitleIntro)
    }

    /// Creates a new `GameWorld` initialized directly into a specific Act I zone.
    pub fn with_zone(initial_zone: Act1ZoneId) -> Self {
        let mut ecs = World::new();
        let rack = RackState::new_starter();
        let profile = initial_zone.audio_profile();

        let sim = SimState {
            next_id: 1,
            zone: initial_zone,
            wave_index: 0,
            total_waves: 0,
            arena_half_size: Vec2::new(10.0, 7.5),
            portal_pos: None,
            portal_open: false,
            workbench_pos: None,
            eviction_notice_pos: None,
            workbench_open: false,
            dialogue_index: 0,
            zone_ticks: 0,
            delayed_echoes: Vec::new(),
            floating_texts: Vec::new(),
            soundcheck_hits: Vec::new(),
            soundcheck_total_hits: 0,
            soundcheck_last_dmg: 0.0,
            soundcheck_last_poise: 0.0,
            soundcheck_last_threshold: 0.0,
            collected_indices: Vec::new(),
        };

        ecs.insert_resource(rack);
        ecs.insert_resource(sim);

        ecs.spawn((
            SimId(0),
            Player {
                pos: Vec2::ZERO,
                vel: Vec2::ZERO,
                aim_dir: Vec2::X,
                hp: 100.0,
                max_hp: 100.0,
                voice_heat: 0.0,
                overheated_ticks: 0,
                crowd_resonance: 0.0,
                polyphony_used: 0.0,
                harmonic_lock_active: false,
                dash_cooldown_ticks: 0,
                dash_active_ticks: 0,
                dash_dir: Vec2::X,
                invuln_ticks: 0,
                parry_window_ticks: 0,
                anim_state: AoiAnimState::Idle,
                anim_timer_ticks: 0,
                expression: AoiExpression::Focused,
                hit_flash_ticks: 0,
                charge_slot: None,
                charge_ticks_remaining: 0,
                charge_total_ticks: 0,
                charge_beat_quality: BeatQuality::OffBeat,
            },
        ));

        let dummy_snapshot = RenderSnapshot {
            tick: 0,
            zone: initial_zone,
            wave_index: 0,
            total_waves: 0,
            arena_half_size: Vec2::new(10.0, 7.5),
            portal_pos: None,
            portal_open: false,
            workbench_pos: None,
            eviction_notice_pos: None,
            player: PlayerSnapshot {
                pos: Vec2::ZERO,
                vel: Vec2::ZERO,
                aim_dir: Vec2::X,
                hp: 100.0,
                max_hp: 100.0,
                voice_heat: 0.0,
                overheated: false,
                crowd_resonance: 0.0,
                polyphony_used: 0.0,
                polyphony_budget: POLYPHONY_BUDGET,
                harmonic_lock_active: false,
                active_bank: 0,
                anim_state: AoiAnimState::Idle,
                anim_timer_ticks: 0,
                expression: AoiExpression::Focused,
                is_dashing: false,
                is_parrying: false,
                hit_flash: false,
                charge_progress: None,
            },
            rack_slots: std::array::from_fn(|i| SlotHudSnapshot {
                slot_type: SlotType::from_index(i).unwrap_or(SlotType::LeadArp),
                patch_name: String::new(),
                stroke_rgba: [0, 245, 212, 255],
                emissive_rgba: [0, 245, 212, 255],
                current_step: 0,
                total_steps: 16,
                range: 4.0,
                base_damage: 20.0,
                threshold_power: 20.0,
                shield_break_mult: 1.0,
                polyphony_cost: 1.0,
            }),
            enemies: Vec::new(),
            attacks: Vec::new(),
            slide_ribbons: Vec::new(),
            pad_fields: Vec::new(),
            hazards: Vec::new(),
            pickups: Vec::new(),
            floating_texts: Vec::new(),
            narrative_speaker: "",
            narrative_text: "",
            clock: ClockSnapshot {
                bpm: profile.bpm,
                beat_phase: 0.0,
                beat_in_bar: 0,
                beat_pulse: 1.0,
                sixteenth_index: 0,
                bar_index: 0,
                half_time_remaining: 0.0,
                is_half_time: false,
            },
            soundcheck: SoundcheckTelemetry::default(),
            workbench_open: false,
        };

        let mut world = Self {
            ecs,
            clock: MasterClock::new(profile.bpm),
            pending_audio: Vec::new(),
            cached_snapshot: dummy_snapshot,
        };
        world.enter_zone(initial_zone);
        world.refresh_snapshot();
        world
    }

    /// Returns the active Act I zone.
    pub fn zone(&self) -> Act1ZoneId {
        self.ecs.resource::<SimState>().zone
    }

    /// Returns the current simulation tick.
    pub fn tick(&self) -> u64 {
        self.clock.tick
    }

    /// Returns the MasterClock reference.
    pub fn clock(&self) -> &MasterClock {
        &self.clock
    }

    /// Returns a cloned slice of all unlocked cartridges in the player's inventory.
    pub fn inventory(&self) -> Vec<PatchCartridge> {
        self.ecs.resource::<RackState>().inventory.clone()
    }

    /// Returns the currently equipped patch for `slot` (`0..=3`).
    pub fn slot_patch(&self, slot: usize) -> Option<&PatchCartridge> {
        self.ecs
            .resource::<RackState>()
            .active_slots()
            .get(slot)
    }

    /// Replaces the cartridge in `slot` on the active Rack Bank and updates `synth_dsp`.
    pub fn set_slot_patch(&mut self, slot: usize, patch: PatchCartridge) {
        if slot >= 4 {
            return;
        }
        {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let bank = rack.active_bank;
            rack.banks[bank][slot] = patch.clone();
            rack.compiled[slot] = CompiledPatchStats::compile(&patch);
        }
        self.pending_audio.push(AudioCommand::UpdatePatch {
            slot,
            patch: Box::new(patch),
        });
        self.refresh_snapshot();
    }

    /// Applies Two-Layer Workbench Macro Mode controls to `slot` on the active Rack Bank.
    pub fn apply_macro_controls(&mut self, slot: usize, macros: MacroControls) {
        if slot >= 4 {
            return;
        }
        let updated = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let bank = rack.active_bank;
            let patch = &mut rack.banks[bank][slot];
            macros.apply_to_patch(patch);
            let cloned = patch.clone();
            rack.compiled[slot] = CompiledPatchStats::compile(&cloned);
            cloned
        };
        self.pending_audio.push(AudioCommand::UpdatePatch {
            slot,
            patch: Box::new(updated),
        });
        self.refresh_snapshot();
    }

    /// Selects a quick-swap Rack Bank (`0..=2`).
    pub fn select_bank(&mut self, bank_idx: usize) {
        let idx = bank_idx % 3;
        let patches: [PatchCartridge; 4] = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            if rack.active_bank == idx {
                return;
            }
            rack.active_bank = idx;
            rack.recompile_all();
            rack.active_slots().clone()
        };
        for (slot, patch) in patches.into_iter().enumerate() {
            self.pending_audio.push(AudioCommand::UpdatePatch {
                slot,
                patch: Box::new(patch),
            });
        }
        self.refresh_snapshot();
    }

    /// Restarts Act I cleanly in `NeukoellnWgHub` while preserving unlocked cartridges.
    pub fn restart_act1(&mut self) {
        self.enter_zone(Act1ZoneId::NeukoellnWgHub);
        self.refresh_snapshot();
    }

    /// Advances the deterministic 120 Hz simulation by 1 tick and returns emitted `AudioCommand`s.
    pub fn step(&mut self, input: &SimInput) -> Vec<AudioCommand> {
        let mut cmds = Vec::new();
        cmds.append(&mut self.pending_audio);

        let was_half_time = self.clock.is_half_time();
        self.clock.step();
        let tick = self.clock.tick;
        let half_time = self.clock.is_half_time();

        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.zone_ticks += 1;
            sim.workbench_open = input.workbench_open;
        }

        if was_half_time && !half_time {
            let zone = self.ecs.resource::<SimState>().zone;
            let profile = zone.audio_profile();
            cmds.push(AudioCommand::SetZoneMusic {
                bpm: profile.bpm,
                root_midi: profile.root_midi,
                scale: profile.scale,
                intensity: zone_music_intensity(zone),
                half_time: false,
            });
        }

        if self.clock.just_crossed_beat {
            cmds.push(AudioCommand::BackingPulse {
                beat_in_bar: self.clock.beat_in_bar(),
                is_half_time: half_time,
            });
        }

        let current_zone = self.ecs.resource::<SimState>().zone;
        if current_zone == Act1ZoneId::TitleIntro {
            if input.interact_pressed || input.dash_pressed || input.slot_just_pressed.iter().any(|&p| p) {
                self.enter_zone(Act1ZoneId::NeukoellnWgHub);
                cmds.append(&mut self.pending_audio);
            }
            self.refresh_snapshot();
            return cmds;
        }

        if current_zone == Act1ZoneId::Act1Victory {
            if input.interact_pressed {
                self.enter_zone(Act1ZoneId::NeukoellnWgHub);
                cmds.append(&mut self.pending_audio);
            }
            self.refresh_snapshot();
            return cmds;
        }

        // Bank quick-swap
        if input.bank_next_pressed {
            let next_bank = (self.ecs.resource::<RackState>().active_bank + 1) % 3;
            self.select_bank(next_bank);
            cmds.append(&mut self.pending_audio);
            let pos = self.player_pos();
            self.spawn_floating_text(
                pos + Vec2::new(0.0, 1.1),
                format!("BANK {}", next_bank + 1),
                [0, 245, 212, 255],
            );
        }

        // Live in-combat Macro Wheel adjustments (Slot 2 / LeadArp)
        if input.macro_cutoff_delta.abs() > 1e-4 || input.macro_drive_delta.abs() > 1e-4 {
            let updated = {
                let mut rack = self.ecs.resource_mut::<RackState>();
                let bank = rack.active_bank;
                let patch = &mut rack.banks[bank][1];
                let SynthEngine::Subtractive {
                    filter, fx_chain, ..
                } = &mut patch.engine;
                let factor = 2.0_f32.powf(input.macro_cutoff_delta * 0.5);
                filter.cutoff_hz = (filter.cutoff_hz * factor).clamp(160.0, 5800.0);
                for node in fx_chain.iter_mut() {
                    if let game_data::FxNode::DiodeClipper { drive_db } = node {
                        *drive_db = (*drive_db + input.macro_drive_delta * 4.0).clamp(0.0, 22.0);
                    }
                }
                let cloned = patch.clone();
                rack.compiled[1] = CompiledPatchStats::compile(&cloned);
                cloned
            };
            cmds.push(AudioCommand::UpdatePatch {
                slot: 1,
                patch: Box::new(updated),
            });
        }

        // Handle player movement, dash, Drop Overload, and slot firing
        self.step_player(input, tick, &mut cmds);

        // Process scheduled tape-delay phantom echoes
        self.step_delayed_echoes(tick, &mut cmds);

        // Step active player attacks, slide ribbons, and pad fields
        self.step_attacks_and_fields(tick, &mut cmds);

        // Step enemies and hazards (50% speed during Half-Time Drop or inside PadField)
        self.step_enemies_and_hazards(tick, &mut cmds);

        // Collect cartridge pickups
        self.step_pickups(&mut cmds);

        // Clean up expired floating text & update Soundcheck telemetry
        self.step_telemetry_and_ui(tick);

        // Check wave progression, boss phases, player death fallback, and portal transition
        self.step_zone_and_waves(input, &mut cmds);

        self.refresh_snapshot();
        cmds
    }

    /// Returns the immutable `RenderSnapshot` for `vector_render` and `anim_rig`.
    pub fn snapshot(&self) -> RenderSnapshot {
        self.cached_snapshot.clone()
    }

    fn refresh_snapshot(&mut self) {
        let mut enemies = self.collect_enemies_snapshot();
        enemies.sort_by_key(|e| e.id);

        let mut attacks = self.collect_attacks_snapshot();
        attacks.sort_by_key(|a| a.id);

        let mut slide_ribbons = self.collect_ribbons_snapshot();
        slide_ribbons.sort_by_key(|r| r.id);

        let mut pad_fields = self.collect_pads_snapshot();
        pad_fields.sort_by_key(|p| p.id);

        let mut hazards = self.collect_hazards_snapshot();
        hazards.sort_by_key(|h| h.id);

        let mut pickups = self.collect_pickups_snapshot();
        pickups.sort_by_key(|p| p.id);

        let player_raw = self
            .ecs
            .query::<&Player>()
            .iter(&self.ecs)
            .next()
            .expect("Player entity must exist")
            .clone();

        let sim = self.ecs.resource::<SimState>();
        let rack = self.ecs.resource::<RackState>();

        let player = PlayerSnapshot {
            pos: player_raw.pos,
            vel: player_raw.vel,
            aim_dir: player_raw.aim_dir,
            hp: player_raw.hp,
            max_hp: player_raw.max_hp,
            voice_heat: player_raw.voice_heat,
            overheated: player_raw.overheated_ticks > 0,
            crowd_resonance: player_raw.crowd_resonance,
            polyphony_used: player_raw.polyphony_used,
            polyphony_budget: POLYPHONY_BUDGET,
            harmonic_lock_active: player_raw.harmonic_lock_active,
            active_bank: rack.active_bank,
            anim_state: player_raw.anim_state,
            anim_timer_ticks: player_raw.anim_timer_ticks,
            expression: player_raw.expression,
            is_dashing: player_raw.dash_active_ticks > 0,
            is_parrying: player_raw.parry_window_ticks > 0,
            hit_flash: player_raw.hit_flash_ticks > 0,
            charge_progress: player_raw.charge_slot.map(|s| {
                let total = player_raw.charge_total_ticks.max(1) as f32;
                let done = (player_raw.charge_total_ticks - player_raw.charge_ticks_remaining) as f32;
                (s, (done / total).clamp(0.0, 1.0))
            }),
        };

        let slots = rack.active_slots();
        let rack_slots = std::array::from_fn(|i| SlotHudSnapshot {
            slot_type: slots[i].slot_type,
            patch_name: slots[i].patch_name.clone(),
            stroke_rgba: rack.compiled[i].stroke_rgba,
            emissive_rgba: rack.compiled[i].emissive_rgba,
            current_step: rack.sequencers[i].current_step,
            total_steps: slots[i].sequencer.euclidean.steps.clamp(1, 16),
            range: rack.compiled[i].range,
            base_damage: rack.compiled[i].base_damage,
            threshold_power: rack.compiled[i].threshold_power,
            shield_break_mult: rack.compiled[i].shield_break_mult,
            polyphony_cost: rack.compiled[i].polyphony_cost,
        });

        let floating_texts = sim
            .floating_texts
            .iter()
            .map(|f| FloatingTextSnapshot {
                id: f.id,
                pos: f.pos,
                text: f.text.clone(),
                color: f.color,
                alpha: (f.ticks_remaining as f32 / 30.0).clamp(0.0, 1.0),
            })
            .collect();

        let beats = sim.zone.dialogue_beats();
        let (speaker, text) = if beats.is_empty() {
            ("", "")
        } else {
            let beat = &beats[sim.dialogue_index % beats.len()];
            (beat.speaker, beat.text)
        };

        let soundcheck = self.compute_soundcheck_telemetry(&enemies);

        self.cached_snapshot = RenderSnapshot {
            tick: self.clock.tick,
            zone: sim.zone,
            wave_index: sim.wave_index,
            total_waves: sim.total_waves,
            arena_half_size: sim.arena_half_size,
            portal_pos: sim.portal_pos,
            portal_open: sim.portal_open,
            workbench_pos: sim.workbench_pos,
            eviction_notice_pos: sim.eviction_notice_pos,
            player,
            rack_slots,
            enemies,
            attacks,
            slide_ribbons,
            pad_fields,
            hazards,
            pickups,
            floating_texts,
            narrative_speaker: speaker,
            narrative_text: text,
            clock: ClockSnapshot {
                bpm: self.clock.bpm,
                beat_phase: self.clock.beat_phase,
                beat_in_bar: self.clock.beat_in_bar(),
                beat_pulse: self.clock.beat_pulse,
                sixteenth_index: self.clock.sixteenth_index,
                bar_index: self.clock.bar_index,
                half_time_remaining: self.clock.half_time_remaining,
                is_half_time: self.clock.is_half_time(),
            },
            soundcheck,
            workbench_open: sim.workbench_open,
        };
    }

    /// Computes a deterministic 64-bit FNV-1a state hash for replay and determinism verification.
    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |hash: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *hash ^= b as u64;
                *hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        };

        let snap = self.snapshot();
        mix(&mut h, &snap.tick.to_le_bytes());
        mix(&mut h, &(snap.zone as u8).to_le_bytes());
        mix(&mut h, &[snap.wave_index, snap.total_waves]);
        mix(&mut h, &snap.clock.beat_phase.to_bits().to_le_bytes());
        mix(&mut h, &snap.clock.sixteenth_index.to_le_bytes());
        mix(&mut h, &snap.clock.half_time_remaining.to_bits().to_le_bytes());

        mix(&mut h, &snap.player.pos.x.to_bits().to_le_bytes());
        mix(&mut h, &snap.player.pos.y.to_bits().to_le_bytes());
        mix(&mut h, &snap.player.hp.to_bits().to_le_bytes());
        mix(&mut h, &snap.player.voice_heat.to_bits().to_le_bytes());
        mix(&mut h, &snap.player.crowd_resonance.to_bits().to_le_bytes());
        mix(&mut h, &(snap.player.active_bank as u64).to_le_bytes());
        mix(&mut h, &(snap.player.anim_state as u8).to_le_bytes());

        for slot in &snap.rack_slots {
            mix(&mut h, &[slot.current_step, slot.total_steps]);
        }

        for e in &snap.enemies {
            mix(&mut h, &e.id.to_le_bytes());
            mix(&mut h, &e.pos.x.to_bits().to_le_bytes());
            mix(&mut h, &e.pos.y.to_bits().to_le_bytes());
            mix(&mut h, &e.hp.to_bits().to_le_bytes());
            mix(&mut h, &e.shield.to_bits().to_le_bytes());
            mix(&mut h, &[e.gate_breached as u8, e.boss_phase]);
        }

        for a in &snap.attacks {
            mix(&mut h, &a.id.to_le_bytes());
            mix(&mut h, &a.pos.x.to_bits().to_le_bytes());
            mix(&mut h, &a.pos.y.to_bits().to_le_bytes());
        }

        for hz in &snap.hazards {
            mix(&mut h, &hz.id.to_le_bytes());
            mix(&mut h, &hz.pos.x.to_bits().to_le_bytes());
            mix(&mut h, &hz.pos.y.to_bits().to_le_bytes());
            mix(&mut h, &hz.radius.to_bits().to_le_bytes());
        }

        for p in &snap.pickups {
            mix(&mut h, &p.id.to_le_bytes());
        }

        h
    }

    fn player_pos(&mut self) -> Vec2 {
        self.ecs
            .query::<&Player>()
            .iter(&self.ecs)
            .next()
            .map(|p| p.pos)
            .unwrap_or(Vec2::ZERO)
    }

    fn enter_zone(&mut self, zone: Act1ZoneId) {
        log::debug!("Entering Act I zone: {:?}", zone);
        // Despawn dynamic entities (keep Player)
        let to_despawn: Vec<Entity> = self
            .ecs
            .query_filtered::<Entity, Or<(
                With<Enemy>,
                With<ActiveAttack>,
                With<EnemyHazard>,
                With<SlideRibbon>,
                With<PadField>,
                With<CartridgePickup>,
            )>>()
            .iter(&self.ecs)
            .collect();
        for e in to_despawn {
            self.ecs.despawn(e);
        }

        let profile = zone.audio_profile();
        self.clock.set_bpm(profile.bpm);
        self.clock.half_time_remaining = 0.0;

        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.zone = zone;
            sim.wave_index = 1;
            sim.zone_ticks = 0;
            sim.dialogue_index = 0;
            sim.delayed_echoes.clear();
            sim.floating_texts.clear();

            match zone {
                Act1ZoneId::TitleIntro => {
                    sim.total_waves = 0;
                    sim.arena_half_size = Vec2::new(10.0, 7.5);
                    sim.portal_pos = None;
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::NeukoellnWgHub => {
                    sim.total_waves = 0;
                    sim.arena_half_size = Vec2::new(10.0, 7.5);
                    sim.portal_pos = Some(Vec2::new(4.2, -1.6));
                    sim.portal_open = true;
                    sim.workbench_pos = Some(Vec2::new(-1.8, -3.2));
                    sim.eviction_notice_pos = Some(Vec2::new(2.2, -2.8));
                }
                Act1ZoneId::SpaetiAlleyRun1 => {
                    sim.total_waves = 2;
                    sim.arena_half_size = Vec2::new(12.5, 8.5);
                    sim.portal_pos = Some(Vec2::new(11.0, 0.0));
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::TransformerYardRun2 => {
                    sim.total_waves = 2;
                    sim.arena_half_size = Vec2::new(13.0, 9.0);
                    sim.portal_pos = Some(Vec2::new(11.5, 0.0));
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::EvictionTransformerBoss => {
                    sim.total_waves = 1;
                    sim.arena_half_size = Vec2::new(13.5, 9.5);
                    sim.portal_pos = None;
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::Act1Victory => {
                    sim.total_waves = 0;
                    sim.arena_half_size = Vec2::new(10.0, 7.5);
                    sim.portal_pos = None;
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
            }
        }

        // Position player cleanly at zone entrance
        let spawn_pos = match zone {
            Act1ZoneId::NeukoellnWgHub => Vec2::new(-1.2, -1.0),
            Act1ZoneId::SpaetiAlleyRun1
            | Act1ZoneId::TransformerYardRun2
            | Act1ZoneId::EvictionTransformerBoss => Vec2::new(-8.5, 0.0),
            _ => Vec2::ZERO,
        };
        if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
            p.pos = spawn_pos;
            p.vel = Vec2::ZERO;
            p.aim_dir = Vec2::X;
            p.hp = p.max_hp;
            p.voice_heat = 0.0;
            p.overheated_ticks = 0;
            p.dash_active_ticks = 0;
            p.dash_cooldown_ticks = 0;
            p.invuln_ticks = 0;
            p.parry_window_ticks = 0;
            p.charge_slot = None;
            p.charge_ticks_remaining = 0;
            p.charge_total_ticks = 0;
            p.anim_state = AoiAnimState::Idle;
        }
        {
            let mut rack = self.ecs.resource_mut::<RackState>();
            rack.last_shot_end = [None, None, None, None];
            rack.slot_cooldown_ticks = [0; 4];
        }

        // Spawn zone entities
        match zone {
            Act1ZoneId::NeukoellnWgHub => {
                self.spawn_enemy(EnemyKind::SoundcheckDummy, Vec2::new(0.8, -1.8));
            }
            Act1ZoneId::SpaetiAlleyRun1 => {
                self.spawn_wave_for_zone(zone, 1);
                self.spawn_pickup_if_uncollected(4, Vec2::new(-2.0, -5.0), "05 Overdrive Breaker");
                self.spawn_pickup_if_uncollected(6, Vec2::new(2.0, 5.0), "07 Gate Crusher");
            }
            Act1ZoneId::TransformerYardRun2 => {
                self.spawn_wave_for_zone(zone, 1);
                self.spawn_pickup_if_uncollected(5, Vec2::new(-2.0, 5.2), "06 Phrygian 303 Venom");
                self.spawn_pickup_if_uncollected(7, Vec2::new(3.5, -5.2), "08 Tape Echo Swarm");
            }
            Act1ZoneId::EvictionTransformerBoss => {
                self.spawn_enemy(EnemyKind::EvictionTransformerBoss, Vec2::new(5.5, 0.0));
            }
            _ => {}
        }

        self.pending_audio.push(AudioCommand::SetZoneMusic {
            bpm: profile.bpm,
            root_midi: profile.root_midi,
            scale: profile.scale,
            intensity: zone_music_intensity(zone),
            half_time: false,
        });
    }

    fn spawn_pickup_if_uncollected(&mut self, cartridge_index: usize, pos: Vec2, label: &str) {
        let already = self
            .ecs
            .resource::<SimState>()
            .collected_indices
            .contains(&cartridge_index);
        if already {
            return;
        }
        let id = self.next_id();
        self.ecs.spawn((
            SimId(id),
            CartridgePickup {
                pos,
                cartridge_index,
                label: label.to_string(),
            },
        ));
    }

    fn spawn_wave_for_zone(&mut self, zone: Act1ZoneId, wave: u8) {
        match (zone, wave) {
            (Act1ZoneId::SpaetiAlleyRun1, 1) => {
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.0, -3.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.5, 3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, -2.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, 2.5));
            }
            (Act1ZoneId::SpaetiAlleyRun1, 2) => {
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, 0.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(6.5, -4.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(6.5, 4.5));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.5, 0.0));
            }
            (Act1ZoneId::TransformerYardRun2, 1) => {
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(3.5, -4.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(3.5, 4.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.0, -2.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(8.0, 2.5));
            }
            (Act1ZoneId::TransformerYardRun2, 2) => {
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(6.0, 0.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.5, -4.5));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.5, 4.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.5, 0.0));
            }
            _ => {}
        }
    }

    fn spawn_enemy(&mut self, kind: EnemyKind, pos: Vec2) {
        let id = self.next_id();
        let (radius, hp, shield, gate_threshold, poise, boss_phase, cooldown) = match kind {
            EnemyKind::SoundcheckDummy => (0.65, 500.0, 0.0, 0.0, 100.0, 0, 9999),
            EnemyKind::GroundHum => (0.55, 65.0, 0.0, 0.0, 45.0, 0, 90),
            EnemyKind::StaticGlitch => (0.48, 52.0, 0.0, 0.0, 30.0, 0, 75),
            EnemyKind::NoiseGateTurret => (0.62, 95.0, 0.0, NOISE_GATE_THRESHOLD, 60.0, 0, 110),
            EnemyKind::SubGolemBouncer => (0.85, 160.0, 110.0, 0.0, 90.0, 0, 100),
            EnemyKind::EvictionTransformerBoss => (1.25, 660.0, 0.0, 0.0, 160.0, 1, 75),
        };

        self.ecs.spawn((
            SimId(id),
            Enemy {
                kind,
                pos,
                vel: Vec2::ZERO,
                radius,
                hp,
                max_hp: hp,
                shield,
                max_shield: shield,
                gate_threshold,
                gate_breached: gate_threshold <= 0.0,
                gate_breach_ticks: 0,
                poise,
                max_poise: poise,
                stagger_ticks: 0,
                boss_phase,
                telegraph_ticks: 0,
                telegraph_max_ticks: 36,
                telegraph_accum: 0.0,
                action_cooldown_ticks: cooldown,
                cooldown_accum: 0.0,
                hit_flash_ticks: 0,
                phase_shift_accum: 0.0,
            },
        ));
    }

    fn spawn_floating_text(&mut self, pos: Vec2, text: impl Into<String>, color: [u8; 4]) {
        let id = self.next_id();
        let mut sim = self.ecs.resource_mut::<SimState>();
        sim.floating_texts.push(FloatingTextItem {
            id,
            pos,
            text: text.into(),
            color,
            ticks_remaining: 42,
        });
    }

    fn step_player(&mut self, input: &SimInput, tick: u64, cmds: &mut Vec<AudioCommand>) {
        let arena_half = self.ecs.resource::<SimState>().arena_half_size;
        let half_time = self.clock.is_half_time();

        let mut p = self
            .ecs
            .query::<&mut Player>()
            .iter_mut(&mut self.ecs)
            .next()
            .expect("Player must exist")
            .clone();

        // Cooldowns & status timers
        p.dash_cooldown_ticks = p.dash_cooldown_ticks.saturating_sub(1);
        p.invuln_ticks = p.invuln_ticks.saturating_sub(1);
        p.parry_window_ticks = p.parry_window_ticks.saturating_sub(1);
        p.hit_flash_ticks = p.hit_flash_ticks.saturating_sub(1);
        p.anim_timer_ticks = p.anim_timer_ticks.saturating_add(1);

        if p.overheated_ticks > 0 {
            p.overheated_ticks -= 1;
            p.voice_heat = (p.voice_heat - 40.0 * SIM_DT).max(0.0);
        } else {
            p.voice_heat = (p.voice_heat - 11.0 * SIM_DT).max(0.0);
        }
        if half_time {
            p.voice_heat = 0.0;
            p.overheated_ticks = 0;
        }

        // Aim vector
        let to_aim = input.aim_world - p.pos;
        if to_aim.length_squared() > 1e-4 {
            p.aim_dir = to_aim.normalize();
        }

        // Movement input (normalized cleanly)
        let move_dir = if input.move_vec.length_squared() > 1e-4 {
            input.move_vec.normalize()
        } else {
            Vec2::ZERO
        };

        // Frame-1 Tempo Dash
        if input.dash_pressed && p.dash_cooldown_ticks == 0 && p.dash_active_ticks == 0 {
            p.dash_dir = if move_dir.length_squared() > 0.0 {
                move_dir
            } else {
                p.aim_dir
            };
            p.dash_active_ticks = 16;
            p.dash_cooldown_ticks = 36;
            p.invuln_ticks = 18;
            p.anim_state = AoiAnimState::TempoDash;
            p.anim_timer_ticks = 0;

            let beat_q = self.clock.evaluate_slot_timing(SlotType::PercTrigger);
            if beat_q.is_on_beat() {
                p.crowd_resonance = (p.crowd_resonance + 8.0).min(100.0);
            }
            cmds.push(AudioCommand::SfxEvent(SfxKind::Dash));
        }

        if p.dash_active_ticks > 0 {
            p.dash_active_ticks -= 1;
            p.vel = p.dash_dir * PLAYER_DASH_SPEED;
        } else {
            let slow_factor = if p.charge_slot.is_some() { 0.48 } else { 1.0 };
            p.vel = move_dir * (PLAYER_BASE_SPEED * slow_factor);
        }

        p.pos += p.vel * SIM_DT;
        p.pos.x = p.pos.x.clamp(-arena_half.x + 0.6, arena_half.x - 0.6);
        p.pos.y = p.pos.y.clamp(-arena_half.y + 0.6, arena_half.y - 0.6);

        // Half-Time Drop Overload activation
        if input.drop_overload_pressed && p.crowd_resonance >= 100.0 && !half_time {
            p.crowd_resonance = 0.0;
            p.voice_heat = 0.0;
            p.overheated_ticks = 0;
            self.clock.trigger_half_time(HALF_TIME_DURATION_SECS);
            let profile = self.ecs.resource::<SimState>().zone.audio_profile();
            cmds.push(AudioCommand::SfxEvent(SfxKind::DropOverload));
            cmds.push(AudioCommand::SetZoneMusic {
                bpm: profile.bpm,
                root_midi: profile.root_midi,
                scale: profile.scale,
                intensity: 1.0,
                half_time: true,
            });
            p.expression = AoiExpression::Ecstatic;
        }

        // Write updated player back before slot firing (which spawns attacks using p.pos / p.aim_dir)
        if let Some(mut ent_p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
            *ent_p = p.clone();
        }

        // Slot cooldowns
        {
            let mut rack = self.ecs.resource_mut::<RackState>();
            for cd in &mut rack.slot_cooldown_ticks {
                *cd = cd.saturating_sub(1);
            }
        }

        // Slot 4 Parry (PercTrigger) is ALWAYS allowed, even when overheated or mid-charge,
        // so players can reliably cancel/vent Voice Heat on enemy telegraphs.
        let mut fired_parry_this_tick = false;
        if input.slot_just_pressed[3] {
            if p.charge_slot.is_some() {
                p.charge_slot = None;
                p.charge_ticks_remaining = 0;
                p.charge_total_ticks = 0;
            }
            let beat_q = self.clock.evaluate_slot_timing(SlotType::PercTrigger);
            self.fire_slot(3, true, beat_q, tick, &mut p, cmds);
            fired_parry_this_tick = true;
        }

        // Handle pending slow-Attack charge completion
        if let Some(c_slot) = p.charge_slot {
            if p.charge_ticks_remaining > 0 {
                p.charge_ticks_remaining -= 1;
            }
            if p.charge_ticks_remaining == 0 {
                let beat_q = p.charge_beat_quality;
                p.charge_slot = None;
                if p.overheated_ticks == 0 {
                    self.fire_slot(c_slot, true, beat_q, tick, &mut p, cmds);
                }
            }
        }

        // Check slot firing (Frame-1 tap OR 16th-note generative hold)
        if p.overheated_ticks == 0 && p.charge_slot.is_none() {
            for slot in 0..4 {
                if slot == 3 && fired_parry_this_tick {
                    continue;
                }
                let just_pressed = input.slot_just_pressed[slot];
                let held = input.slot_held[slot];

                if just_pressed {
                    let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                    let beat_q = self.clock.evaluate_slot_timing(slot_type);
                    let windup = self.ecs.resource::<RackState>().compiled[slot].windup_ticks;
                    if windup > 0 && p.charge_slot.is_none() {
                        p.charge_slot = Some(slot);
                        p.charge_ticks_remaining = windup;
                        p.charge_total_ticks = windup;
                        p.charge_beat_quality = beat_q;
                        p.anim_state = match slot {
                            0 => AoiAnimState::SubSlam,
                            2 => AoiAnimState::PadCast,
                            3 => AoiAnimState::PercParry,
                            _ => AoiAnimState::LeadSlash,
                        };
                        p.anim_timer_ticks = 0;
                    } else if windup == 0 {
                        self.fire_slot(slot, true, beat_q, tick, &mut p, cmds);
                    }
                } else if held && self.clock.just_crossed_sixteenth && p.charge_slot.is_none() {
                    let (cd, windup) = {
                        let rack = self.ecs.resource::<RackState>();
                        (rack.slot_cooldown_ticks[slot], rack.compiled[slot].windup_ticks)
                    };
                    if cd == 0 {
                        let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                        let beat_q = self.clock.evaluate_slot_timing(slot_type);
                        if windup > 0 {
                            p.charge_slot = Some(slot);
                            p.charge_ticks_remaining = windup;
                            p.charge_total_ticks = windup;
                            p.charge_beat_quality = beat_q;
                            p.anim_state = match slot {
                                0 => AoiAnimState::SubSlam,
                                2 => AoiAnimState::PadCast,
                                3 => AoiAnimState::PercParry,
                                _ => AoiAnimState::LeadSlash,
                            };
                            p.anim_timer_ticks = 0;
                        } else {
                            self.fire_slot(slot, false, beat_q, tick, &mut p, cmds);
                        }
                    }
                }
            }
        }

        // Harmonic Lock Synergy check (Slot 1 SubBass & Slot 2 LeadArp consonant interval)
        {
            let rack = self.ecs.resource::<RackState>();
            let allows = rack.compiled[0].allows_harmonic_lock && rack.compiled[1].allows_harmonic_lock;
            let interval = (rack.last_midi_notes[1] as i32 - rack.last_midi_notes[0] as i32).rem_euclid(12);
            let zone = self.ecs.resource::<SimState>().zone;
            let consonant = matches!(interval, 0 | 3 | 7)
                || (zone == Act1ZoneId::EvictionTransformerBoss && interval == 1);
            p.harmonic_lock_active = allows && consonant;
        }

        // Update idle/run animation state when not mid-action
        if p.dash_active_ticks == 0 && p.charge_slot.is_none() {
            let in_action = matches!(
                p.anim_state,
                AoiAnimState::LeadSlash
                    | AoiAnimState::SubSlam
                    | AoiAnimState::PadCast
                    | AoiAnimState::PercParry
                    | AoiAnimState::HitRecoil
            ) && p.anim_timer_ticks < 16;

            if !in_action {
                p.anim_state = if move_dir.length_squared() > 0.01 {
                    AoiAnimState::Run
                } else {
                    AoiAnimState::Idle
                };
            }
        }

        // Facial expression derivation
        p.expression = if p.overheated_ticks > 0 {
            AoiExpression::Exhausted
        } else if half_time || p.crowd_resonance >= 85.0 {
            AoiExpression::Ecstatic
        } else if p.hit_flash_ticks > 0 {
            AoiExpression::Surprised
        } else if p.harmonic_lock_active {
            AoiExpression::Determined
        } else {
            AoiExpression::Focused
        };

        // Track polyphony usage from CompiledPatchStats across active attacks, fields, and echoes
        let attack_poly: f32 = self
            .ecs
            .query::<&ActiveAttack>()
            .iter(&self.ecs)
            .map(|a| a.polyphony_cost)
            .sum();
        let pad_poly: f32 = self
            .ecs
            .query::<&PadField>()
            .iter(&self.ecs)
            .map(|f| f.polyphony_cost)
            .sum();
        let echo_poly: f32 = self
            .ecs
            .resource::<SimState>()
            .delayed_echoes
            .iter()
            .map(|e| e.stats.polyphony_cost * 0.5)
            .sum();
        p.polyphony_used = (attack_poly + pad_poly + echo_poly).min(POLYPHONY_BUDGET * 1.5);

        if let Some(mut ent_p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
            *ent_p = p;
        }
    }

    fn fire_slot(
        &mut self,
        slot: usize,
        immediate: bool,
        beat_quality: BeatQuality,
        tick: u64,
        p: &mut Player,
        cmds: &mut Vec<AudioCommand>,
    ) {
        let profile = self.ecs.resource::<SimState>().zone.audio_profile();
        let half_time = self.clock.is_half_time();

        let (seq_event, stats, prev_shot) = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let seq_cfg = rack.banks[rack.active_bank][slot].sequencer.clone();
            let event = if immediate {
                Some(rack.sequencers[slot].trigger_immediate(
                    &seq_cfg,
                    profile.root_midi,
                    profile.scale,
                    beat_quality == BeatQuality::Perfect,
                ))
            } else {
                rack.sequencers[slot].advance_step(&seq_cfg, profile.root_midi, profile.scale)
            };

            let Some(ev) = event else {
                return;
            };
            rack.last_midi_notes[slot] = ev.midi_note;
            rack.slot_cooldown_ticks[slot] = 6;
            let stats = rack.compiled[slot].clone();
            let prev = rack.last_shot_end[slot];
            (ev, stats, prev)
        };

        // Set anim state
        p.anim_state = match slot {
            0 => AoiAnimState::SubSlam,
            2 => AoiAnimState::PadCast,
            3 => AoiAnimState::PercParry,
            _ => AoiAnimState::LeadSlash,
        };
        p.anim_timer_ticks = 0;

        // Voice Heat buildup & On-Beat relief
        if !half_time {
            let heat_gain = stats.voice_heat_per_shot * (1.0 - beat_quality.heat_relief());
            p.voice_heat = (p.voice_heat + heat_gain).min(100.0);
            if p.voice_heat >= 100.0 {
                p.overheated_ticks = 240; // 2.0s fuse cooldown unless vented by Slot 4 Parry
                self.spawn_floating_text(
                    p.pos + Vec2::new(0.0, 1.3),
                    "FUSE OVERHEAT!",
                    [255, 42, 133, 255],
                );
            }
        }

        // Crowd Resonance gain (+40% faster under Harmonic Lock)
        let lock_mult = if p.harmonic_lock_active { 1.4 } else { 1.0 };
        let res_gain = match beat_quality {
            BeatQuality::Perfect => 11.0 * lock_mult,
            BeatQuality::Good => 6.0 * lock_mult,
            BeatQuality::OffBeat => 2.2 * lock_mult,
        };
        if !half_time {
            p.crowd_resonance = (p.crowd_resonance + res_gain).min(100.0);
        }

        // Audio Note command
        cmds.push(AudioCommand::TriggerNote {
            slot,
            hz: seq_event.hz,
            velocity: if seq_event.accent { 1.0 } else { 0.78 },
            accent: seq_event.accent,
            slide: seq_event.slide,
            gate_secs: (stats.sustain_ticks as f32 * SIM_DT).clamp(0.04, 0.9),
        });

        let dmg_mult = beat_quality.damage_mult()
            * (if seq_event.accent { stats.crit_multiplier } else { 1.0 })
            * (if half_time { 1.25 } else { 1.0 });

        match stats.slot_type {
            SlotType::PadTexture => {
                // Spawn time-dilation + gentle regen dome
                let id = self.next_id();
                let center = p.pos + p.aim_dir * 1.5;
                self.ecs.spawn((
                    SimId(id),
                    PadField {
                        center,
                        radius: stats.width.max(3.6),
                        polyphony_cost: stats.polyphony_cost,
                        ticks_remaining: 180,
                        max_ticks: 180,
                        stroke_rgba: stats.stroke_rgba,
                        emissive_rgba: stats.emissive_rgba,
                    },
                ));
            }
            SlotType::PercTrigger => {
                // Active parry window + close-range shock impulse
                p.parry_window_ticks = 18;
                self.spawn_player_attack(
                    slot,
                    p.pos,
                    p.aim_dir,
                    &stats,
                    dmg_mult,
                    seq_event.accent,
                    seq_event.slide,
                    false,
                    tick,
                );
            }
            SlotType::SubBass | SlotType::LeadArp => {
                // Pitch-to-angle subtle spread along aim cone
                let angle_offset = (seq_event.pitch_norm - 0.5) * 0.22;
                let (s, c) = angle_offset.sin_cos();
                let dir = Vec2::new(p.aim_dir.x * c - p.aim_dir.y * s, p.aim_dir.x * s + p.aim_dir.y * c)
                    .normalize_or_zero();
                let shot_dir = if dir.length_squared() > 0.0 { dir } else { p.aim_dir };

                let endpoint = self.spawn_player_attack(
                    slot,
                    p.pos,
                    shot_dir,
                    &stats,
                    dmg_mult,
                    seq_event.accent,
                    seq_event.slide,
                    false,
                    tick,
                );

                // TB-303 Slide Ribbon linking consecutive slide steps
                if seq_event.slide {
                    if let Some((prev_pt, prev_tick)) = prev_shot {
                        if tick.saturating_sub(prev_tick) <= 54 {
                            let ribbon_id = self.next_id();
                            self.ecs.spawn((
                                SimId(ribbon_id),
                                SlideRibbon {
                                    slot,
                                    start: prev_pt,
                                    end: endpoint,
                                    damage: stats.base_damage * 0.85 * dmg_mult,
                                    poise_damage: stats.poise_damage * 0.65,
                                    stroke_rgba: stats.stroke_rgba,
                                    emissive_rgba: stats.emissive_rgba,
                                    ticks_remaining: 20,
                                    max_ticks: 20,
                                    hit_enemy_ids: Vec::new(),
                                },
                            ));
                        }
                    }
                }
                self.ecs.resource_mut::<RackState>().last_shot_end[slot] = Some((endpoint, tick));

                // Tape-Delay Phantom Echoes (constrained by Rack Polyphony budget)
                let poly_scale = if p.polyphony_used > POLYPHONY_BUDGET { 1 } else { stats.delay_echo_count };
                if poly_scale > 0 && stats.delay_echo_ticks > 0 {
                    let mut sim = self.ecs.resource_mut::<SimState>();
                    let mut scale = stats.delay_echo_decay;
                    for echo_idx in 1..=poly_scale {
                        sim.delayed_echoes.push(DelayedEcho {
                            trigger_at_tick: tick + stats.delay_echo_ticks as u64 * echo_idx as u64,
                            slot,
                            origin: p.pos,
                            dir: shot_dir,
                            stats: stats.clone(),
                            damage_scale: dmg_mult * scale,
                            accent: seq_event.accent,
                        });
                        scale *= stats.delay_echo_decay;
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_player_attack(
        &mut self,
        slot: usize,
        origin: Vec2,
        dir: Vec2,
        stats: &CompiledPatchStats,
        dmg_mult: f32,
        accent: bool,
        slide: bool,
        is_echo: bool,
        _tick: u64,
    ) -> Vec2 {
        let id = self.next_id();
        let max_ticks = if stats.slot_type == SlotType::SubBass {
            14
        } else {
            ((stats.range / stats.projectile_speed) * 120.0).round().clamp(10.0, 56.0) as u16
        };
        let threshold_power = stats.threshold_power * if accent { 1.85 } else { 1.0 };

        self.ecs.spawn((
            SimId(id),
            ActiveAttack {
                slot,
                is_radial_wave: stats.slot_type == SlotType::SubBass,
                polyphony_cost: stats.polyphony_cost,
                waveform: stats.primary_waveform,
                origin,
                pos: origin + dir * 0.45,
                dir,
                range: stats.range,
                speed: stats.projectile_speed,
                width: stats.width * if accent { 1.25 } else { 1.0 },
                damage: stats.base_damage * dmg_mult,
                poise_damage: stats.poise_damage * if accent { 1.4 } else { 1.0 },
                knockback: stats.knockback,
                shield_break_mult: stats.shield_break_mult,
                armor_shred: stats.armor_shred,
                threshold_power,
                accent,
                slide,
                is_echo,
                ticks_alive: 0,
                max_ticks,
                stroke_rgba: stats.stroke_rgba,
                emissive_rgba: stats.emissive_rgba,
                hit_enemy_ids: Vec::new(),
            },
        ));

        origin + dir * (stats.range * 0.7)
    }

    fn step_delayed_echoes(&mut self, tick: u64, _cmds: &mut Vec<AudioCommand>) {
        let ready: Vec<DelayedEcho> = {
            let mut sim = self.ecs.resource_mut::<SimState>();
            let queued = std::mem::take(&mut sim.delayed_echoes);
            let mut due = Vec::new();
            let mut remaining = Vec::with_capacity(queued.len());
            for echo in queued {
                if echo.trigger_at_tick <= tick {
                    due.push(echo);
                } else {
                    remaining.push(echo);
                }
            }
            sim.delayed_echoes = remaining;
            due
        };

        for echo in ready {
            self.spawn_player_attack(
                echo.slot,
                echo.origin,
                echo.dir,
                &echo.stats,
                echo.damage_scale,
                echo.accent,
                false,
                true,
                tick,
            );
        }
    }

    fn step_attacks_and_fields(&mut self, tick: u64, cmds: &mut Vec<AudioCommand>) {
        // Advance PadFields and gently heal player when inside
        let player_pos = self.player_pos();
        let mut heal_amount = 0.0f32;
        let mut expired_pads = Vec::new();
        for (entity, mut pad) in self.ecs.query::<(Entity, &mut PadField)>().iter_mut(&mut self.ecs) {
            if pad.center.distance(player_pos) <= pad.radius {
                heal_amount += 4.5 * SIM_DT;
            }
            if pad.ticks_remaining == 0 {
                expired_pads.push(entity);
            } else {
                pad.ticks_remaining -= 1;
            }
        }
        for e in expired_pads {
            self.ecs.despawn(e);
        }
        if heal_amount > 0.0 {
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.hp = (p.hp + heal_amount).min(p.max_hp);
            }
        }

        // Snapshot enemies for deterministic collision checks
        let mut enemy_targets: Vec<(Entity, u64, Enemy)> = self
            .ecs
            .query::<(Entity, &SimId, &Enemy)>()
            .iter(&self.ecs)
            .map(|(ent, id, e)| (ent, id.0, e.clone()))
            .collect();
        enemy_targets.sort_by_key(|(_, id, _)| *id);

        let mut hit_events: Vec<PendingHit> = Vec::new();

        // Advance ActiveAttacks in deterministic SimId order & collide
        let mut attack_order: Vec<(u64, Entity)> = self
            .ecs
            .query::<(Entity, &SimId, &ActiveAttack)>()
            .iter(&self.ecs)
            .map(|(ent, id, _)| (id.0, ent))
            .collect();
        attack_order.sort_unstable_by_key(|(id, _)| *id);

        let mut expired_attacks = Vec::new();
        for (atk_sim_id, ent) in attack_order {
            let mut entity_ref = self.ecs.entity_mut(ent);
            let Some(mut atk) = entity_ref.get_mut::<ActiveAttack>() else {
                continue;
            };
            atk.ticks_alive += 1;
            if !atk.is_radial_wave {
                let delta = atk.dir * (atk.speed * SIM_DT);
                atk.pos += delta;
            }

            let hit_radius = if atk.is_radial_wave {
                // Expanding radial SubBass shockwave
                let t = atk.ticks_alive as f32 / atk.max_ticks.max(1) as f32;
                (atk.range * t).max(0.9)
            } else {
                (atk.width * 0.55).max(0.65)
            };

            for (_, e_id, enemy) in &enemy_targets {
                if atk.hit_enemy_ids.contains(e_id) {
                    continue;
                }
                let dist = atk.pos.distance(enemy.pos);
                if dist <= hit_radius + enemy.radius {
                    atk.hit_enemy_ids.push(*e_id);
                    let kb_dir = (enemy.pos - atk.origin).normalize_or_zero();
                    hit_events.push(PendingHit {
                        attack_sim_id: atk_sim_id,
                        enemy_id: *e_id,
                        damage: atk.damage,
                        poise_damage: atk.poise_damage,
                        shield_break_mult: atk.shield_break_mult,
                        armor_shred: atk.armor_shred,
                        threshold_power: atk.threshold_power,
                        impulse: kb_dir * atk.knockback,
                        accent: atk.accent,
                    });
                }
            }

            if atk.ticks_alive >= atk.max_ticks
                || atk.pos.distance(atk.origin) > atk.range + 1.0
            {
                expired_attacks.push(ent);
            }
        }
        for e in expired_attacks {
            self.ecs.despawn(e);
        }

        // Advance SlideRibbons in deterministic SimId order & collide along segment
        let mut ribbon_order: Vec<(u64, Entity)> = self
            .ecs
            .query::<(Entity, &SimId, &SlideRibbon)>()
            .iter(&self.ecs)
            .map(|(ent, id, _)| (id.0, ent))
            .collect();
        ribbon_order.sort_unstable_by_key(|(id, _)| *id);

        let mut expired_ribbons = Vec::new();
        for (rib_sim_id, ent) in ribbon_order {
            let mut entity_ref = self.ecs.entity_mut(ent);
            let Some(mut rib) = entity_ref.get_mut::<SlideRibbon>() else {
                continue;
            };
            let seg = Line::new(
                Point::new(rib.start.x as f64, rib.start.y as f64),
                Point::new(rib.end.x as f64, rib.end.y as f64),
            );
            for (_, e_id, enemy) in &enemy_targets {
                if rib.hit_enemy_ids.contains(e_id) {
                    continue;
                }
                let pt = Point::new(enemy.pos.x as f64, enemy.pos.y as f64);
                let dist = point_to_segment_distance(pt, seg) as f32;
                if dist <= enemy.radius + 0.55 {
                    rib.hit_enemy_ids.push(*e_id);
                    hit_events.push(PendingHit {
                        attack_sim_id: rib_sim_id,
                        enemy_id: *e_id,
                        damage: rib.damage,
                        poise_damage: rib.poise_damage,
                        shield_break_mult: 1.1,
                        armor_shred: 0.2,
                        threshold_power: 25.0,
                        impulse: Vec2::ZERO,
                        accent: false,
                    });
                }
            }

            if rib.ticks_remaining == 0 {
                expired_ribbons.push(ent);
            } else {
                rib.ticks_remaining -= 1;
            }
        }
        for e in expired_ribbons {
            self.ecs.despawn(e);
        }

        hit_events.sort_unstable_by_key(|h| (h.attack_sim_id, h.enemy_id));

        // Apply all hit events deterministically
        for hit in hit_events {
            self.apply_damage_to_enemy(
                hit.enemy_id,
                hit.damage,
                hit.poise_damage,
                hit.shield_break_mult,
                hit.armor_shred,
                hit.threshold_power,
                hit.impulse,
                hit.accent,
                tick,
                cmds,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_damage_to_enemy(
        &mut self,
        enemy_id: u64,
        damage: f32,
        poise_dmg: f32,
        shield_mult: f32,
        armor_shred: f32,
        threshold_power: f32,
        impulse: Vec2,
        accent: bool,
        tick: u64,
        cmds: &mut Vec<AudioCommand>,
    ) {
        let mut spawn_note: Option<(Vec2, String, [u8; 4])> = None;
        let mut soundcheck_hit: Option<SoundcheckHit> = None;
        let mut enemy_died = false;
        let mut enemy_pos = Vec2::ZERO;

        for (id, mut e) in self.ecs.query::<(&SimId, &mut Enemy)>().iter_mut(&mut self.ecs) {
            if id.0 != enemy_id {
                continue;
            }
            enemy_pos = e.pos;
            e.hit_flash_ticks = 6;

            // Noise-Gate threshold check
            if e.gate_threshold > 0.0 && !e.gate_breached {
                if threshold_power >= e.gate_threshold {
                    e.gate_breached = true;
                    e.gate_breach_ticks = 360;
                    cmds.push(AudioCommand::SfxEvent(SfxKind::GateBreach));
                    spawn_note = Some((e.pos + Vec2::new(0.0, 0.9), "GATE BREACH!".into(), [0, 245, 212, 255]));
                } else {
                    let chip = (damage * 0.1).max(1.0);
                    e.hp = (e.hp - chip).max(1.0);
                    spawn_note = Some((e.pos + Vec2::new(0.0, 0.9), "GATE BLOCKED".into(), [255, 158, 44, 255]));
                    break;
                }
            }

            let vuln_mult = if e.gate_threshold > 0.0 && e.gate_breached {
                1.45
            } else {
                1.0
            };
            let shred_mult = if e.max_shield > 0.0 || e.kind == EnemyKind::EvictionTransformerBoss {
                1.0 + armor_shred * 0.25
            } else {
                1.0
            };

            let mut final_hp_damage = damage * vuln_mult * shred_mult;

            // Square / Overdrive shield check
            if e.shield > 0.0 {
                let shield_dmg = final_hp_damage * shield_mult;
                e.shield = (e.shield - shield_dmg).max(0.0);
                final_hp_damage *= 0.20;
                if e.shield <= 0.0 {
                    cmds.push(AudioCommand::SfxEvent(SfxKind::ShieldBreak));
                    spawn_note = Some((e.pos + Vec2::new(0.0, 1.0), "SHIELD BREAK!".into(), [0, 245, 212, 255]));
                }
            }

            // Soundcheck dummy never dies and records DPS telemetry
            if e.kind == EnemyKind::SoundcheckDummy {
                e.hp = (e.hp - final_hp_damage).max(e.max_hp * 0.2);
                if e.hp <= e.max_hp * 0.25 {
                    e.hp = e.max_hp;
                }
                e.poise = (e.poise - poise_dmg).max(0.0);
                if e.poise <= 0.0 {
                    e.poise = e.max_poise;
                    e.stagger_ticks = 45;
                }
                soundcheck_hit = Some(SoundcheckHit {
                    tick,
                    damage: final_hp_damage,
                    poise_damage: poise_dmg,
                    threshold_power,
                });
                spawn_note = Some((
                    e.pos + Vec2::new(0.0, 0.8),
                    format!("{:.0}", final_hp_damage),
                    if accent { [255, 42, 133, 255] } else { [0, 245, 212, 255] },
                ));
                break;
            }

            e.hp = (e.hp - final_hp_damage).max(0.0);
            e.poise = (e.poise - poise_dmg).max(0.0);
            if e.poise <= 0.0 {
                e.poise = e.max_poise;
                e.stagger_ticks = 50;
            }

            if e.kind != EnemyKind::NoiseGateTurret && e.kind != EnemyKind::EvictionTransformerBoss {
                e.pos += impulse * 0.14;
            }

            if spawn_note.is_none() {
                spawn_note = Some((
                    e.pos + Vec2::new(0.0, 0.8),
                    format!("{:.0}", final_hp_damage),
                    if accent { [255, 42, 133, 255] } else { [255, 255, 255, 255] },
                ));
            }

            if e.hp <= 0.0 {
                enemy_died = true;
            }
            break;
        }

        if let Some((pos, text, color)) = spawn_note {
            self.spawn_floating_text(pos, text, color);
        }

        if let Some(hit) = soundcheck_hit {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.soundcheck_total_hits += 1;
            sim.soundcheck_last_dmg = hit.damage;
            sim.soundcheck_last_poise = hit.poise_damage;
            sim.soundcheck_last_threshold = hit.threshold_power;
            sim.soundcheck_hits.push(hit);
        }

        if enemy_died {
            cmds.push(AudioCommand::SfxEvent(SfxKind::EnemyDown));
            let target_ent = self
                .ecs
                .query::<(Entity, &SimId)>()
                .iter(&self.ecs)
                .find(|(_, id)| id.0 == enemy_id)
                .map(|(ent, _)| ent);
            if let Some(ent) = target_ent {
                self.ecs.despawn(ent);
            }
            self.spawn_floating_text(enemy_pos, "TERMINATED", [0, 245, 212, 255]);
        }
    }

    fn step_enemies_and_hazards(&mut self, tick: u64, cmds: &mut Vec<AudioCommand>) {
        let player_snapshot = self
            .ecs
            .query::<&Player>()
            .iter(&self.ecs)
            .next()
            .expect("Player exists")
            .clone();

        let half_time_mult = if self.clock.is_half_time() { 0.5 } else { 1.0 };
        let arena_half = self.ecs.resource::<SimState>().arena_half_size;
        let pad_zones: Vec<(Vec2, f32)> = self
            .ecs
            .query::<&PadField>()
            .iter(&self.ecs)
            .map(|p| (p.center, p.radius))
            .collect();

        let enemy_ids: Vec<u64> = {
            let mut ids: Vec<u64> = self
                .ecs
                .query::<(&SimId, &Enemy)>()
                .iter(&self.ecs)
                .map(|(id, _)| id.0)
                .collect();
            ids.sort_unstable();
            ids
        };

        let total_enemies_alive = enemy_ids.len();
        let mut pending_hazards: Vec<(HazardKind, Vec2, Vec2, f32, f32, u16)> = Vec::new();
        let mut pending_summons: Vec<(EnemyKind, Vec2)> = Vec::new();
        let mut phase_banner: Option<(Vec2, String)> = None;

        for e_id in enemy_ids {
            let Some(mut e) = self
                .ecs
                .query::<(&SimId, &mut Enemy)>()
                .iter_mut(&mut self.ecs)
                .find(|(id, _)| id.0 == e_id)
                .map(|(_, e)| e.clone())
            else {
                continue;
            };

            e.hit_flash_ticks = e.hit_flash_ticks.saturating_sub(1);
            if e.gate_threshold > 0.0 && e.gate_breached && e.gate_breach_ticks > 0 {
                e.gate_breach_ticks -= 1;
                if e.gate_breach_ticks == 0 {
                    e.gate_breached = false;
                }
            }

            if e.kind == EnemyKind::SoundcheckDummy {
                if e.stagger_ticks > 0 {
                    e.stagger_ticks -= 1;
                }
                if let Some((_, mut ent_e)) = self
                    .ecs
                    .query::<(&SimId, &mut Enemy)>()
                    .iter_mut(&mut self.ecs)
                    .find(|(id, _)| id.0 == e_id)
                {
                    *ent_e = e;
                }
                continue;
            }

            let in_pad = pad_zones
                .iter()
                .any(|(c, r)| c.distance(e.pos) <= *r);
            let time_scale = half_time_mult * if in_pad { 0.55 } else { 1.0 };

            if e.stagger_ticks > 0 {
                e.stagger_ticks -= 1;
                if let Some((_, mut ent_e)) = self
                    .ecs
                    .query::<(&SimId, &mut Enemy)>()
                    .iter_mut(&mut self.ecs)
                    .find(|(id, _)| id.0 == e_id)
                {
                    *ent_e = e;
                }
                continue;
            }

            // Boss 3-phase transitions (handles direct Phase 1 -> Phase 3 big-hit skip cleanly)
            if e.kind == EnemyKind::EvictionTransformerBoss {
                if e.hp <= e.max_hp * 0.33 && e.boss_phase < 3 {
                    e.boss_phase = 3;
                    e.shield = 0.0;
                    e.gate_threshold = 0.0;
                    e.gate_breached = true;
                    phase_banner = Some((e.pos + Vec2::new(0.0, 1.4), "PHASE 3: ARC DISCHARGE".into()));
                } else if e.boss_phase == 1 && e.hp <= e.max_hp * 0.66 {
                    e.boss_phase = 2;
                    e.shield = 140.0;
                    e.max_shield = 140.0;
                    e.gate_threshold = NOISE_GATE_THRESHOLD;
                    e.gate_breached = false;
                    phase_banner = Some((e.pos + Vec2::new(0.0, 1.4), "PHASE 2: OVERLOAD SHIELD".into()));
                }
            }

            let to_player = player_snapshot.pos - e.pos;
            let dist = to_player.length();
            let dir_to_player = if dist > 1e-4 { to_player / dist } else { Vec2::X };

            // Movement behavior per archetype
            match e.kind {
                EnemyKind::GroundHum => {
                    if dist > 2.4 {
                        e.vel = dir_to_player * (1.7 * time_scale);
                        e.pos += e.vel * SIM_DT;
                    }
                }
                EnemyKind::StaticGlitch => {
                    e.phase_shift_accum += time_scale;
                    if self.clock.just_crossed_sixteenth && e.phase_shift_accum >= 24.0 {
                        e.phase_shift_accum = 0.0;
                        let angle = ((tick as f32 * 0.37) + e_id as f32).sin() * 2.2;
                        let side = Vec2::new(-dir_to_player.y, dir_to_player.x);
                        e.pos += (side * angle + dir_to_player * 0.6) * time_scale;
                    }
                }
                EnemyKind::SubGolemBouncer => {
                    if dist > 2.0 {
                        e.vel = dir_to_player * (1.45 * time_scale);
                        e.pos += e.vel * SIM_DT;
                    }
                }
                EnemyKind::NoiseGateTurret | EnemyKind::EvictionTransformerBoss | EnemyKind::SoundcheckDummy => {}
            }

            e.pos.x = e.pos.x.clamp(-arena_half.x + 0.8, arena_half.x - 0.8);
            e.pos.y = e.pos.y.clamp(-arena_half.y + 0.8, arena_half.y - 0.8);

            // Telegraph & attack cadence (scaled by time_scale via fractional accumulators)
            if e.telegraph_ticks > 0 {
                e.telegraph_accum += time_scale;
                let tele_steps = e.telegraph_accum.floor() as u16;
                e.telegraph_accum -= tele_steps as f32;
                e.telegraph_ticks = e.telegraph_ticks.saturating_sub(tele_steps);
                if e.telegraph_ticks == 0 {
                    e.telegraph_accum = 0.0;
                    match e.kind {
                        EnemyKind::GroundHum => {
                            pending_hazards.push((HazardKind::SineRing, e.pos, Vec2::ZERO, 3.8, 12.0, 52));
                        }
                        EnemyKind::StaticGlitch => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 9.5,
                                0.35,
                                10.0,
                                90,
                            ));
                        }
                        EnemyKind::NoiseGateTurret => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 8.0,
                                0.4,
                                14.0,
                                110,
                            ));
                        }
                        EnemyKind::SubGolemBouncer => {
                            pending_hazards.push((HazardKind::SubWave, e.pos, Vec2::ZERO, 4.4, 18.0, 48));
                        }
                        EnemyKind::EvictionTransformerBoss => {
                            match e.boss_phase {
                                1 => {
                                    pending_hazards.push((HazardKind::SineRing, e.pos, Vec2::ZERO, 5.2, 16.0, 64));
                                    if total_enemies_alive < 3 {
                                        pending_summons.push((EnemyKind::GroundHum, e.pos + Vec2::new(-2.5, 2.2)));
                                    }
                                }
                                2 => {
                                    pending_hazards.push((HazardKind::SubWave, e.pos, Vec2::ZERO, 5.6, 18.0, 64));
                                    pending_hazards.push((
                                        HazardKind::StaticBolt,
                                        e.pos,
                                        dir_to_player * 9.0,
                                        0.42,
                                        14.0,
                                        100,
                                    ));
                                }
                                _ => {
                                    for spread in [-0.22_f32, 0.0, 0.22] {
                                        let (s, c) = spread.sin_cos();
                                        let d = Vec2::new(
                                            dir_to_player.x * c - dir_to_player.y * s,
                                            dir_to_player.x * s + dir_to_player.y * c,
                                        );
                                        pending_hazards.push((
                                            HazardKind::TransformerArc,
                                            e.pos,
                                            d * 11.5,
                                            0.45,
                                            16.0,
                                            95,
                                        ));
                                    }
                                }
                            }
                        }
                        EnemyKind::SoundcheckDummy => {}
                    }
                    e.action_cooldown_ticks = match e.kind {
                        EnemyKind::EvictionTransformerBoss => {
                            if e.boss_phase == 3 { 45 } else { 70 }
                        }
                        EnemyKind::StaticGlitch => 72,
                        _ => 96,
                    };
                    e.cooldown_accum = 0.0;
                }
            } else if e.action_cooldown_ticks > 0 {
                e.cooldown_accum += time_scale;
                let cd_steps = e.cooldown_accum.floor() as u16;
                e.cooldown_accum -= cd_steps as f32;
                e.action_cooldown_ticks = e.action_cooldown_ticks.saturating_sub(cd_steps);
            } else {
                e.telegraph_ticks = match e.kind {
                    EnemyKind::EvictionTransformerBoss => 30,
                    _ => 32,
                };
                e.telegraph_max_ticks = e.telegraph_ticks;
                e.telegraph_accum = 0.0;
            }

            if let Some((_, mut ent_e)) = self
                .ecs
                .query::<(&SimId, &mut Enemy)>()
                .iter_mut(&mut self.ecs)
                .find(|(id, _)| id.0 == e_id)
            {
                *ent_e = e;
            }
        }

        if let Some((pos, text)) = phase_banner {
            self.spawn_floating_text(pos, text, [255, 42, 133, 255]);
        }

        for (kind, pos) in pending_summons {
            self.spawn_enemy(kind, pos);
        }

        for (kind, origin, vel, max_radius, damage, max_ticks) in pending_hazards {
            let id = self.next_id();
            self.ecs.spawn((
                SimId(id),
                EnemyHazard {
                    kind,
                    origin,
                    pos: origin,
                    vel,
                    radius: if matches!(kind, HazardKind::SineRing | HazardKind::SubWave) {
                        0.5
                    } else {
                        max_radius
                    },
                    max_radius,
                    damage,
                    ticks_alive: 0,
                    life_accum: 0.0,
                    max_ticks,
                    parried: false,
                },
            ));
        }

        // Snapshot live enemies for parried-projectile flight collision checks
        let mut live_enemies: Vec<(u64, Vec2, f32)> = self
            .ecs
            .query::<(&SimId, &Enemy)>()
            .iter(&self.ecs)
            .filter(|(_, e)| e.kind != EnemyKind::SoundcheckDummy)
            .map(|(id, e)| (id.0, e.pos, e.radius))
            .collect();
        live_enemies.sort_unstable_by_key(|(id, _, _)| *id);

        // Advance EnemyHazards in deterministic SimId order & handle PercTrigger Parry / Player damage
        let mut hazard_order: Vec<(u64, Entity)> = self
            .ecs
            .query::<(Entity, &SimId, &EnemyHazard)>()
            .iter(&self.ecs)
            .map(|(ent, id, _)| (id.0, ent))
            .collect();
        hazard_order.sort_unstable_by_key(|(id, _)| *id);

        let mut expired_hazards = Vec::new();
        let mut player_damage = 0.0f32;
        let mut parry_vent_heat = false;
        let mut parried_nearest_bursts: Vec<(Vec2, f32)> = Vec::new();
        let mut parried_direct_hits: Vec<(u64, f32)> = Vec::new();

        for (_hz_id, ent) in hazard_order {
            let mut entity_ref = self.ecs.entity_mut(ent);
            let Some(mut hz) = entity_ref.get_mut::<EnemyHazard>() else {
                continue;
            };

            let in_pad = pad_zones
                .iter()
                .any(|(c, r)| c.distance(hz.pos) <= *r);
            let h_scale = if hz.parried {
                1.0
            } else {
                half_time_mult * if in_pad { 0.5 } else { 1.0 }
            };

            hz.life_accum += h_scale;
            hz.ticks_alive = hz.life_accum.floor() as u16;

            match hz.kind {
                HazardKind::SineRing | HazardKind::SubWave => {
                    let t = (hz.life_accum / hz.max_ticks.max(1) as f32).clamp(0.0, 1.0);
                    hz.radius = 0.5 + (hz.max_radius - 0.5) * t;
                }
                HazardKind::StaticBolt | HazardKind::TransformerArc => {
                    let delta = hz.vel * (SIM_DT * h_scale);
                    hz.pos += delta;
                }
            }

            let mut impacted_enemy = false;
            if !hz.parried {
                let dist_to_player = hz.pos.distance(player_snapshot.pos);
                let hit_player = match hz.kind {
                    HazardKind::SineRing | HazardKind::SubWave => {
                        (dist_to_player - hz.radius).abs() <= 0.45
                    }
                    HazardKind::StaticBolt | HazardKind::TransformerArc => {
                        dist_to_player <= hz.radius + 0.38
                    }
                };

                if hit_player {
                    if player_snapshot.parry_window_ticks > 0 {
                        hz.parried = true;
                        hz.vel = -hz.vel * 1.4;
                        hz.life_accum = 0.0;
                        hz.ticks_alive = 0;
                        parry_vent_heat = true;
                        if matches!(hz.kind, HazardKind::SineRing | HazardKind::SubWave) {
                            parried_nearest_bursts.push((hz.pos, hz.damage * 2.2));
                            impacted_enemy = true;
                        }
                    } else if player_snapshot.invuln_ticks == 0 {
                        player_damage += hz.damage;
                        if matches!(hz.kind, HazardKind::StaticBolt | HazardKind::TransformerArc) {
                            expired_hazards.push(ent);
                        }
                    }
                }
            } else {
                // Reflected parried projectile damages any enemy it hits in flight
                for &(enemy_id, e_pos, e_radius) in &live_enemies {
                    if hz.pos.distance(e_pos) <= hz.radius + e_radius + 0.25 {
                        parried_direct_hits.push((enemy_id, hz.damage * 1.5));
                        impacted_enemy = true;
                        break;
                    }
                }
            }

            if impacted_enemy || hz.life_accum >= hz.max_ticks as f32 {
                expired_hazards.push(ent);
            }
        }
        for e in expired_hazards {
            self.ecs.despawn(e);
        }

        if parry_vent_heat {
            cmds.push(AudioCommand::SfxEvent(SfxKind::ParrySuccess));
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.voice_heat = (p.voice_heat - 35.0).max(0.0);
                p.overheated_ticks = 0;
                p.crowd_resonance = (p.crowd_resonance + 18.0).min(100.0);
                p.invuln_ticks = 14;
            }
            self.spawn_floating_text(
                player_snapshot.pos + Vec2::new(0.0, 1.2),
                "PARRY VENT -35 HEAT",
                [0, 245, 212, 255],
            );
        }

        // Apply reflected direct hits from parried bolts in flight
        for (target_id, dmg) in parried_direct_hits {
            self.apply_damage_to_enemy(
                target_id,
                dmg,
                40.0,
                1.8,
                0.5,
                NOISE_GATE_THRESHOLD + 10.0,
                Vec2::ZERO,
                true,
                tick,
                cmds,
            );
        }

        // Apply reflected parry counter bursts to nearest enemy (with SimId tie-breaker)
        for (pos, burst_dmg) in parried_nearest_bursts {
            if burst_dmg <= 0.0 {
                continue;
            }
            let nearest = self
                .ecs
                .query::<(&SimId, &Enemy)>()
                .iter(&self.ecs)
                .filter(|(_, e)| e.kind != EnemyKind::SoundcheckDummy)
                .min_by(|a, b| {
                    a.1.pos
                        .distance_squared(pos)
                        .total_cmp(&b.1.pos.distance_squared(pos))
                        .then_with(|| a.0 .0.cmp(&b.0 .0))
                })
                .map(|(id, _)| id.0);
            if let Some(target_id) = nearest {
                self.apply_damage_to_enemy(
                    target_id,
                    burst_dmg,
                    40.0,
                    1.8,
                    0.5,
                    NOISE_GATE_THRESHOLD + 10.0,
                    Vec2::ZERO,
                    true,
                    tick,
                    cmds,
                );
            }
        }

        if player_damage > 0.0 {
            cmds.push(AudioCommand::SfxEvent(SfxKind::PlayerHit));
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.hp = (p.hp - player_damage).max(0.0);
                p.invuln_ticks = 30;
                p.hit_flash_ticks = 10;
                p.anim_state = AoiAnimState::HitRecoil;
                p.anim_timer_ticks = 0;
            }
        }
    }

    fn step_pickups(&mut self, cmds: &mut Vec<AudioCommand>) {
        let player_pos = self.player_pos();
        let mut collected: Vec<(u64, Entity, usize, Vec2)> = Vec::new();
        for (ent, id, p) in self
            .ecs
            .query::<(Entity, &SimId, &CartridgePickup)>()
            .iter(&self.ecs)
        {
            if p.pos.distance(player_pos) <= 1.15 {
                collected.push((id.0, ent, p.cartridge_index, p.pos));
            }
        }
        collected.sort_unstable_by_key(|(id, _, _, _)| *id);

        if collected.is_empty() {
            return;
        }

        let all = PatchCartridge::starter_cartridges();
        for (_, ent, idx, pos) in collected {
            self.ecs.despawn(ent);
            if let Some(patch) = all.get(idx).cloned() {
                let name = patch.patch_name.clone();
                let slot = patch.slot_type.index();
                {
                    let mut sim = self.ecs.resource_mut::<SimState>();
                    if !sim.collected_indices.contains(&idx) {
                        sim.collected_indices.push(idx);
                    }
                }
                let updated_active = {
                    let mut rack = self.ecs.resource_mut::<RackState>();
                    if !rack.inventory.iter().any(|c| c.patch_name == patch.patch_name) {
                        rack.inventory.push(patch.clone());
                    }
                    // Load newly found cartridges into Bank 2 / Bank 3 for instant quick-swap!
                    let target_bank = if idx >= 6 { 2 } else { 1 };
                    rack.banks[target_bank][slot] = patch.clone();
                    if rack.active_bank == target_bank {
                        rack.compiled[slot] = CompiledPatchStats::compile(&patch);
                        Some(patch)
                    } else {
                        None
                    }
                };
                if let Some(active_patch) = updated_active {
                    cmds.push(AudioCommand::UpdatePatch {
                        slot,
                        patch: Box::new(active_patch),
                    });
                }
                cmds.push(AudioCommand::SfxEvent(SfxKind::PickupCartridge));
                self.spawn_floating_text(
                    pos + Vec2::new(0.0, 0.9),
                    format!("+CARTRIDGE: {name}"),
                    [255, 158, 44, 255],
                );
            }
        }
    }

    fn step_telemetry_and_ui(&mut self, tick: u64) {
        let mut sim = self.ecs.resource_mut::<SimState>();
        let mut i = 0;
        while i < sim.floating_texts.len() {
            sim.floating_texts[i].pos.y += 0.7 * SIM_DT;
            if sim.floating_texts[i].ticks_remaining == 0 {
                sim.floating_texts.swap_remove(i);
            } else {
                sim.floating_texts[i].ticks_remaining -= 1;
                i += 1;
            }
        }

        // Keep last 2 seconds (240 ticks) of Soundcheck Dummy hits
        sim.soundcheck_hits
            .retain(|h| tick.saturating_sub(h.tick) <= 240);
    }

    fn step_zone_and_waves(&mut self, input: &SimInput, cmds: &mut Vec<AudioCommand>) {
        // Check player defeat fallback -> return cleanly to Studio Hub
        let player_hp = self
            .ecs
            .query::<&Player>()
            .iter(&self.ecs)
            .next()
            .map(|p| p.hp)
            .unwrap_or(100.0);
        if player_hp <= 0.0 {
            self.enter_zone(Act1ZoneId::NeukoellnWgHub);
            cmds.append(&mut self.pending_audio);
            return;
        }

        let (zone, wave, total_waves, portal_pos, mut portal_open) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.zone,
                sim.wave_index,
                sim.total_waves,
                sim.portal_pos,
                sim.portal_open,
            )
        };

        let combat_enemies_remaining = self
            .ecs
            .query::<&Enemy>()
            .iter(&self.ecs)
            .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
            .count();

        if combat_enemies_remaining == 0 {
            if zone == Act1ZoneId::EvictionTransformerBoss {
                cmds.push(AudioCommand::SfxEvent(SfxKind::ZoneClear));
                self.enter_zone(Act1ZoneId::Act1Victory);
                cmds.append(&mut self.pending_audio);
                return;
            } else if wave < total_waves {
                let next_wave = wave + 1;
                self.ecs.resource_mut::<SimState>().wave_index = next_wave;
                self.spawn_wave_for_zone(zone, next_wave);
                let p_pos = self.player_pos();
                self.spawn_floating_text(
                    p_pos + Vec2::new(0.0, 1.3),
                    format!("WAVE {next_wave}/{total_waves}"),
                    [255, 158, 44, 255],
                );
            } else if !portal_open && portal_pos.is_some() {
                portal_open = true;
                self.ecs.resource_mut::<SimState>().portal_open = true;
                cmds.push(AudioCommand::SfxEvent(SfxKind::ZoneClear));
                let p_pos = self.player_pos();
                self.spawn_floating_text(
                    p_pos + Vec2::new(0.0, 1.3),
                    "PORTAL OPEN ->",
                    [0, 245, 212, 255],
                );
            }
        }

        // Hub interactable dialogue cycling (notice / workbench)
        if zone == Act1ZoneId::NeukoellnWgHub && input.interact_pressed {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.dialogue_index = sim.dialogue_index.wrapping_add(1);
        }

        // Portal traversal
        if portal_open {
            if let Some(p_pos) = portal_pos {
                let player_pos = self.player_pos();
                if player_pos.distance(p_pos) <= 1.35 {
                    let next_zone = match zone {
                        Act1ZoneId::NeukoellnWgHub => Some(Act1ZoneId::SpaetiAlleyRun1),
                        Act1ZoneId::SpaetiAlleyRun1 => Some(Act1ZoneId::TransformerYardRun2),
                        Act1ZoneId::TransformerYardRun2 => {
                            Some(Act1ZoneId::EvictionTransformerBoss)
                        }
                        _ => None,
                    };
                    if let Some(nz) = next_zone {
                        self.enter_zone(nz);
                        cmds.append(&mut self.pending_audio);
                    }
                }
            }
        }
    }

    fn compute_soundcheck_telemetry(&self, enemies: &[EnemySnapshot]) -> SoundcheckTelemetry {
        let sim = self.ecs.resource::<SimState>();
        let sum_dmg: f32 = sim.soundcheck_hits.iter().map(|h| h.damage).sum();
        let dummy_poise_ratio = enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .map(|e| e.poise / e.max_poise.max(1.0))
            .unwrap_or(1.0);

        SoundcheckTelemetry {
            live_dps: sum_dmg / 2.0,
            last_hit_damage: sim.soundcheck_last_dmg,
            last_poise_damage: sim.soundcheck_last_poise,
            last_threshold_power: sim.soundcheck_last_threshold,
            dummy_poise_ratio,
            total_hits: sim.soundcheck_total_hits,
        }
    }

    fn next_id(&mut self) -> u64 {
        let mut sim = self.ecs.resource_mut::<SimState>();
        let id = sim.next_id;
        sim.next_id += 1;
        id
    }

    fn collect_enemies_snapshot(&mut self) -> Vec<EnemySnapshot> {
        self.ecs
            .query::<(&SimId, &Enemy)>()
            .iter(&self.ecs)
            .map(|(id, e)| EnemySnapshot {
                id: id.0,
                kind: e.kind,
                pos: e.pos,
                vel: e.vel,
                radius: e.radius,
                hp: e.hp,
                max_hp: e.max_hp,
                shield: e.shield,
                max_shield: e.max_shield,
                gate_threshold: e.gate_threshold,
                gate_breached: e.gate_breached,
                poise: e.poise,
                max_poise: e.max_poise,
                staggered: e.stagger_ticks > 0,
                boss_phase: e.boss_phase,
                telegraph_ratio: if e.telegraph_ticks > 0 {
                    1.0 - (e.telegraph_ticks as f32 / e.telegraph_max_ticks.max(1) as f32)
                } else {
                    0.0
                },
                hit_flash: e.hit_flash_ticks > 0,
            })
            .collect()
    }

    fn collect_attacks_snapshot(&mut self) -> Vec<AttackSnapshot> {
        self.ecs
            .query::<(&SimId, &ActiveAttack)>()
            .iter(&self.ecs)
            .map(|(id, a)| AttackSnapshot {
                id: id.0,
                slot: a.slot,
                waveform: a.waveform,
                origin: a.origin,
                pos: a.pos,
                dir: a.dir,
                width: a.width,
                accent: a.accent,
                slide: a.slide,
                is_echo: a.is_echo,
                age_norm: (a.ticks_alive as f32 / a.max_ticks.max(1) as f32).clamp(0.0, 1.0),
                stroke_rgba: a.stroke_rgba,
                emissive_rgba: a.emissive_rgba,
            })
            .collect()
    }

    fn collect_ribbons_snapshot(&mut self) -> Vec<SlideRibbonSnapshot> {
        self.ecs
            .query::<(&SimId, &SlideRibbon)>()
            .iter(&self.ecs)
            .map(|(id, r)| SlideRibbonSnapshot {
                id: id.0,
                slot: r.slot,
                start: r.start,
                end: r.end,
                alpha: (r.ticks_remaining as f32 / r.max_ticks.max(1) as f32).clamp(0.0, 1.0),
                stroke_rgba: r.stroke_rgba,
                emissive_rgba: r.emissive_rgba,
            })
            .collect()
    }

    fn collect_pads_snapshot(&mut self) -> Vec<PadFieldSnapshot> {
        self.ecs
            .query::<(&SimId, &PadField)>()
            .iter(&self.ecs)
            .map(|(id, p)| PadFieldSnapshot {
                id: id.0,
                center: p.center,
                radius: p.radius,
                alpha: (p.ticks_remaining as f32 / p.max_ticks.max(1) as f32).clamp(0.0, 1.0),
                stroke_rgba: p.stroke_rgba,
                emissive_rgba: p.emissive_rgba,
            })
            .collect()
    }

    fn collect_hazards_snapshot(&mut self) -> Vec<HazardSnapshot> {
        self.ecs
            .query::<(&SimId, &EnemyHazard)>()
            .iter(&self.ecs)
            .map(|(id, hz)| HazardSnapshot {
                id: id.0,
                kind: hz.kind,
                origin: hz.origin,
                pos: hz.pos,
                radius: hz.radius,
                parried: hz.parried,
                age_norm: (hz.ticks_alive as f32 / hz.max_ticks.max(1) as f32).clamp(0.0, 1.0),
            })
            .collect()
    }

    fn collect_pickups_snapshot(&mut self) -> Vec<PickupSnapshot> {
        self.ecs
            .query::<(&SimId, &CartridgePickup)>()
            .iter(&self.ecs)
            .map(|(id, p)| PickupSnapshot {
                id: id.0,
                pos: p.pos,
                cartridge_index: p.cartridge_index,
                label: p.label.clone(),
            })
            .collect()
    }
}

impl Default for GameWorld {
    fn default() -> Self {
        Self::new()
    }
}

fn zone_music_intensity(zone: Act1ZoneId) -> f32 {
    match zone {
        Act1ZoneId::EvictionTransformerBoss => 1.0,
        Act1ZoneId::TransformerYardRun2 => 0.8,
        Act1ZoneId::SpaetiAlleyRun1 => 0.65,
        _ => 0.35,
    }
}

fn point_to_segment_distance(p: Point, seg: Line) -> f64 {
    let ab = seg.p1 - seg.p0;
    let len_sq = ab.hypot2();
    if len_sq <= 1e-12 {
        return (p - seg.p0).hypot();
    }
    let t = ((p - seg.p0).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = seg.p0 + ab * t;
    (p - proj).hypot()
}
