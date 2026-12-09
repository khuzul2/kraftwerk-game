//! Deterministic 120 Hz `bevy_ecs`-backed simulation world for KRAFTWERK Act I (Full 8-Stage Edition).

use bevy_ecs::prelude::*;
use game_data::{
    Act1ZoneId, AoiAnimState, AoiExpression, AoiPaletteId, BeatPattern, EnemyKind, GameSettings,
    MacroControls, PatchCartridge, SaveProfile, SlotType, StageRank, StageRankRecord, SynthEngine,
    Waveform,
};
use glam::Vec2;
use kurbo::{Line, Point};

use crate::audio_cmd::{AudioCommand, SfxKind};
use crate::beat_engine::{BeatEngine, BeatModifiers, BeatPulseEvents};
use crate::clock::{BeatQuality, MasterClock, SIM_DT};
use crate::physics_compiler::CompiledPatchStats;
use crate::sequencer::SlotSequencer;

const PLAYER_BASE_SPEED: f32 = 6.8;
const PLAYER_DASH_SPEED: f32 = 17.5;
const BASE_POLYPHONY_BUDGET: f32 = 16.0;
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

#[derive(Component, Debug, Clone, Copy)]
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
    tethered_shielded: bool,
    feedback_heal_count: u8,
    dummy_reset_ticks: u16,
}

#[derive(Component, Debug, Clone)]
struct ActiveAttack {
    slot: usize,
    is_radial_wave: bool,
    polyphony_cost: f32,
    waveform: Waveform,
    cutoff_hz: f32,
    release_ms: f32,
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
    hit_pylon_ids: Vec<u64>,
    hit_crate_ids: Vec<u64>,
}

/// Enemy projectile or shockwave hazard kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HazardKind {
    SineRing,
    StaticBolt,
    TransformerArc,
    SubWave,
    HiPassDart,
    SteamWave,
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
    primary_waveform: Waveform,
    start: Vec2,
    end: Vec2,
    cutoff_hz: f32,
    release_ms: f32,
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

/// Solid cover obstacle archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObstacleKind {
    ConcretePillar,
    SpaetiBollard,
    UBahnBeam,
}

/// Solid circle obstacle that pushes player & enemies smoothly and blocks enemy bolts.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ArenaObstacle {
    pub id: u64,
    pub pos: Vec2,
    pub radius: f32,
    pub kind: ObstacleKind,
}

/// Interactive EMP Voltage Pylon triggered by `SubBass` or `Accent` hits.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct VoltagePylon {
    pub id: u64,
    pub pos: Vec2,
    pub charge: f32,
    pub cooldown_ticks: u16,
}

#[derive(Component, Debug, Clone, Copy)]
struct PylonChargeMax(u16);

/// Loot dropped when a `SupplyCrate` shatters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SupplyDropKind {
    SignalShards(u32),
    BatteryHp(f32),
    CryoHeatVent,
}

/// Destructible Supply Crate placed in combat arenas.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SupplyCrate {
    pub id: u64,
    pub pos: Vec2,
    pub hp: f32,
    pub drop: SupplyDropKind,
}

/// Pickup type spawned in arenas or from shattered crates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PickupKind {
    SignalShards(u32),
    BatteryHp(f32),
    CryoHeatVent,
    Cartridge(usize),
}

#[derive(Component, Debug, Clone)]
struct WorldPickup {
    pos: Vec2,
    kind: PickupKind,
    label: String,
}

/// Periodic third-rail voltage surge state for Stage 5 (`Stage5UBahnTunnel`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailSurgeSnapshot {
    pub active: bool,
    pub telegraphing: bool,
    pub y_min: f32,
    pub y_max: f32,
}

/// Glowing tether beam between an alive `PhaseLinker` / `CapacitorTower` and a protected ally.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseTetherSnapshot {
    pub from: Vec2,
    pub to: Vec2,
}

/// Deterministic combat juice / VFX event emitted during a tick for `vector_render`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VisualEvent {
    CameraShake {
        intensity: f32,
        dir: Vec2,
    },
    ParticleBurst {
        pos: Vec2,
        color: [u8; 4],
        count: u8,
        speed: f32,
    },
    EmpRing {
        pos: Vec2,
        radius: f32,
        color: [u8; 4],
    },
    BeatRing {
        color: [u8; 4],
        radius: f32,
    },
}

/// Hardware upgrades purchasable in `NeukoellnWgStudio` using Signal Shards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeKind {
    Heatsink,
    PsuHeadroom,
    PreampHp,
    ClockBuffer,
    DashCore,
}

/// Post-stage performance rank summary populated when a stage clears.
#[derive(Debug, Clone, PartialEq)]
pub struct StageClearSummary {
    pub zone: Act1ZoneId,
    pub rank: StageRank,
    pub clear_time_secs: f32,
    pub beat_accuracy_pct: f32,
    pub parries: u32,
    pub damage_taken: f32,
    pub shards_earned: u32,
    pub unlock_announcements: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
struct PendingHit {
    attack_sim_id: u64,
    enemy_id: u64,
    waveform: Waveform,
    cutoff_hz: f32,
    release_ms: f32,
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

/// Live Soundcheck Dummy DPS and poise telemetry shown in the Studio / Workbench.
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
    fn new_act1_base() -> Self {
        let base_rack = PatchCartridge::starter_act1_base_rack();
        let bank0 = base_rack.clone();
        let bank1 = base_rack.clone();
        let bank2 = base_rack.clone();

        let compiled = [
            CompiledPatchStats::compile_act1(&bank0[0]),
            CompiledPatchStats::compile_act1(&bank0[1]),
            CompiledPatchStats::compile_act1(&bank0[2]),
            CompiledPatchStats::compile_act1(&bank0[3]),
        ];

        Self {
            banks: [bank0, bank1, bank2],
            inventory: base_rack.to_vec(),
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

    fn recompile_all_act1(&mut self) {
        for i in 0..4 {
            self.compiled[i] = CompiledPatchStats::compile_act1(&self.banks[self.active_bank][i]);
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
    visual_events: Vec<VisualEvent>,
    soundcheck_hits: Vec<SoundcheckHit>,
    soundcheck_total_hits: u32,
    soundcheck_last_dmg: f32,
    soundcheck_last_poise: f32,
    soundcheck_last_threshold: f32,
    soundcheck_mode: game_data::SoundcheckMode,
    collected_indices: Vec<usize>,
    profile: SaveProfile,
    settings: GameSettings,
    beat_engine: BeatEngine,
    studio_preview_playing: bool,
    studio_preview_slot: usize,
    studio_audition_stage: Act1ZoneId,
    stage_on_beat_shots: u32,
    stage_total_shots: u32,
    stage_parries: u32,
    stage_damage_taken: f32,
    stage_shards_collected: u32,
    stage_cleared: bool,
    stage_clear_summary: Option<StageClearSummary>,
    rail_surge: Option<RailSurgeSnapshot>,
    rail_damage_cooldown_ticks: u16,
    phase_tethers: Vec<PhaseTetherSnapshot>,
    boss_tower_crash_done: bool,
}

impl SimState {
    fn active_audio_profile(&self) -> game_data::DistrictAudioProfile {
        if self.zone == Act1ZoneId::NeukoellnWgStudio {
            self.studio_audition_stage.audio_profile()
        } else {
            self.zone.audio_profile()
        }
    }

    fn is_stage_unlocked(&self, zone: Act1ZoneId) -> bool {
        match zone {
            Act1ZoneId::NeukoellnWgStudio => true,
            Act1ZoneId::BSideKottiUnderground => self.profile.b_side_unlocked,
            Act1ZoneId::Act1Victory => self.profile.cleared_stages.contains(&8),
            _ => zone
                .stage_number()
                .is_some_and(|n| n <= self.profile.highest_unlocked_stage),
        }
    }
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
    pub palette: AoiPaletteId,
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
    pub last_step_idx: u8,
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
    pub tethered_shielded: bool,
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

/// Read-only snapshot of an arena pickup.
#[derive(Debug, Clone)]
pub struct PickupSnapshot {
    pub id: u64,
    pub pos: Vec2,
    pub kind: PickupKind,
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
    pub obstacles: Vec<ArenaObstacle>,
    pub pylons: Vec<VoltagePylon>,
    pub crates: Vec<SupplyCrate>,
    pub pickups: Vec<PickupSnapshot>,
    pub floating_texts: Vec<FloatingTextSnapshot>,
    pub rail_surge: Option<RailSurgeSnapshot>,
    pub phase_tethers: Vec<PhaseTetherSnapshot>,
    pub visual_events: Vec<VisualEvent>,
    pub beat_modifiers: BeatModifiers,
    pub narrative_speaker: &'static str,
    pub narrative_text: &'static str,
    pub clock: ClockSnapshot,
    pub soundcheck: SoundcheckTelemetry,
    pub soundcheck_mode: game_data::SoundcheckMode,
    pub workbench_open: bool,
    pub studio_preview_playing: bool,
    pub studio_preview_slot: usize,
    pub studio_audition_stage: Act1ZoneId,
    pub signal_shards: u32,
    pub highest_unlocked_stage: u8,
    pub b_side_unlocked: bool,
    pub stage_clear: Option<StageClearSummary>,
}

/// Deterministic 120 Hz simulation world backed by `bevy_ecs::World`.
pub struct GameWorld {
    ecs: World,
    clock: MasterClock,
    pending_audio: Vec<AudioCommand>,
    cached_snapshot: RenderSnapshot,
}

impl GameWorld {
    /// Creates a new `GameWorld` starting in `NeukoellnWgStudio`.
    pub fn new() -> Self {
        Self::with_zone(Act1ZoneId::NeukoellnWgStudio)
    }

    /// Creates a new `GameWorld` initialized directly into a specific Act I zone.
    pub fn with_zone(initial_zone: Act1ZoneId) -> Self {
        let mut ecs = World::new();
        let rack = RackState::new_act1_base();
        let profile = initial_zone.audio_profile();
        let save_profile = SaveProfile::default();
        let mut beat_engine = BeatEngine::new();
        beat_engine.sync_mix_metrics(&save_profile.beat, &save_profile.unlocked_drums);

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
            visual_events: Vec::new(),
            soundcheck_hits: Vec::new(),
            soundcheck_total_hits: 0,
            soundcheck_last_dmg: 0.0,
            soundcheck_last_poise: 0.0,
            soundcheck_last_threshold: 0.0,
            soundcheck_mode: game_data::SoundcheckMode::Standard,
            collected_indices: Vec::new(),
            profile: save_profile,
            settings: GameSettings::default(),
            beat_engine,
            studio_preview_playing: false,
            studio_preview_slot: 1,
            studio_audition_stage: Act1ZoneId::Stage1SpaetiRain,
            stage_on_beat_shots: 0,
            stage_total_shots: 0,
            stage_parries: 0,
            stage_damage_taken: 0.0,
            stage_shards_collected: 0,
            stage_cleared: false,
            stage_clear_summary: None,
            rail_surge: None,
            rail_damage_cooldown_ticks: 0,
            phase_tethers: Vec::new(),
            boss_tower_crash_done: false,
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
                polyphony_budget: BASE_POLYPHONY_BUDGET,
                harmonic_lock_active: false,
                active_bank: 0,
                anim_state: AoiAnimState::Idle,
                anim_timer_ticks: 0,
                expression: AoiExpression::Focused,
                palette: AoiPaletteId::OliveClassic,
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
                last_step_idx: 0,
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
            obstacles: Vec::new(),
            pylons: Vec::new(),
            crates: Vec::new(),
            pickups: Vec::new(),
            floating_texts: Vec::new(),
            rail_surge: None,
            phase_tethers: Vec::new(),
            visual_events: Vec::new(),
            beat_modifiers: BeatModifiers::default(),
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
            soundcheck_mode: game_data::SoundcheckMode::Standard,
            workbench_open: false,
            studio_preview_playing: false,
            studio_preview_slot: 1,
            studio_audition_stage: Act1ZoneId::Stage1SpaetiRain,
            signal_shards: 0,
            highest_unlocked_stage: 1,
            b_side_unlocked: false,
            stage_clear: None,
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

    /// Returns a read-only reference to the persistent progression profile.
    pub fn save_profile(&self) -> &SaveProfile {
        &self.ecs.resource::<SimState>().profile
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

    /// Returns true if Studio Lock-In currently allows editing Beat/Synths/Upgrades.
    pub fn is_in_studio(&self) -> bool {
        self.ecs.resource::<SimState>().zone == Act1ZoneId::NeukoellnWgStudio
    }

    /// Replaces the cartridge in `slot` on the active Rack Bank (Studio Lock-In enforced!).
    /// Strips all FX nodes to enforce Act I's pure Base Synthesis rule.
    pub fn set_slot_patch(&mut self, slot: usize, mut patch: PatchCartridge) -> bool {
        if slot >= 4 || !self.is_in_studio() {
            return false;
        }
        patch.strip_fx_for_act1();
        let banks_snapshot = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let bank = rack.active_bank;
            rack.banks[bank][slot] = patch.clone();
            rack.compiled[slot] = CompiledPatchStats::compile_act1(&patch);
            rack.banks.clone()
        };
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.profile.set_rack_banks(banks_snapshot);
        }
        self.pending_audio.push(AudioCommand::UpdatePatch {
            slot,
            patch: Box::new(patch),
        });
        self.refresh_snapshot();
        true
    }

    /// Applies Two-Layer Workbench Macro Mode controls to `slot` (Studio Lock-In enforced!).
    pub fn apply_macro_controls(&mut self, slot: usize, macros: MacroControls) -> bool {
        if slot >= 4 || !self.is_in_studio() {
            return false;
        }
        let (updated, banks_snapshot) = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let bank = rack.active_bank;
            let patch = &mut rack.banks[bank][slot];
            macros.apply_to_patch(patch);
            patch.strip_fx_for_act1();
            let cloned = patch.clone();
            rack.compiled[slot] = CompiledPatchStats::compile_act1(&cloned);
            (cloned, rack.banks.clone())
        };
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.profile.set_rack_banks(banks_snapshot);
        }
        self.pending_audio.push(AudioCommand::UpdatePatch {
            slot,
            patch: Box::new(updated),
        });
        self.refresh_snapshot();
        true
    }

    /// Updates the player's 4-Bar Drum Machine pattern (Studio Lock-In enforced!).
    pub fn set_beat_pattern(&mut self, pattern: BeatPattern) -> bool {
        if !self.is_in_studio() {
            return false;
        }
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.profile.beat = pattern;
            let beat = sim.profile.beat.clone();
            let drums = sim.profile.unlocked_drums.clone();
            sim.beat_engine.sync_mix_metrics(&beat, &drums);
        }
        self.refresh_snapshot();
        true
    }

    /// Selects Aoi's jacket/visor color palette if unlocked (Studio Lock-In enforced!).
    pub fn set_palette(&mut self, palette: AoiPaletteId) -> bool {
        if !self.is_in_studio() {
            return false;
        }
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            if !sim.profile.unlocked_palettes.contains(&palette) {
                return false;
            }
            sim.profile.selected_palette = palette;
        }
        self.refresh_snapshot();
        true
    }

    /// Changes the Studio Soundcheck Dummy simulation mode (Studio Lock-In enforced!).
    pub fn set_soundcheck_mode(&mut self, mode: game_data::SoundcheckMode) -> bool {
        if !self.is_in_studio() {
            return false;
        }
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.soundcheck_mode = mode;
        }
        for (_, mut e) in self
            .ecs
            .query::<(&SimId, &mut Enemy)>()
            .iter_mut(&mut self.ecs)
        {
            if e.kind == EnemyKind::SoundcheckDummy {
                Self::apply_soundcheck_mode_to_dummy(&mut e, mode);
            }
        }
        self.refresh_snapshot();
        true
    }

    /// Enables/disables live Beat + Synth preview playback inside `NeukoellnWgStudio`.
    pub fn set_studio_preview(&mut self, playing: bool, slot: usize) -> bool {
        if !self.is_in_studio() {
            return false;
        }
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.studio_preview_playing = playing;
            sim.studio_preview_slot = slot.min(3);
        }
        self.refresh_snapshot();
        true
    }

    /// Sets the Studio audition stage (syncing BPM, root pitch, Dark Scale, and Studio Portal target).
    pub fn set_studio_audition_stage(&mut self, stage: Act1ZoneId) {
        if !stage.is_combat_stage() {
            return;
        }
        let in_studio = {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.studio_audition_stage = stage;
            sim.zone == Act1ZoneId::NeukoellnWgStudio
        };
        if in_studio {
            let profile = stage.audio_profile();
            self.clock.set_bpm(profile.bpm);
            self.pending_audio.push(AudioCommand::SetZoneMusic {
                bpm: profile.bpm,
                root_midi: profile.root_midi,
                scale: profile.scale,
                intensity: zone_music_intensity(Act1ZoneId::NeukoellnWgStudio),
                half_time: false,
            });
        }
        self.refresh_snapshot();
    }

    /// Transitions cleanly into `Act1ZoneId::Act1Victory` (Dawn Rooftop epilogue).
    pub fn enter_victory_epilogue(&mut self) {
        self.enter_zone(Act1ZoneId::Act1Victory);
        self.refresh_snapshot();
    }

    /// Purchases a hardware upgrade in the Studio using Signal Shards (Studio Lock-In enforced!).
    pub fn purchase_upgrade(&mut self, kind: UpgradeKind) -> bool {
        if !self.is_in_studio() {
            return false;
        }
        let bought = {
            let mut sim = self.ecs.resource_mut::<SimState>();
            let (curr_lv, max_lv) = match kind {
                UpgradeKind::Heatsink => (sim.profile.upgrades.heatsink_lv, 3),
                UpgradeKind::PsuHeadroom => (sim.profile.upgrades.psu_lv, 3),
                UpgradeKind::PreampHp => (sim.profile.upgrades.preamp_hp_lv, 3),
                UpgradeKind::ClockBuffer => (sim.profile.upgrades.clock_buffer_lv, 2),
                UpgradeKind::DashCore => (sim.profile.upgrades.dash_core_lv, 2),
            };
            if curr_lv >= max_lv {
                return false;
            }
            let cost = game_data::PlayerUpgrades::upgrade_cost(curr_lv);
            if sim.profile.signal_shards < cost {
                return false;
            }
            sim.profile.signal_shards -= cost;
            match kind {
                UpgradeKind::Heatsink => sim.profile.upgrades.heatsink_lv += 1,
                UpgradeKind::PsuHeadroom => sim.profile.upgrades.psu_lv += 1,
                UpgradeKind::PreampHp => sim.profile.upgrades.preamp_hp_lv += 1,
                UpgradeKind::ClockBuffer => sim.profile.upgrades.clock_buffer_lv += 1,
                UpgradeKind::DashCore => sim.profile.upgrades.dash_core_lv += 1,
            }
            true
        };

        if bought {
            let new_max_hp = 100.0 + self.ecs.resource::<SimState>().profile.upgrades.max_hp_bonus();
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.max_hp = new_max_hp;
                p.hp = new_max_hp;
            }
            self.pending_audio
                .push(AudioCommand::SfxEvent(SfxKind::UpgradeBuy));
            self.refresh_snapshot();
        }
        bought
    }

    /// Alias for `purchase_upgrade`.
    pub fn buy_upgrade(&mut self, kind: UpgradeKind) -> bool {
        self.purchase_upgrade(kind)
    }

    /// Loads a persistent `SaveProfile` into the simulation world.
    pub fn apply_save_profile(&mut self, profile: &SaveProfile) {
        let mut clean_profile = profile.clone();
        clean_profile.highest_unlocked_stage = clean_profile.highest_unlocked_stage.clamp(1, 8);
        for slot in &mut clean_profile.rack_slots {
            slot.strip_fx_for_act1();
        }
        if let Some(banks) = &mut clean_profile.rack_banks {
            for bank in banks {
                for slot in bank {
                    slot.strip_fx_for_act1();
                }
            }
        }

        let mut banks = clean_profile.effective_rack_banks();
        for bank in &mut banks {
            for slot in bank {
                slot.strip_fx_for_act1();
            }
        }
        clean_profile.set_rack_banks(banks.clone());

        let patches = banks[0].clone();
        {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let mut inventory = PatchCartridge::starter_act1_base_rack().to_vec();
            for bank in &banks {
                for cart in bank {
                    if !inventory.iter().any(|c| c.patch_name == cart.patch_name) {
                        inventory.push(cart.clone());
                    }
                }
            }
            rack.banks = banks;
            rack.active_bank = 0;
            rack.inventory = inventory;
            rack.recompile_all_act1();
        }
        for (slot, patch) in patches.into_iter().enumerate() {
            self.pending_audio.push(AudioCommand::UpdatePatch {
                slot,
                patch: Box::new(patch),
            });
        }

        let max_hp = 100.0 + clean_profile.upgrades.max_hp_bonus();
        if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
            p.max_hp = max_hp;
            p.hp = max_hp;
        }

        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.profile = clean_profile;
            sim.collected_indices.clear();
            let beat = sim.profile.beat.clone();
            let drums = sim.profile.unlocked_drums.clone();
            sim.beat_engine.sync_mix_metrics(&beat, &drums);
        }
        self.refresh_snapshot();
    }

    /// Synchronizes current progression, upgrades, beat, and all 3 rack banks back into `profile`.
    pub fn sync_to_save_profile(&self, profile: &mut SaveProfile) {
        let sim = self.ecs.resource::<SimState>();
        let rack = self.ecs.resource::<RackState>();
        *profile = sim.profile.clone();
        let mut clean_banks = rack.banks.clone();
        for bank in &mut clean_banks {
            for slot in bank {
                slot.strip_fx_for_act1();
            }
        }
        profile.set_rack_banks(clean_banks);
    }

    /// Applies user audio/accessibility/difficulty settings to the simulation world.
    pub fn apply_settings(&mut self, settings: &GameSettings) {
        let mut sim = self.ecs.resource_mut::<SimState>();
        sim.settings = settings.clone();
    }

    /// Attempts to enter an unlocked Act I stage, B-Side, Studio, or Victory epilogue.
    pub fn enter_stage(&mut self, zone: Act1ZoneId) -> bool {
        let allowed = self.ecs.resource::<SimState>().is_stage_unlocked(zone);
        if !allowed {
            return false;
        }
        self.enter_zone(zone);
        self.refresh_snapshot();
        true
    }

    /// Returns the player cleanly from any stage or Victory screen to `NeukoellnWgStudio`.
    pub fn return_to_studio(&mut self) {
        self.enter_zone(Act1ZoneId::NeukoellnWgStudio);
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
            rack.recompile_all_act1();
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

    /// Restarts Act I cleanly in `NeukoellnWgStudio` while preserving profile unlocks.
    pub fn restart_act1(&mut self) {
        self.enter_zone(Act1ZoneId::NeukoellnWgStudio);
        self.refresh_snapshot();
    }

    /// Advances the deterministic 120 Hz simulation by 1 tick and returns emitted `AudioCommand`s.
    pub fn step(&mut self, input: &SimInput) -> Vec<AudioCommand> {
        let mut cmds = Vec::new();
        cmds.append(&mut self.pending_audio);

        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.visual_events.clear();
            sim.beat_engine.tick_decay();
        }

        let was_half_time = self.clock.is_half_time();
        self.clock.step();
        let tick = self.clock.tick;
        let half_time = self.clock.is_half_time();

        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.zone_ticks += 1;
            sim.workbench_open = input.workbench_open;
            sim.rail_damage_cooldown_ticks = sim.rail_damage_cooldown_ticks.saturating_sub(1);
        }

        if was_half_time && !half_time {
            let (zone, profile) = {
                let sim = self.ecs.resource::<SimState>();
                (sim.zone, sim.active_audio_profile())
            };
            cmds.push(AudioCommand::SetZoneMusic {
                bpm: profile.bpm,
                root_midi: profile.root_midi,
                scale: profile.scale,
                intensity: zone_music_intensity(zone),
                half_time: false,
            });
        }

        if self.clock.just_crossed_beat {
            let emit_pulse = {
                let sim = self.ecs.resource::<SimState>();
                sim.zone.is_combat_stage()
                    || (sim.zone == Act1ZoneId::NeukoellnWgStudio && sim.studio_preview_playing)
            };
            if emit_pulse {
                cmds.push(AudioCommand::BackingPulse {
                    beat_in_bar: self.clock.beat_in_bar(),
                    is_half_time: half_time,
                });
            }
        }

        let current_zone = self.ecs.resource::<SimState>().zone;
        if current_zone == Act1ZoneId::Act1Victory {
            if input.interact_pressed {
                self.enter_zone(Act1ZoneId::NeukoellnWgStudio);
                cmds.append(&mut self.pending_audio);
            }
            self.refresh_snapshot();
            return cmds;
        }

        // Step 4-Bar Drum Machine Beat Engine on every 16th-note crossing (combat OR Studio preview)
        let mut beat_pulses = BeatPulseEvents::default();
        if self.clock.just_crossed_sixteenth {
            let step_64 = (self.clock.sixteenth_index % 64) as u8;
            let (is_studio_preview, studio_slot, is_combat) = {
                let sim = self.ecs.resource::<SimState>();
                (
                    sim.zone == Act1ZoneId::NeukoellnWgStudio && sim.studio_preview_playing,
                    sim.studio_preview_slot,
                    sim.zone.is_combat_stage(),
                )
            };

            if is_combat || is_studio_preview {
                let mut sim = self.ecs.resource_mut::<SimState>();
                let beat = sim.profile.beat.clone();
                let drums = sim.profile.unlocked_drums.clone();
                let (mut drum_cmds, pulses) = sim.beat_engine.step_on_sixteenth(
                    &beat,
                    step_64,
                    &drums,
                    half_time,
                    is_studio_preview,
                );
                cmds.append(&mut drum_cmds);
                beat_pulses = pulses;
            }

            if is_studio_preview {
                let (audio_profile, free_pitch) = {
                    let sim = self.ecs.resource::<SimState>();
                    (
                        sim.active_audio_profile(),
                        sim.settings.free_pitch_override,
                    )
                };
                let step_16 = (self.clock.sixteenth_index % 16) as u8;
                let note_cmd = {
                    let mut rack = self.ecs.resource_mut::<RackState>();
                    let bank = rack.active_bank;
                    let patch = rack.banks[bank][studio_slot].clone();
                    let sustain_ticks = rack.compiled[studio_slot].sustain_ticks;
                    let ev = rack.sequencers[studio_slot].step_patch(
                        &patch,
                        step_16,
                        audio_profile.root_midi,
                        audio_profile.scale,
                        free_pitch,
                        false,
                        false,
                    );
                    ev.map(|seq_ev| {
                        rack.last_midi_notes[studio_slot] = seq_ev.midi_note;
                        AudioCommand::TriggerNote {
                            slot: studio_slot,
                            hz: seq_ev.hz,
                            velocity: if seq_ev.accent { 0.95 } else { 0.72 },
                            accent: seq_ev.accent,
                            slide: seq_ev.slide,
                            gate_secs: (sustain_ticks as f32 * SIM_DT).clamp(0.05, 0.75),
                        }
                    })
                };
                if let Some(cmd) = note_cmd {
                    cmds.push(cmd);
                }
            }
        }

        // Apply BeatPulseEvents combat juice
        self.apply_beat_pulses(beat_pulses, &mut cmds);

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

        // Macro adjustments only permitted in Studio (Stage Lock-In!)
        if self.is_in_studio() && input.macro_cutoff_delta.abs() > 1e-4 {
            let (updated, banks_snapshot) = {
                let mut rack = self.ecs.resource_mut::<RackState>();
                let bank = rack.active_bank;
                let patch = &mut rack.banks[bank][1];
                let SynthEngine::Subtractive { filter, .. } = &mut patch.engine;
                let factor = 2.0_f32.powf(input.macro_cutoff_delta * 0.5);
                filter.cutoff_hz = (filter.cutoff_hz * factor).clamp(160.0, 5800.0);
                let cloned = patch.clone();
                rack.compiled[1] = CompiledPatchStats::compile_act1(&cloned);
                (cloned, rack.banks.clone())
            };
            self.ecs
                .resource_mut::<SimState>()
                .profile
                .set_rack_banks(banks_snapshot);
            cmds.push(AudioCommand::UpdatePatch {
                slot: 1,
                patch: Box::new(updated),
            });
        }

        // Handle player movement, dash, Drop Overload, and slot firing
        self.step_player(input, tick, &mut cmds);

        // Recharge Voltage Pylons
        self.step_pylons();

        // Update Stage 5 Third-Rail Voltage Surge
        self.step_rail_surge(tick, &mut cmds);

        // Process scheduled delayed echoes
        self.step_delayed_echoes(tick, &mut cmds);

        // Step active player attacks, slide ribbons, pad fields, pylons, and crates
        self.step_attacks_and_fields(tick, &mut cmds);

        // Step enemies, Phase Linker / Capacitor Tower tethers, obstacles, and hazards
        self.step_enemies_and_hazards(tick, &mut cmds);

        // Collect pickups (shards, battery HP, cryo vent, cartridges)
        self.step_pickups(&mut cmds);

        // Clean up expired floating text & update Soundcheck telemetry
        self.step_telemetry_and_ui(tick);

        // Check wave progression, stage clear ranking, player defeat fallback, and portal traversal
        self.step_zone_and_waves(input, &mut cmds);

        self.refresh_snapshot();
        cmds
    }

    fn apply_beat_pulses(&mut self, pulses: BeatPulseEvents, cmds: &mut Vec<AudioCommand>) {
        let player_pos = self.player_pos();
        let is_combat = self.ecs.resource::<SimState>().zone.is_combat_stage();

        if pulses.kick_ring {
            self.push_visual_event(VisualEvent::BeatRing {
                color: [255, 158, 44, 255],
                radius: 1.9,
            });
        }
        if pulses.snare_flash {
            self.push_visual_event(VisualEvent::BeatRing {
                color: [255, 42, 133, 255],
                radius: 1.45,
            });
        }
        if pulses.cowbell_spark {
            self.push_visual_event(VisualEvent::ParticleBurst {
                pos: player_pos,
                color: [255, 107, 53, 255],
                count: 6,
                speed: 3.4,
            });
        }
        if pulses.open_hat_cool > 0.0 {
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                if p.overheated_ticks == 0 {
                    p.voice_heat = (p.voice_heat - pulses.open_hat_cool).max(0.0);
                }
            }
        }
        if pulses.crash_emp_clear && is_combat {
            let emp_radius = 5.5;
            self.push_visual_event(VisualEvent::EmpRing {
                pos: player_pos,
                radius: emp_radius,
                color: [255, 255, 255, 255],
            });
            cmds.push(AudioCommand::SfxEvent(SfxKind::PylonEmp));
            let to_clear: Vec<Entity> = self
                .ecs
                .query::<(Entity, &EnemyHazard)>()
                .iter(&self.ecs)
                .filter(|(_, hz)| {
                    !hz.parried
                        && matches!(
                            hz.kind,
                            HazardKind::StaticBolt
                                | HazardKind::TransformerArc
                                | HazardKind::HiPassDart
                        )
                        && hz.pos.distance(player_pos) <= emp_radius
                })
                .map(|(ent, _)| ent)
                .collect();
            for ent in to_clear {
                self.ecs.despawn(ent);
            }
        }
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

        let mut obstacles = self.collect_obstacles_snapshot();
        obstacles.sort_by_key(|o| o.id);

        let mut pylons = self.collect_pylons_snapshot();
        pylons.sort_by_key(|p| p.id);

        let mut crates = self.collect_crates_snapshot();
        crates.sort_by_key(|c| c.id);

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
        let poly_budget =
            BASE_POLYPHONY_BUDGET + f32::from(sim.profile.upgrades.polyphony_bonus());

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
            polyphony_budget: poly_budget,
            harmonic_lock_active: player_raw.harmonic_lock_active,
            active_bank: rack.active_bank,
            anim_state: player_raw.anim_state,
            anim_timer_ticks: player_raw.anim_timer_ticks,
            expression: player_raw.expression,
            palette: sim.profile.selected_palette,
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
            last_step_idx: rack.sequencers[i].last_step_idx,
            total_steps: 16,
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
            obstacles,
            pylons,
            crates,
            pickups,
            floating_texts,
            rail_surge: sim.rail_surge,
            phase_tethers: sim.phase_tethers.clone(),
            visual_events: sim.visual_events.clone(),
            beat_modifiers: sim.beat_engine.modifiers.clone(),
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
            soundcheck_mode: sim.soundcheck_mode,
            workbench_open: sim.workbench_open,
            studio_preview_playing: sim.studio_preview_playing,
            studio_preview_slot: sim.studio_preview_slot,
            studio_audition_stage: sim.studio_audition_stage,
            signal_shards: sim.profile.signal_shards,
            highest_unlocked_stage: sim.profile.highest_unlocked_stage,
            b_side_unlocked: sim.profile.b_side_unlocked,
            stage_clear: sim.stage_clear_summary.clone(),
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

        mix(&mut h, &[snap.beat_modifiers.current_step_64]);
        mix(&mut h, &snap.beat_modifiers.kick_window_ticks.to_le_bytes());
        mix(&mut h, &snap.beat_modifiers.snare_window_ticks.to_le_bytes());

        for slot in &snap.rack_slots {
            mix(&mut h, &[slot.current_step, slot.last_step_idx, slot.total_steps]);
        }

        for e in &snap.enemies {
            mix(&mut h, &e.id.to_le_bytes());
            mix(&mut h, &e.pos.x.to_bits().to_le_bytes());
            mix(&mut h, &e.pos.y.to_bits().to_le_bytes());
            mix(&mut h, &e.hp.to_bits().to_le_bytes());
            mix(&mut h, &e.shield.to_bits().to_le_bytes());
            mix(&mut h, &[e.gate_breached as u8, e.boss_phase, e.tethered_shielded as u8]);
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

        for py in &snap.pylons {
            mix(&mut h, &py.id.to_le_bytes());
            mix(&mut h, &py.charge.to_bits().to_le_bytes());
        }

        for cr in &snap.crates {
            mix(&mut h, &cr.id.to_le_bytes());
            mix(&mut h, &cr.hp.to_bits().to_le_bytes());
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

    fn push_visual_event(&mut self, event: VisualEvent) {
        let mut ev = event;
        if let VisualEvent::CameraShake { intensity, .. } = &mut ev {
            let scale = self.ecs.resource::<SimState>().settings.screen_shake.clamp(0.0, 2.0);
            *intensity *= scale;
        }
        self.ecs.resource_mut::<SimState>().visual_events.push(ev);
    }

    fn enter_zone(&mut self, zone: Act1ZoneId) {
        log::debug!("Entering Act I zone: {:?}", zone);
        let to_despawn: Vec<Entity> = self
            .ecs
            .query_filtered::<Entity, Or<(
                With<Enemy>,
                With<ActiveAttack>,
                With<EnemyHazard>,
                With<SlideRibbon>,
                With<PadField>,
                With<ArenaObstacle>,
                With<VoltagePylon>,
                With<SupplyCrate>,
                With<WorldPickup>,
            )>>()
            .iter(&self.ecs)
            .collect();
        for e in to_despawn {
            self.ecs.despawn(e);
        }

        let profile = if zone == Act1ZoneId::NeukoellnWgStudio {
            self.ecs
                .resource::<SimState>()
                .studio_audition_stage
                .audio_profile()
        } else {
            zone.audio_profile()
        };
        self.clock.set_bpm(profile.bpm);
        self.clock.half_time_remaining = 0.0;

        let (soundcheck_mode, max_hp) = {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.zone = zone;
            sim.wave_index = 1;
            sim.zone_ticks = 0;
            sim.dialogue_index = 0;
            sim.delayed_echoes.clear();
            sim.floating_texts.clear();
            sim.visual_events.clear();
            sim.phase_tethers.clear();
            sim.rail_surge = None;
            sim.rail_damage_cooldown_ticks = 0;
            sim.stage_on_beat_shots = 0;
            sim.stage_total_shots = 0;
            sim.stage_parries = 0;
            sim.stage_damage_taken = 0.0;
            sim.stage_shards_collected = 0;
            sim.stage_cleared = false;
            sim.stage_clear_summary = None;
            sim.boss_tower_crash_done = false;
            if zone.is_combat_stage() {
                sim.studio_preview_playing = false;
            }

            match zone {
                Act1ZoneId::NeukoellnWgStudio => {
                    sim.total_waves = 0;
                    sim.arena_half_size = Vec2::new(10.0, 7.5);
                    sim.portal_pos = Some(Vec2::new(4.2, -1.6));
                    sim.portal_open = true;
                    sim.workbench_pos = Some(Vec2::new(-1.8, -3.2));
                    sim.eviction_notice_pos = Some(Vec2::new(2.2, -2.8));
                }
                Act1ZoneId::Stage1SpaetiRain | Act1ZoneId::Stage2BackAlley => {
                    sim.total_waves = 2;
                    sim.arena_half_size = Vec2::new(12.5, 8.5);
                    sim.portal_pos = Some(Vec2::new(11.0, 0.0));
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::Stage3AltbauHinterhof
                | Act1ZoneId::Stage5UBahnTunnel
                | Act1ZoneId::Stage6RelayPerimeter
                | Act1ZoneId::Stage7SwitchyardGauntlet => {
                    sim.total_waves = 3;
                    sim.arena_half_size = Vec2::new(13.0, 9.0);
                    sim.portal_pos = Some(Vec2::new(11.5, 0.0));
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::Stage4BoilerMidBoss | Act1ZoneId::Stage8SubstationBoss => {
                    sim.total_waves = 1;
                    sim.arena_half_size = Vec2::new(13.5, 9.5);
                    sim.portal_pos = None;
                    sim.portal_open = false;
                    sim.workbench_pos = None;
                    sim.eviction_notice_pos = None;
                }
                Act1ZoneId::BSideKottiUnderground => {
                    sim.total_waves = 5;
                    sim.arena_half_size = Vec2::new(13.5, 9.5);
                    sim.portal_pos = Some(Vec2::new(11.5, 0.0));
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
            (
                sim.soundcheck_mode,
                100.0 + sim.profile.upgrades.max_hp_bonus(),
            )
        };

        let spawn_pos = match zone {
            Act1ZoneId::NeukoellnWgStudio => Vec2::new(-1.2, -1.0),
            z if z.is_combat_stage() => Vec2::new(-8.5, 0.0),
            _ => Vec2::ZERO,
        };
        if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
            p.pos = spawn_pos;
            p.vel = Vec2::ZERO;
            p.aim_dir = Vec2::X;
            p.max_hp = max_hp;
            p.hp = max_hp;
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

        // Spawn zone fixtures (obstacles, pylons, crates) and initial wave
        match zone {
            Act1ZoneId::NeukoellnWgStudio => {
                let dummy_id = self.spawn_enemy(EnemyKind::SoundcheckDummy, Vec2::new(0.8, -1.8));
                if let Some((_, mut e)) = self
                    .ecs
                    .query::<(&SimId, &mut Enemy)>()
                    .iter_mut(&mut self.ecs)
                    .find(|(id, _)| id.0 == dummy_id)
                {
                    Self::apply_soundcheck_mode_to_dummy(&mut e, soundcheck_mode);
                }
            }
            Act1ZoneId::Stage1SpaetiRain => {
                self.spawn_obstacle(ObstacleKind::SpaetiBollard, Vec2::new(-2.0, -3.5), 0.7);
                self.spawn_obstacle(ObstacleKind::SpaetiBollard, Vec2::new(2.0, 3.5), 0.7);
                self.spawn_pylon(Vec2::new(0.0, 0.0));
                self.spawn_crate(Vec2::new(-3.5, 4.5), SupplyDropKind::SignalShards(15));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage2BackAlley => {
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-1.5, -2.8), 0.85);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(2.5, 2.8), 0.85);
                self.spawn_pylon(Vec2::new(1.5, -3.5));
                self.spawn_crate(Vec2::new(-4.0, -4.5), SupplyDropKind::BatteryHp(28.0));
                self.spawn_crate(Vec2::new(4.0, 4.8), SupplyDropKind::SignalShards(15));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage3AltbauHinterhof => {
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-2.0, -3.2), 0.9);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-2.0, 3.2), 0.9);
                self.spawn_obstacle(ObstacleKind::SpaetiBollard, Vec2::new(3.5, 0.0), 0.75);
                self.spawn_pylon(Vec2::new(0.5, -4.2));
                self.spawn_pylon(Vec2::new(0.5, 4.2));
                self.spawn_crate(Vec2::new(-4.5, 4.8), SupplyDropKind::CryoHeatVent);
                self.spawn_crate(Vec2::new(5.5, -5.0), SupplyDropKind::SignalShards(15));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage4BoilerMidBoss => {
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-3.2, -3.8), 0.95);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-3.2, 3.8), 0.95);
                self.spawn_pylon(Vec2::new(0.0, -5.2));
                self.spawn_pylon(Vec2::new(0.0, 5.2));
                self.spawn_crate(Vec2::new(-5.5, -5.5), SupplyDropKind::BatteryHp(28.0));
                self.spawn_crate(Vec2::new(-5.5, 5.5), SupplyDropKind::CryoHeatVent);
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage5UBahnTunnel => {
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(-2.5, 0.0), 0.85);
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(3.5, 0.0), 0.85);
                self.spawn_pylon(Vec2::new(0.5, -5.0));
                self.spawn_crate(Vec2::new(-4.5, 5.2), SupplyDropKind::SignalShards(15));
                self.spawn_crate(Vec2::new(5.0, -5.4), SupplyDropKind::BatteryHp(28.0));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage6RelayPerimeter => {
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-2.0, -3.5), 0.9);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-2.0, 3.5), 0.9);
                self.spawn_pylon(Vec2::new(1.5, 0.0));
                self.spawn_pylon(Vec2::new(6.0, -4.5));
                self.spawn_crate(Vec2::new(-5.0, -5.0), SupplyDropKind::CryoHeatVent);
                self.spawn_crate(Vec2::new(2.0, 5.5), SupplyDropKind::SignalShards(15));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage7SwitchyardGauntlet => {
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(-2.5, -3.6), 0.9);
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(-2.5, 3.6), 0.9);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(3.2, 0.0), 0.9);
                self.spawn_pylon(Vec2::new(0.0, -5.2));
                self.spawn_pylon(Vec2::new(0.0, 5.2));
                self.spawn_crate(Vec2::new(-5.5, 5.4), SupplyDropKind::BatteryHp(28.0));
                self.spawn_crate(Vec2::new(-5.5, -5.4), SupplyDropKind::CryoHeatVent);
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Stage8SubstationBoss => {
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-3.6, -3.5), 0.95);
                self.spawn_obstacle(ObstacleKind::ConcretePillar, Vec2::new(-3.6, 3.5), 0.95);
                self.spawn_pylon(Vec2::new(0.0, -5.6));
                self.spawn_pylon(Vec2::new(0.0, 5.6));
                self.spawn_crate(Vec2::new(-6.0, -5.8), SupplyDropKind::BatteryHp(28.0));
                self.spawn_crate(Vec2::new(-6.0, 5.8), SupplyDropKind::CryoHeatVent);
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::BSideKottiUnderground => {
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(-2.5, -3.2), 0.9);
                self.spawn_obstacle(ObstacleKind::UBahnBeam, Vec2::new(2.5, 3.2), 0.9);
                self.spawn_pylon(Vec2::new(0.0, 0.0));
                self.spawn_pylon(Vec2::new(5.0, -5.0));
                self.spawn_crate(Vec2::new(-5.5, 5.5), SupplyDropKind::BatteryHp(28.0));
                self.spawn_crate(Vec2::new(-5.5, -5.5), SupplyDropKind::CryoHeatVent);
                self.spawn_crate(Vec2::new(6.0, 5.5), SupplyDropKind::SignalShards(15));
                self.spawn_wave_for_zone(zone, 1);
            }
            Act1ZoneId::Act1Victory => {}
        }

        let is_rain = matches!(
            zone,
            Act1ZoneId::NeukoellnWgStudio
                | Act1ZoneId::Stage1SpaetiRain
                | Act1ZoneId::Stage2BackAlley
                | Act1ZoneId::Stage3AltbauHinterhof
        );
        self.pending_audio.push(AudioCommand::SetAmbience {
            active: is_rain,
            rain_level: if zone == Act1ZoneId::Stage1SpaetiRain {
                0.75
            } else {
                0.35
            },
        });

        self.pending_audio.push(AudioCommand::SetZoneMusic {
            bpm: profile.bpm,
            root_midi: profile.root_midi,
            scale: profile.scale,
            intensity: zone_music_intensity(zone),
            half_time: false,
        });
    }

    fn apply_soundcheck_mode_to_dummy(e: &mut Enemy, mode: game_data::SoundcheckMode) {
        e.hp = e.max_hp;
        e.stagger_ticks = 0;
        e.dummy_reset_ticks = 0;
        match mode {
            game_data::SoundcheckMode::Standard => {
                e.shield = 0.0;
                e.max_shield = 0.0;
                e.gate_threshold = 0.0;
                e.gate_breached = true;
            }
            game_data::SoundcheckMode::Shielded => {
                e.shield = 110.0;
                e.max_shield = 110.0;
                e.gate_threshold = 0.0;
                e.gate_breached = true;
            }
            game_data::SoundcheckMode::NoiseGate => {
                e.shield = 0.0;
                e.max_shield = 0.0;
                e.gate_threshold = NOISE_GATE_THRESHOLD;
                e.gate_breached = false;
                e.gate_breach_ticks = 0;
            }
            game_data::SoundcheckMode::HiPass => {
                e.shield = 0.0;
                e.max_shield = 0.0;
                e.gate_threshold = 0.0;
                e.gate_breached = true;
            }
        }
    }

    fn spawn_obstacle(&mut self, kind: ObstacleKind, pos: Vec2, radius: f32) {
        let id = self.next_id();
        self.ecs.spawn((
            SimId(id),
            ArenaObstacle {
                id,
                pos,
                radius,
                kind,
            },
        ));
    }

    fn spawn_pylon(&mut self, pos: Vec2) {
        let id = self.next_id();
        let bpm = self.clock.bpm.max(60.0);
        // 4 bars = 16 quarter beats
        let four_bars_ticks = ((16.0 * 60.0 / bpm) * 120.0).round() as u16;
        self.ecs.spawn((
            SimId(id),
            VoltagePylon {
                id,
                pos,
                charge: 1.0,
                cooldown_ticks: 0,
            },
            PylonChargeMax(four_bars_ticks.max(120)),
        ));
    }

    fn spawn_crate(&mut self, pos: Vec2, drop: SupplyDropKind) {
        let id = self.next_id();
        self.ecs.spawn((
            SimId(id),
            SupplyCrate {
                id,
                pos,
                hp: 20.0,
                drop,
            },
        ));
    }

    fn spawn_pickup(&mut self, pos: Vec2, kind: PickupKind, label: String) {
        let id = self.next_id();
        self.ecs.spawn((SimId(id), WorldPickup { pos, kind, label }));
    }

    fn spawn_wave_for_zone(&mut self, zone: Act1ZoneId, wave: u8) {
        match (zone, wave) {
            // Stage 1: Späti Rain
            (Act1ZoneId::Stage1SpaetiRain, 1) => {
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.0, -3.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.5, 3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, -2.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, 2.5));
            }
            (Act1ZoneId::Stage1SpaetiRain, 2) => {
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.2, -2.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.2, 2.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.0, 0.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(8.5, -3.2));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(8.5, 3.2));
            }

            // Stage 2: Back-Alley (Feedback Swarmers)
            (Act1ZoneId::Stage2BackAlley, 1) => {
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, -3.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, 3.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(8.0, 0.0));
            }
            (Act1ZoneId::Stage2BackAlley, 2) => {
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, -4.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(5.0, -1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(5.0, 1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 4.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(8.5, -2.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(8.5, 2.5));
            }

            // Stage 3: Altbau Hinterhof (Noise-Gate Turrets + Courtyard)
            (Act1ZoneId::Stage3AltbauHinterhof, 1) => {
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(6.5, 0.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.5, -3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, 3.8));
            }
            (Act1ZoneId::Stage3AltbauHinterhof, 2) => {
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(6.5, -4.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(6.5, 4.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, -1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(7.5, 0.0));
            }
            (Act1ZoneId::Stage3AltbauHinterhof, 3) => {
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.0, -3.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.0, 3.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, -3.5));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, 3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(5.5, 0.0));
            }

            // Stage 4: Boiler Mid-Boss (The Radiator Warden)
            (Act1ZoneId::Stage4BoilerMidBoss, 1) => {
                self.spawn_enemy(EnemyKind::RadiatorWardenMidBoss, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(3.5, -4.5));
            }

            // Stage 5: U8 Tunnel (Hi-Pass Drones + Third Rail Surges)
            (Act1ZoneId::Stage5UBahnTunnel, 1) => {
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.5, -3.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.5, 3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(8.0, 0.0));
            }
            (Act1ZoneId::Stage5UBahnTunnel, 2) => {
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(6.0, -4.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(6.0, 4.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, -1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, 1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(7.5, 0.0));
            }
            (Act1ZoneId::Stage5UBahnTunnel, 3) => {
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.5, -4.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.5, 4.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(8.5, 0.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(7.5, -2.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 0.0));
            }

            // Stage 6: Relay Perimeter (Phase Linkers)
            (Act1ZoneId::Stage6RelayPerimeter, 1) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(7.0, 0.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(5.5, -4.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, 3.5));
            }
            (Act1ZoneId::Stage6RelayPerimeter, 2) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(7.5, -3.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.5, -2.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.5, 3.5));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(8.0, 2.0));
            }
            (Act1ZoneId::Stage6RelayPerimeter, 3) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(7.5, -4.0));
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(7.5, 4.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.0, -2.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 2.5));
            }

            // Stage 7: Switchyard Gauntlet (7-archetype combined arms)
            (Act1ZoneId::Stage7SwitchyardGauntlet, 1) => {
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, -4.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, 4.0));
            }
            (Act1ZoneId::Stage7SwitchyardGauntlet, 2) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(8.0, 0.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.0, -3.5));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(6.5, 3.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, -1.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 1.5));
            }
            (Act1ZoneId::Stage7SwitchyardGauntlet, 3) => {
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.5, -2.5));
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(8.5, 2.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.0, 4.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.0, -4.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(6.5, 0.0));
            }

            // Stage 8: Substation 09 Boss (Eviction Transformer + 4 Capacitor Towers)
            (Act1ZoneId::Stage8SubstationBoss, 1) => {
                self.spawn_enemy(EnemyKind::EvictionTransformerBoss, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::CapacitorTower, Vec2::new(-7.5, -5.2));
                self.spawn_enemy(EnemyKind::CapacitorTower, Vec2::new(-7.5, 5.2));
                self.spawn_enemy(EnemyKind::CapacitorTower, Vec2::new(8.0, -5.2));
                self.spawn_enemy(EnemyKind::CapacitorTower, Vec2::new(8.0, 5.2));
            }

            // Optional B-Side: 5-Wave Kotti Underground
            (Act1ZoneId::BSideKottiUnderground, 1) => {
                self.spawn_enemy(EnemyKind::GroundHum, Vec2::new(4.0, -3.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(5.0, 0.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(5.0, 3.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(7.5, -2.5));
            }
            (Act1ZoneId::BSideKottiUnderground, 2) => {
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.0, -4.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(5.0, 4.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(7.5, 0.0));
            }
            (Act1ZoneId::BSideKottiUnderground, 3) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(8.0, 0.0));
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.5, -2.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, 2.5));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.5, 4.5));
            }
            (Act1ZoneId::BSideKottiUnderground, 4) => {
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.0, -3.5));
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.0, 3.5));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(7.5, 0.0));
                self.spawn_enemy(EnemyKind::NoiseGateTurret, Vec2::new(8.5, -4.5));
            }
            (Act1ZoneId::BSideKottiUnderground, 5) => {
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(8.5, -4.0));
                self.spawn_enemy(EnemyKind::PhaseLinker, Vec2::new(8.5, 4.0));
                self.spawn_enemy(EnemyKind::SubGolemBouncer, Vec2::new(5.5, 0.0));
                self.spawn_enemy(EnemyKind::HiPassDrone, Vec2::new(4.5, -3.0));
                self.spawn_enemy(EnemyKind::StaticGlitch, Vec2::new(6.5, 3.0));
                self.spawn_enemy(EnemyKind::FeedbackSwarmer, Vec2::new(4.0, 0.0));
            }
            _ => {}
        }
    }

    fn spawn_enemy(&mut self, kind: EnemyKind, pos: Vec2) -> u64 {
        let id = self.next_id();
        let hp_mult = if kind == EnemyKind::SoundcheckDummy {
            1.0
        } else {
            self.ecs
                .resource::<SimState>()
                .settings
                .difficulty
                .enemy_hp_mult()
        };

        let (radius, base_hp, shield, gate_threshold, poise, boss_phase, cooldown) = match kind {
            EnemyKind::SoundcheckDummy => (0.65, 500.0, 0.0, 0.0, 100.0, 0, 9999),
            EnemyKind::GroundHum => (0.55, 65.0, 0.0, 0.0, 45.0, 0, 90),
            EnemyKind::StaticGlitch => (0.48, 52.0, 0.0, 0.0, 30.0, 0, 75),
            EnemyKind::NoiseGateTurret => (0.62, 95.0, 0.0, NOISE_GATE_THRESHOLD, 60.0, 0, 110),
            EnemyKind::SubGolemBouncer => (0.85, 160.0, 110.0, 0.0, 90.0, 0, 100),
            EnemyKind::HiPassDrone => (0.50, 68.0, 0.0, 0.0, 38.0, 0, 72),
            EnemyKind::FeedbackSwarmer => (0.42, 38.0, 0.0, 0.0, 24.0, 0, 62),
            EnemyKind::PhaseLinker => (0.68, 115.0, 0.0, 0.0, 70.0, 0, 145),
            EnemyKind::RadiatorWardenMidBoss => (1.15, 460.0, 0.0, 0.0, 130.0, 1, 78),
            EnemyKind::EvictionTransformerBoss => (1.28, 720.0, 0.0, 0.0, 180.0, 1, 74),
            EnemyKind::CapacitorTower => (0.72, 85.0, 0.0, 0.0, 65.0, 0, 180),
        };
        let hp = (base_hp * hp_mult).round();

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
                tethered_shielded: false,
                feedback_heal_count: 0,
                dummy_reset_ticks: 0,
            },
        ));
        id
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

    fn evaluate_slot_timing_with_upgrades(&self, slot: SlotType) -> BeatQuality {
        let sim = self.ecs.resource::<SimState>();
        let assist_bonus = if sim.settings.rhythm_assist { 0.08 } else { 0.0 };
        let tol = sim.profile.upgrades.beat_window_bonus() + assist_bonus;

        let phase_shift =
            -(sim.settings.rhythm_offset_ms as f64 / 1000.0) * (self.clock.bpm as f64 / 60.0);
        let shifted_unwrapped = self.clock.beat_phase + phase_shift;
        let beat_delta = shifted_unwrapped.floor() as i64;
        let beat_phase = shifted_unwrapped.rem_euclid(1.0);
        let beat_in_bar = (i64::from(self.clock.beat_in_bar()) + beat_delta).rem_euclid(4) as u8;

        let dist_to_beat = beat_phase.min(1.0 - beat_phase) as f32;
        let eighth_phase = (beat_phase * 2.0).fract();
        let dist_to_eighth = eighth_phase.min(1.0 - eighth_phase) as f32;
        let half_bar_beat = (beat_in_bar % 2) as f64 + beat_phase;
        let dist_to_half_bar = half_bar_beat.min(2.0 - half_bar_beat) as f32;

        match slot {
            SlotType::SubBass => {
                if dist_to_beat <= 0.16 + tol {
                    BeatQuality::Perfect
                } else if dist_to_beat <= 0.24 + tol {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            SlotType::LeadArp => {
                if dist_to_eighth <= 0.18 + tol {
                    BeatQuality::Perfect
                } else if dist_to_eighth <= 0.26 + tol {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            SlotType::PadTexture => {
                if dist_to_half_bar <= 0.28 + tol {
                    BeatQuality::Perfect
                } else if dist_to_half_bar <= 0.44 + tol {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
            SlotType::PercTrigger => {
                if dist_to_eighth <= 0.22 + tol {
                    BeatQuality::Perfect
                } else if dist_to_eighth <= 0.28 + tol {
                    BeatQuality::Good
                } else {
                    BeatQuality::OffBeat
                }
            }
        }
    }

    fn step_player(&mut self, input: &SimInput, tick: u64, cmds: &mut Vec<AudioCommand>) {
        let (arena_half, cool_mult, dash_cd_mult, hat_bonus) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.arena_half_size,
                sim.profile.upgrades.heat_cooling_mult(),
                sim.profile.upgrades.dash_cd_mult(),
                sim.beat_engine.modifiers.hat_speed_bonus,
            )
        };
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
            p.voice_heat = (p.voice_heat - (40.0 * cool_mult) * SIM_DT).max(0.0);
        } else {
            p.voice_heat = (p.voice_heat - (11.0 * cool_mult) * SIM_DT).max(0.0);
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

        // Frame-1 Tempo Dash (cooldown accelerated by ClosedHat cadence + DashCore upgrade)
        if input.dash_pressed && p.dash_cooldown_ticks == 0 && p.dash_active_ticks == 0 {
            p.dash_dir = if move_dir.length_squared() > 0.0 {
                move_dir
            } else {
                p.aim_dir
            };
            p.dash_active_ticks = 16;
            let cd = (36.0 * dash_cd_mult * (1.0 - hat_bonus * 0.8)).round().max(14.0) as u16;
            p.dash_cooldown_ticks = cd;
            p.invuln_ticks = 18;
            p.anim_state = AoiAnimState::TempoDash;
            p.anim_timer_ticks = 0;

            let beat_q = self.evaluate_slot_timing_with_upgrades(SlotType::PercTrigger);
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
            let speed = PLAYER_BASE_SPEED * (1.0 + hat_bonus) * slow_factor;
            p.vel = move_dir * speed;
        }

        p.pos += p.vel * SIM_DT;
        p.pos = self.resolve_obstacle_collision(p.pos, 0.45);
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
            self.push_visual_event(VisualEvent::EmpRing {
                pos: p.pos,
                radius: 7.0,
                color: [0, 245, 212, 255],
            });
            self.push_visual_event(VisualEvent::CameraShake {
                intensity: 0.45,
                dir: Vec2::Y,
            });
            p.expression = AoiExpression::Ecstatic;
        }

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

        // Slot 4 Parry (PercTrigger) is allowed even when overheated or mid-charge,
        // respecting slot_cooldown_ticks to prevent >16th-note macro click spam.
        let mut fired_parry_this_tick = false;
        let slot3_cd = self.ecs.resource::<RackState>().slot_cooldown_ticks[3];
        if input.slot_just_pressed[3] && slot3_cd == 0 {
            if p.charge_slot.is_some() {
                p.charge_slot = None;
                p.charge_ticks_remaining = 0;
                p.charge_total_ticks = 0;
            }
            let beat_q = self.evaluate_slot_timing_with_upgrades(SlotType::PercTrigger);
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

        // Check slot firing (Frame-1 tap OR 16th-note Piano Roll hold)
        if p.overheated_ticks == 0 && p.charge_slot.is_none() {
            for slot in 0..4 {
                if slot == 3 && fired_parry_this_tick {
                    continue;
                }
                let just_pressed = input.slot_just_pressed[slot];
                let held = input.slot_held[slot];

                if just_pressed {
                    let (cd, windup) = {
                        let rack = self.ecs.resource::<RackState>();
                        (rack.slot_cooldown_ticks[slot], rack.compiled[slot].windup_ticks)
                    };
                    if cd == 0 {
                        let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                        let beat_q = self.evaluate_slot_timing_with_upgrades(slot_type);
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
                    }
                } else if held && self.clock.just_crossed_sixteenth && p.charge_slot.is_none() {
                    let (cd, windup) = {
                        let rack = self.ecs.resource::<RackState>();
                        (rack.slot_cooldown_ticks[slot], rack.compiled[slot].windup_ticks)
                    };
                    if cd == 0 {
                        let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                        let beat_q = self.evaluate_slot_timing_with_upgrades(slot_type);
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
                || (matches!(
                    zone,
                    Act1ZoneId::Stage7SwitchyardGauntlet | Act1ZoneId::Stage8SubstationBoss
                ) && interval == 1);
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

        // Track polyphony usage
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
        let poly_budget = BASE_POLYPHONY_BUDGET
            + f32::from(self.ecs.resource::<SimState>().profile.upgrades.polyphony_bonus());
        p.polyphony_used = (attack_poly + pad_poly + echo_poly).min(poly_budget * 1.5);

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
        let (profile, free_pitch, beat_mods, poly_budget) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.active_audio_profile(),
                sim.settings.free_pitch_override,
                sim.beat_engine.modifiers.clone(),
                BASE_POLYPHONY_BUDGET + f32::from(sim.profile.upgrades.polyphony_bonus()),
            )
        };
        let poly_overflow = p.polyphony_used > poly_budget;
        let half_time = self.clock.is_half_time();
        let step_16 = (self.clock.sixteenth_index % 16) as u8;

        let (seq_event, stats, prev_shot) = {
            let mut rack = self.ecs.resource_mut::<RackState>();
            let patch = rack.banks[rack.active_bank][slot].clone();
            let event = rack.sequencers[slot].step_patch(
                &patch,
                step_16,
                profile.root_midi,
                profile.scale,
                free_pitch,
                immediate,
                beat_quality == BeatQuality::Perfect,
            );

            let Some(ev) = event else {
                return;
            };
            rack.last_midi_notes[slot] = ev.midi_note;
            rack.slot_cooldown_ticks[slot] = 6;
            let stats = rack.compiled[slot].clone();
            let prev = rack.last_shot_end[slot];
            (ev, stats, prev)
        };

        // Track beat accuracy for stage rank grading (pure timing accuracy, separate from Kick buff)
        {
            let mut sim = self.ecs.resource_mut::<SimState>();
            if sim.zone.is_combat_stage() {
                sim.stage_total_shots += 1;
                if beat_quality.is_on_beat() {
                    sim.stage_on_beat_shots += 1;
                }
            }
        }

        p.anim_state = match slot {
            0 => AoiAnimState::SubSlam,
            2 => AoiAnimState::PadCast,
            3 => AoiAnimState::PercParry,
            _ => AoiAnimState::LeadSlash,
        };
        p.anim_timer_ticks = 0;

        // Voice Heat buildup & On-Beat / Kick Window relief (+35% penalty on polyphony overflow)
        if !half_time {
            let kick_heat_mult = if beat_mods.kick_window_ticks > 0 { 0.70 } else { 1.0 };
            let poly_heat_mult = if poly_overflow { 1.35 } else { 1.0 };
            let heat_gain = stats.voice_heat_per_shot
                * (1.0 - beat_quality.heat_relief())
                * kick_heat_mult
                * poly_heat_mult;
            p.voice_heat = (p.voice_heat + heat_gain).min(100.0);
            if p.voice_heat >= 100.0 {
                p.overheated_ticks = 240;
                self.spawn_floating_text(
                    p.pos + Vec2::new(0.0, 1.3),
                    "FUSE OVERHEAT!",
                    [255, 42, 133, 255],
                );
            }
        }

        // Crowd Resonance gain (+40% under Harmonic Lock, 2x under Cowbell window)
        let lock_mult = if p.harmonic_lock_active { 1.4 } else { 1.0 };
        let cowbell_mult = if beat_mods.cowbell_window_ticks > 0 { 2.0 } else { 1.0 };
        let res_gain = match beat_quality {
            BeatQuality::Perfect => 11.0 * lock_mult * cowbell_mult,
            BeatQuality::Good => 6.0 * lock_mult * cowbell_mult,
            BeatQuality::OffBeat => 2.2 * lock_mult * cowbell_mult,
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

        let kick_dmg_mult = if beat_mods.kick_window_ticks > 0 { 1.40 } else { 1.0 };
        let cowbell_crit_mult = if beat_mods.cowbell_window_ticks > 0 { 1.15 } else { 1.0 };
        let snare_poise_mult = if beat_mods.snare_window_ticks > 0 { 1.60 } else { 1.0 };
        let clap_poise_mult = if beat_mods.clap_window_ticks > 0 { 1.20 } else { 1.0 };
        let tom_poise_bonus = if beat_mods.tom_window_ticks > 0 { 8.0 } else { 0.0 };

        let poly_dmg_mult = if poly_overflow { 0.82 } else { 1.0 };
        let dmg_mult = beat_quality.damage_mult()
            * (if seq_event.accent { stats.crit_multiplier } else { 1.0 })
            * (if half_time { 1.25 } else { 1.0 })
            * kick_dmg_mult
            * cowbell_crit_mult
            * poly_dmg_mult;

        let poise_mult = snare_poise_mult * clap_poise_mult;

        match stats.slot_type {
            SlotType::PadTexture => {
                let id = self.next_id();
                let center = p.pos + p.aim_dir * 1.5;
                let duration_ticks =
                    (180.0 * (1.0 + beat_mods.ride_velocity_bonus * 2.0)).round() as u16;
                self.ecs.spawn((
                    SimId(id),
                    PadField {
                        center,
                        radius: stats.width.max(3.6),
                        polyphony_cost: stats.polyphony_cost,
                        ticks_remaining: duration_ticks,
                        max_ticks: duration_ticks,
                        stroke_rgba: stats.stroke_rgba,
                        emissive_rgba: stats.emissive_rgba,
                    },
                ));
            }
            SlotType::PercTrigger => {
                // Active parry window (widened by Clap909) + close-range shock impulse
                p.parry_window_ticks = if beat_mods.clap_window_ticks > 0 { 24 } else { 18 };
                self.spawn_player_attack(
                    slot,
                    p.pos,
                    p.aim_dir,
                    &stats,
                    dmg_mult,
                    poise_mult,
                    tom_poise_bonus,
                    beat_mods.ride_velocity_bonus,
                    beat_mods.rim_window_ticks > 0,
                    seq_event.accent,
                    seq_event.slide,
                    false,
                    tick,
                );
            }
            SlotType::SubBass | SlotType::LeadArp => {
                if slot == 0 {
                    self.push_visual_event(VisualEvent::CameraShake {
                        intensity: 0.16,
                        dir: p.aim_dir,
                    });
                }
                let angle_offset = (seq_event.pitch_norm - 0.5) * 0.22;
                let (s, c) = angle_offset.sin_cos();
                let dir = Vec2::new(
                    p.aim_dir.x * c - p.aim_dir.y * s,
                    p.aim_dir.x * s + p.aim_dir.y * c,
                )
                .normalize_or_zero();
                let shot_dir = if dir.length_squared() > 0.0 {
                    dir
                } else {
                    p.aim_dir
                };

                let endpoint = self.spawn_player_attack(
                    slot,
                    p.pos,
                    shot_dir,
                    &stats,
                    dmg_mult,
                    poise_mult,
                    tom_poise_bonus,
                    beat_mods.ride_velocity_bonus,
                    beat_mods.rim_window_ticks > 0,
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
                                    primary_waveform: stats.primary_waveform,
                                    start: prev_pt,
                                    end: endpoint,
                                    cutoff_hz: stats.cutoff_hz,
                                    release_ms: stats.release_ms,
                                    damage: stats.base_damage * 0.85 * dmg_mult,
                                    poise_damage: stats.poise_damage * 0.65 * poise_mult,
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
        poise_mult: f32,
        tom_poise_bonus: f32,
        ride_vel_bonus: f32,
        rim_gate_shred: bool,
        accent: bool,
        slide: bool,
        is_echo: bool,
        _tick: u64,
    ) -> Vec2 {
        let id = self.next_id();
        let speed = stats.projectile_speed * (1.0 + ride_vel_bonus);
        let max_ticks = if stats.slot_type == SlotType::SubBass {
            14
        } else {
            ((stats.range / speed) * 120.0).round().clamp(10.0, 56.0) as u16
        };
        let threshold_power = stats.threshold_power
            * if accent { 1.85 } else { 1.0 }
            * if rim_gate_shred { 1.34 } else { 1.0 };

        self.ecs.spawn((
            SimId(id),
            ActiveAttack {
                slot,
                is_radial_wave: stats.slot_type == SlotType::SubBass,
                polyphony_cost: stats.polyphony_cost,
                waveform: stats.primary_waveform,
                cutoff_hz: stats.cutoff_hz,
                release_ms: stats.release_ms,
                origin,
                pos: origin + dir * 0.45,
                dir,
                range: stats.range,
                speed,
                width: stats.width * if accent { 1.25 } else { 1.0 },
                damage: stats.base_damage * dmg_mult,
                poise_damage: (stats.poise_damage * poise_mult + tom_poise_bonus)
                    * if accent { 1.4 } else { 1.0 },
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
                hit_pylon_ids: Vec::new(),
                hit_crate_ids: Vec::new(),
            },
        ));

        origin + dir * (stats.range * 0.7)
    }

    fn step_pylons(&mut self) {
        for (mut pylon, max_cd) in self
            .ecs
            .query::<(&mut VoltagePylon, &PylonChargeMax)>()
            .iter_mut(&mut self.ecs)
        {
            if pylon.cooldown_ticks > 0 {
                pylon.cooldown_ticks -= 1;
                let max_t = max_cd.0.max(1) as f32;
                pylon.charge = (1.0 - (pylon.cooldown_ticks as f32 / max_t)).clamp(0.0, 1.0);
                if pylon.cooldown_ticks == 0 {
                    pylon.charge = 1.0;
                }
            }
        }
    }

    fn step_rail_surge(&mut self, _tick: u64, cmds: &mut Vec<AudioCommand>) {
        let (zone, zone_ticks) = {
            let sim = self.ecs.resource::<SimState>();
            (sim.zone, sim.zone_ticks)
        };
        if zone != Act1ZoneId::Stage5UBahnTunnel {
            return;
        }

        // 480-tick (4.0s) deterministic cycle: 0..240 calm, 240..360 telegraph, 360..480 active surge
        let cycle_idx = zone_ticks / 480;
        let phase_tick = zone_ticks % 480;
        let (y_min, y_max) = if cycle_idx.is_multiple_of(2) {
            (-4.6, -1.8)
        } else {
            (1.8, 4.6)
        };
        let telegraphing = (240..360).contains(&phase_tick);
        let active = phase_tick >= 360;

        self.ecs.resource_mut::<SimState>().rail_surge = Some(RailSurgeSnapshot {
            active,
            telegraphing,
            y_min,
            y_max,
        });

        if active {
            let (player_pos, invuln, dashing, dmg_cd) = {
                let p = self
                    .ecs
                    .query::<&Player>()
                    .iter(&self.ecs)
                    .next()
                    .expect("Player exists");
                let cd = self.ecs.resource::<SimState>().rail_damage_cooldown_ticks;
                (p.pos, p.invuln_ticks, p.dash_active_ticks, cd)
            };

            if player_pos.y >= y_min
                && player_pos.y <= y_max
                && invuln == 0
                && dashing == 0
                && dmg_cd == 0
            {
                let dmg_mult = self
                    .ecs
                    .resource::<SimState>()
                    .settings
                    .difficulty
                    .enemy_dmg_mult();
                let dmg = 12.0 * dmg_mult;
                self.ecs.resource_mut::<SimState>().rail_damage_cooldown_ticks = 40;
                self.ecs.resource_mut::<SimState>().stage_damage_taken += dmg;
                cmds.push(AudioCommand::SfxEvent(SfxKind::PlayerHit));
                if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                    p.hp = (p.hp - dmg).max(0.0);
                    p.hit_flash_ticks = 10;
                    p.anim_state = AoiAnimState::HitRecoil;
                    p.anim_timer_ticks = 0;
                }
                self.spawn_floating_text(
                    player_pos + Vec2::new(0.0, 1.0),
                    "3RD RAIL SURGE!",
                    [255, 158, 44, 255],
                );
            }
        }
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
                1.0,
                0.0,
                0.0,
                false,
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
        for (entity, mut pad) in self
            .ecs
            .query::<(Entity, &mut PadField)>()
            .iter_mut(&mut self.ecs)
        {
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

        // Snapshot enemies, pylons, crates in deterministic SimId order
        let mut enemy_targets: Vec<(Entity, u64, Enemy)> = self
            .ecs
            .query::<(Entity, &SimId, &Enemy)>()
            .iter(&self.ecs)
            .map(|(ent, id, e)| (ent, id.0, e.clone()))
            .collect();
        enemy_targets.sort_by_key(|(_, id, _)| *id);

        let mut pylon_targets: Vec<(Entity, u64, Vec2, f32)> = self
            .ecs
            .query::<(Entity, &SimId, &VoltagePylon)>()
            .iter(&self.ecs)
            .map(|(ent, id, py)| (ent, id.0, py.pos, py.charge))
            .collect();
        pylon_targets.sort_by_key(|(_, id, _, _)| *id);

        let mut crate_targets: Vec<(Entity, u64, Vec2)> = self
            .ecs
            .query::<(Entity, &SimId, &SupplyCrate)>()
            .iter(&self.ecs)
            .map(|(ent, id, cr)| (ent, id.0, cr.pos))
            .collect();
        crate_targets.sort_by_key(|(_, id, _)| *id);

        let mut hit_events: Vec<PendingHit> = Vec::new();
        let mut triggered_pylons: Vec<(Entity, u64, Vec2)> = Vec::new();
        let mut crate_hits: Vec<(Entity, u64, f32)> = Vec::new();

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
                        waveform: atk.waveform,
                        cutoff_hz: atk.cutoff_hz,
                        release_ms: atk.release_ms,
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

            // Check Voltage Pylon triggers (SubBass slot 0 OR Accent shot)
            if atk.slot == 0 || atk.accent {
                for (py_ent, py_id, py_pos, py_charge) in &pylon_targets {
                    if *py_charge >= 1.0
                        && !atk.hit_pylon_ids.contains(py_id)
                        && atk.pos.distance(*py_pos) <= hit_radius + 0.65
                    {
                        atk.hit_pylon_ids.push(*py_id);
                        triggered_pylons.push((*py_ent, *py_id, *py_pos));
                    }
                }
            }

            // Check Supply Crate destruction
            for (cr_ent, cr_id, cr_pos) in &crate_targets {
                if !atk.hit_crate_ids.contains(cr_id)
                    && atk.pos.distance(*cr_pos) <= hit_radius + 0.60
                {
                    atk.hit_crate_ids.push(*cr_id);
                    crate_hits.push((*cr_ent, *cr_id, atk.damage));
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
                        waveform: rib.primary_waveform,
                        cutoff_hz: rib.cutoff_hz,
                        release_ms: rib.release_ms,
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

        // Process triggered EMP Voltage Pylons (sorted & deduped by id)
        triggered_pylons.sort_unstable_by_key(|(_, id, _)| *id);
        triggered_pylons.dedup_by_key(|(_, id, _)| *id);
        for (py_ent, _, py_pos) in triggered_pylons {
            let mut already_triggered = false;
            let max_cd = self.ecs.entity(py_ent).get::<PylonChargeMax>().copied();
            if let (Some(mut py), Some(max_cd)) = (
                self.ecs.entity_mut(py_ent).get_mut::<VoltagePylon>(),
                max_cd,
            ) {
                if py.charge >= 1.0 {
                    py.charge = 0.0;
                    py.cooldown_ticks = max_cd.0;
                } else {
                    already_triggered = true;
                }
            }
            if already_triggered {
                continue;
            }
            cmds.push(AudioCommand::SfxEvent(SfxKind::PylonEmp));
            self.push_visual_event(VisualEvent::EmpRing {
                pos: py_pos,
                radius: 4.5,
                color: [0, 245, 212, 255],
            });
            self.push_visual_event(VisualEvent::CameraShake {
                intensity: 0.42,
                dir: Vec2::Y,
            });
            self.spawn_floating_text(
                py_pos + Vec2::new(0.0, 1.0),
                "EMP DETONATION!",
                [0, 245, 212, 255],
            );

            for (_, e_id, enemy) in &enemy_targets {
                if enemy.kind != EnemyKind::SoundcheckDummy && enemy.pos.distance(py_pos) <= 4.5 {
                    hit_events.push(PendingHit {
                        attack_sim_id: u64::MAX - 1,
                        enemy_id: *e_id,
                        waveform: Waveform::Noise,
                        cutoff_hz: 2400.0,
                        release_ms: 40.0,
                        damage: 48.0,
                        poise_damage: 65.0,
                        shield_break_mult: 1.5,
                        armor_shred: 0.35,
                        threshold_power: 60.0,
                        impulse: (enemy.pos - py_pos).normalize_or_zero() * 3.0,
                        accent: true,
                    });
                }
            }
        }

        // Process Supply Crate damage & drops
        crate_hits.sort_unstable_by_key(|(_, id, _)| *id);
        for (cr_ent, _, dmg) in crate_hits {
            let mut shattered: Option<(Vec2, SupplyDropKind)> = None;
            if let Some(mut cr) = self.ecs.entity_mut(cr_ent).get_mut::<SupplyCrate>() {
                cr.hp -= dmg;
                if cr.hp <= 0.0 {
                    shattered = Some((cr.pos, cr.drop));
                }
            }
            if let Some((pos, drop)) = shattered {
                self.ecs.despawn(cr_ent);
                cmds.push(AudioCommand::SfxEvent(SfxKind::CrateBreak));
                self.push_visual_event(VisualEvent::ParticleBurst {
                    pos,
                    color: [255, 158, 44, 255],
                    count: 10,
                    speed: 4.5,
                });
                let (p_kind, label) = match drop {
                    SupplyDropKind::SignalShards(n) => {
                        (PickupKind::SignalShards(n), format!("+{n} Shards"))
                    }
                    SupplyDropKind::BatteryHp(hp) => {
                        (PickupKind::BatteryHp(hp), format!("+{hp:.0} HP"))
                    }
                    SupplyDropKind::CryoHeatVent => {
                        (PickupKind::CryoHeatVent, "Cryo Vent".to_string())
                    }
                };
                self.spawn_pickup(pos, p_kind, label);
            }
        }

        hit_events.sort_unstable_by_key(|h| (h.attack_sim_id, h.enemy_id));

        // Apply all hit events deterministically
        for hit in hit_events {
            self.apply_damage_to_enemy(&hit, tick, cmds);
        }
    }

    fn apply_damage_to_enemy(
        &mut self,
        hit: &PendingHit,
        tick: u64,
        cmds: &mut Vec<AudioCommand>,
    ) {
        let (rim_shred, soundcheck_mode) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.beat_engine.modifiers.rim_window_ticks > 0,
                sim.soundcheck_mode,
            )
        };
        let mut spawn_note: Option<(Vec2, String, [u8; 4])> = None;
        let mut soundcheck_hit: Option<SoundcheckHit> = None;
        let mut enemy_died = false;
        let mut died_kind: Option<EnemyKind> = None;
        let mut enemy_pos = Vec2::ZERO;
        let mut extra_burst: Option<(Vec2, [u8; 4])> = None;

        for (id, mut e) in self
            .ecs
            .query::<(&SimId, &mut Enemy)>()
            .iter_mut(&mut self.ecs)
        {
            if id.0 != hit.enemy_id {
                continue;
            }
            enemy_pos = e.pos;
            e.hit_flash_ticks = 6;

            // Hi-Pass Drone (and SoundcheckMode::HiPass Dummy) deflects cutoff < 600 Hz unless Noise
            let is_hipass_protected = e.kind == EnemyKind::HiPassDrone
                || (e.kind == EnemyKind::SoundcheckDummy
                    && soundcheck_mode == game_data::SoundcheckMode::HiPass);
            if is_hipass_protected
                && hit.cutoff_hz < 600.0
                && !matches!(hit.waveform, Waveform::Noise)
            {
                spawn_note = Some((
                    e.pos + Vec2::new(0.0, 0.9),
                    "LOW-PASS DEFLECT!".into(),
                    [102, 217, 255, 255],
                ));
                extra_burst = Some((e.pos, [102, 217, 255, 255]));
                break;
            }

            // Feedback Swarmer acoustic counterplay: heals +10 HP on release_ms > 150.0 (capped)
            if e.kind == EnemyKind::FeedbackSwarmer
                && hit.release_ms > 150.0
                && e.feedback_heal_count < 3
            {
                e.feedback_heal_count += 1;
                e.hp = (e.hp + 10.0).min(e.max_hp);
                spawn_note = Some((
                    e.pos + Vec2::new(0.0, 0.9),
                    "FEEDBACK! +10".into(),
                    [255, 42, 133, 255],
                ));
                extra_burst = Some((e.pos, [255, 42, 133, 255]));
                break;
            }

            // Noise-Gate threshold check (Rimshot / MetallicClank lowers threshold by 25%)
            let effective_gate = if rim_shred {
                e.gate_threshold * 0.75
            } else {
                e.gate_threshold
            };
            if e.gate_threshold > 0.0 && !e.gate_breached {
                if hit.threshold_power >= effective_gate {
                    e.gate_breached = true;
                    e.gate_breach_ticks = 360;
                    cmds.push(AudioCommand::SfxEvent(SfxKind::GateBreach));
                    spawn_note = Some((
                        e.pos + Vec2::new(0.0, 0.9),
                        "GATE BREACH!".into(),
                        [0, 245, 212, 255],
                    ));
                } else {
                    let chip = (hit.damage * 0.1).max(1.0);
                    e.hp = (e.hp - chip).max(1.0);
                    spawn_note = Some((
                        e.pos + Vec2::new(0.0, 0.9),
                        "GATE BLOCKED".into(),
                        [255, 158, 44, 255],
                    ));
                    break;
                }
            }

            let vuln_mult = if e.gate_threshold > 0.0 && e.gate_breached {
                1.45
            } else {
                1.0
            };
            let shred_mult = if e.max_shield > 0.0
                || matches!(
                    e.kind,
                    EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss
                ) {
                1.0 + hit.armor_shred * 0.25
            } else {
                1.0
            };
            let dry_bonus = if e.kind == EnemyKind::FeedbackSwarmer && hit.release_ms <= 150.0 {
                1.35
            } else {
                1.0
            };
            let tether_mult = if e.tethered_shielded { 0.50 } else { 1.0 };

            let mut final_hp_damage =
                hit.damage * vuln_mult * shred_mult * dry_bonus * tether_mult;

            // Shield check
            if e.shield > 0.0 {
                let shield_dmg = final_hp_damage * hit.shield_break_mult;
                e.shield = (e.shield - shield_dmg).max(0.0);
                final_hp_damage *= 0.20;
                if e.shield <= 0.0 {
                    cmds.push(AudioCommand::SfxEvent(SfxKind::ShieldBreak));
                    spawn_note = Some((
                        e.pos + Vec2::new(0.0, 1.0),
                        "SHIELD BREAK!".into(),
                        [0, 245, 212, 255],
                    ));
                    extra_burst = Some((e.pos, [0, 245, 212, 255]));
                    if e.kind == EnemyKind::SoundcheckDummy && e.max_shield > 0.0 {
                        e.dummy_reset_ticks = 90;
                    }
                }
            }

            // Soundcheck dummy never dies and records DPS telemetry
            if e.kind == EnemyKind::SoundcheckDummy {
                e.hp = (e.hp - final_hp_damage).max(e.max_hp * 0.2);
                if e.hp <= e.max_hp * 0.25 {
                    e.hp = e.max_hp;
                }
                e.poise = (e.poise - hit.poise_damage).max(0.0);
                if e.poise <= 0.0 {
                    e.poise = e.max_poise;
                    e.stagger_ticks = 45;
                }
                soundcheck_hit = Some(SoundcheckHit {
                    tick,
                    damage: final_hp_damage,
                    poise_damage: hit.poise_damage,
                    threshold_power: hit.threshold_power,
                });
                if spawn_note.is_none() {
                    spawn_note = Some((
                        e.pos + Vec2::new(0.0, 0.8),
                        format!("{:.0}", final_hp_damage),
                        if hit.accent {
                            [255, 42, 133, 255]
                        } else {
                            [0, 245, 212, 255]
                        },
                    ));
                }
                break;
            }

            e.hp = (e.hp - final_hp_damage).max(0.0);
            e.poise = (e.poise - hit.poise_damage).max(0.0);
            if e.poise <= 0.0 {
                e.poise = e.max_poise;
                e.stagger_ticks = 50;
            }

            if !matches!(
                e.kind,
                EnemyKind::NoiseGateTurret
                    | EnemyKind::PhaseLinker
                    | EnemyKind::CapacitorTower
                    | EnemyKind::EvictionTransformerBoss
                    | EnemyKind::RadiatorWardenMidBoss
            ) {
                e.pos += hit.impulse * 0.14;
            }

            if spawn_note.is_none() {
                spawn_note = Some((
                    e.pos + Vec2::new(0.0, 0.8),
                    format!("{:.0}", final_hp_damage),
                    if hit.accent {
                        [255, 42, 133, 255]
                    } else {
                        [255, 255, 255, 255]
                    },
                ));
            }

            if e.hp <= 0.0 {
                enemy_died = true;
                died_kind = Some(e.kind);
            }
            break;
        }

        if let Some((pos, color)) = extra_burst {
            self.push_visual_event(VisualEvent::ParticleBurst {
                pos,
                color,
                count: 8,
                speed: 4.0,
            });
        }

        if let Some((pos, text, color)) = spawn_note {
            self.spawn_floating_text(pos, text, color);
        }

        if let Some(hit_rec) = soundcheck_hit {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.soundcheck_total_hits += 1;
            sim.soundcheck_last_dmg = hit_rec.damage;
            sim.soundcheck_last_poise = hit_rec.poise_damage;
            sim.soundcheck_last_threshold = hit_rec.threshold_power;
            sim.soundcheck_hits.push(hit_rec);
        }

        if enemy_died {
            cmds.push(AudioCommand::SfxEvent(SfxKind::EnemyDown));
            self.push_visual_event(VisualEvent::ParticleBurst {
                pos: enemy_pos,
                color: [0, 245, 212, 255],
                count: 10,
                speed: 4.2,
            });
            let target_ent = self
                .ecs
                .query::<(Entity, &SimId)>()
                .iter(&self.ecs)
                .find(|(_, id)| id.0 == hit.enemy_id)
                .map(|(ent, _)| ent);
            if let Some(ent) = target_ent {
                self.ecs.despawn(ent);
            }
            self.spawn_floating_text(enemy_pos, "TERMINATED", [0, 245, 212, 255]);

            // If EvictionTransformerBoss died, despawn any leftover CapacitorTowers cleanly
            if died_kind == Some(EnemyKind::EvictionTransformerBoss) {
                let towers: Vec<Entity> = self
                    .ecs
                    .query::<(Entity, &Enemy)>()
                    .iter(&self.ecs)
                    .filter(|(_, e)| e.kind == EnemyKind::CapacitorTower)
                    .map(|(ent, _)| ent)
                    .collect();
                for t in towers {
                    self.ecs.despawn(t);
                }
            }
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
        let (arena_half, glitch_aggro, dmg_mult, snare_window) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.arena_half_size,
                sim.beat_engine.modifiers.glitch_aggro_mult,
                sim.settings.difficulty.enemy_dmg_mult(),
                sim.beat_engine.modifiers.snare_window_ticks > 0,
            )
        };
        let pad_zones: Vec<(Vec2, f32)> = self
            .ecs
            .query::<&PadField>()
            .iter(&self.ecs)
            .map(|p| (p.center, p.radius))
            .collect();

        // Compute PhaseLinker tethers & CapacitorTower tethers deterministically
        let mut enemy_snapshot_list: Vec<(u64, EnemyKind, Vec2)> = self
            .ecs
            .query::<(&SimId, &Enemy)>()
            .iter(&self.ecs)
            .map(|(id, e)| (id.0, e.kind, e.pos))
            .collect();
        enemy_snapshot_list.sort_unstable_by_key(|(id, _, _)| *id);

        let mut tethered_ids: Vec<u64> = Vec::new();
        let mut new_tethers: Vec<PhaseTetherSnapshot> = Vec::new();

        for &(_, kind, linker_pos) in &enemy_snapshot_list {
            if kind == EnemyKind::PhaseLinker {
                let mut candidates: Vec<(u64, Vec2, f32)> = enemy_snapshot_list
                    .iter()
                    .filter(|(_, k, _)| {
                        !matches!(k, EnemyKind::PhaseLinker | EnemyKind::SoundcheckDummy)
                    })
                    .map(|(id, _, pos)| (*id, *pos, pos.distance_squared(linker_pos)))
                    .filter(|(_, _, d2)| *d2 <= 14.0 * 14.0)
                    .collect();
                candidates.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
                for (ally_id, ally_pos, _) in candidates.into_iter().take(2) {
                    if !tethered_ids.contains(&ally_id) {
                        tethered_ids.push(ally_id);
                    }
                    new_tethers.push(PhaseTetherSnapshot {
                        from: linker_pos,
                        to: ally_pos,
                    });
                }
            }
        }

        // Check CapacitorTower state for Stage 8 Boss Phase 2
        let mut boss_pos_phase: Option<(u64, Vec2, u8)> = None;
        let mut alive_towers: Vec<(u64, Vec2)> = Vec::new();
        for &(id, kind, pos) in &enemy_snapshot_list {
            if kind == EnemyKind::EvictionTransformerBoss {
                if let Some((_, b)) = self
                    .ecs
                    .query::<(&SimId, &Enemy)>()
                    .iter(&self.ecs)
                    .find(|(eid, _)| eid.0 == id)
                {
                    boss_pos_phase = Some((id, pos, b.boss_phase));
                }
            } else if kind == EnemyKind::CapacitorTower {
                alive_towers.push((id, pos));
            }
        }
        if let Some((_, b_pos, 2)) = boss_pos_phase {
            for &(_, t_pos) in &alive_towers {
                new_tethers.push(PhaseTetherSnapshot {
                    from: t_pos,
                    to: b_pos,
                });
            }
        }
        self.ecs.resource_mut::<SimState>().phase_tethers = new_tethers;

        let enemy_ids: Vec<u64> = enemy_snapshot_list.iter().map(|(id, _, _)| *id).collect();
        let total_enemies_alive = enemy_ids.len();
        let mut pending_hazards: Vec<(HazardKind, Vec2, Vec2, f32, f32, u16)> = Vec::new();
        let mut pending_summons: Vec<(EnemyKind, Vec2)> = Vec::new();
        let mut phase_banner: Option<(Vec2, String, Option<SfxKind>)> = None;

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

            e.tethered_shielded = tethered_ids.contains(&e_id);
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
                if e.dummy_reset_ticks > 0 {
                    e.dummy_reset_ticks -= 1;
                    if e.dummy_reset_ticks == 0 {
                        let mode = self.ecs.resource::<SimState>().soundcheck_mode;
                        Self::apply_soundcheck_mode_to_dummy(&mut e, mode);
                    }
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

            let in_pad = pad_zones.iter().any(|(c, r)| c.distance(e.pos) <= *r);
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

            // Stage 4 Mid-Boss 2-phase transition
            if e.kind == EnemyKind::RadiatorWardenMidBoss && e.boss_phase == 1 && e.hp <= e.max_hp * 0.50 {
                e.boss_phase = 2;
                phase_banner = Some((
                    e.pos + Vec2::new(0.0, 1.4),
                    "OVERPRESSURE VENT!".into(),
                    Some(SfxKind::MidBossPhase),
                ));
                if total_enemies_alive < 5 {
                    pending_summons.push((EnemyKind::FeedbackSwarmer, e.pos + Vec2::new(-2.2, -2.0)));
                    pending_summons.push((EnemyKind::FeedbackSwarmer, e.pos + Vec2::new(-2.2, 2.0)));
                }
            }

            // Stage 8 Boss 3-phase transitions + Capacitor Tower shield regen/crash
            if e.kind == EnemyKind::EvictionTransformerBoss {
                if e.hp <= e.max_hp * 0.33 && e.boss_phase < 3 {
                    e.boss_phase = 3;
                    e.shield = 0.0;
                    e.gate_threshold = 0.0;
                    e.gate_breached = true;
                    phase_banner = Some((
                        e.pos + Vec2::new(0.0, 1.4),
                        "PHASE 3: ARC DISCHARGE".into(),
                        Some(SfxKind::MidBossPhase),
                    ));
                } else if e.boss_phase == 1 && e.hp <= e.max_hp * 0.66 {
                    e.boss_phase = 2;
                    e.shield = 160.0;
                    e.max_shield = 160.0;
                    e.gate_threshold = NOISE_GATE_THRESHOLD;
                    e.gate_breached = false;
                    phase_banner = Some((
                        e.pos + Vec2::new(0.0, 1.4),
                        "PHASE 2: CAPACITOR SHIELD".into(),
                        Some(SfxKind::MidBossPhase),
                    ));
                } else if e.boss_phase == 2 {
                    if !alive_towers.is_empty() {
                        let regen = alive_towers.len() as f32 * 6.0 * SIM_DT;
                        e.shield = (e.shield + regen).min(e.max_shield);
                    } else if !self.ecs.resource::<SimState>().boss_tower_crash_done {
                        self.ecs.resource_mut::<SimState>().boss_tower_crash_done = true;
                        e.shield = 0.0;
                        e.stagger_ticks = 90;
                        cmds.push(AudioCommand::SfxEvent(SfxKind::ShieldBreak));
                        phase_banner = Some((
                            e.pos + Vec2::new(0.0, 1.4),
                            "CAPACITOR CRASH!".into(),
                            None,
                        ));
                    }
                }
            }

            let to_player = player_snapshot.pos - e.pos;
            let dist = to_player.length();
            let dir_to_player = if dist > 1e-4 {
                to_player / dist
            } else {
                Vec2::X
            };
            let perp = Vec2::new(-dir_to_player.y, dir_to_player.x);

            // Movement behavior per archetype
            match e.kind {
                EnemyKind::GroundHum => {
                    if dist > 2.4 {
                        e.vel = dir_to_player * (1.7 * time_scale);
                        e.pos += e.vel * SIM_DT;
                    }
                }
                EnemyKind::StaticGlitch => {
                    e.phase_shift_accum += time_scale * glitch_aggro;
                    if self.clock.just_crossed_sixteenth && e.phase_shift_accum >= 24.0 {
                        e.phase_shift_accum = 0.0;
                        let angle = ((tick as f32 * 0.37) + e_id as f32).sin() * 2.2;
                        e.pos += (perp * angle + dir_to_player * 0.6) * time_scale;
                    }
                }
                EnemyKind::SubGolemBouncer => {
                    if dist > 2.0 {
                        e.vel = dir_to_player * (1.45 * time_scale);
                        e.pos += e.vel * SIM_DT;
                    }
                }
                EnemyKind::HiPassDrone => {
                    // Fast strafing skimmer maintaining mid-range
                    let orbit_sign = if e_id.is_multiple_of(2) { 1.0 } else { -1.0 };
                    let radial = if dist > 5.8 {
                        dir_to_player * 1.4
                    } else if dist < 3.4 {
                        -dir_to_player * 1.4
                    } else {
                        Vec2::ZERO
                    };
                    e.vel = (perp * (2.9 * orbit_sign) + radial) * time_scale;
                    e.pos += e.vel * SIM_DT;
                }
                EnemyKind::FeedbackSwarmer => {
                    if dist > 1.4 {
                        e.vel = dir_to_player * (3.2 * time_scale);
                        e.pos += e.vel * SIM_DT;
                    }
                }
                EnemyKind::NoiseGateTurret
                | EnemyKind::PhaseLinker
                | EnemyKind::CapacitorTower
                | EnemyKind::RadiatorWardenMidBoss
                | EnemyKind::EvictionTransformerBoss
                | EnemyKind::SoundcheckDummy => {}
            }

            if !matches!(
                e.kind,
                EnemyKind::NoiseGateTurret
                    | EnemyKind::PhaseLinker
                    | EnemyKind::CapacitorTower
                    | EnemyKind::EvictionTransformerBoss
                    | EnemyKind::RadiatorWardenMidBoss
            ) {
                e.pos = self.resolve_obstacle_collision(e.pos, e.radius);
            }
            e.pos.x = e.pos.x.clamp(-arena_half.x + 0.8, arena_half.x - 0.8);
            e.pos.y = e.pos.y.clamp(-arena_half.y + 0.8, arena_half.y - 0.8);

            // Telegraph & attack cadence
            if e.telegraph_ticks > 0 {
                e.telegraph_accum += time_scale;
                let tele_steps = e.telegraph_accum.floor() as u16;
                e.telegraph_accum -= tele_steps as f32;
                e.telegraph_ticks = e.telegraph_ticks.saturating_sub(tele_steps);
                if e.telegraph_ticks == 0 {
                    e.telegraph_accum = 0.0;
                    match e.kind {
                        EnemyKind::GroundHum => {
                            pending_hazards.push((
                                HazardKind::SineRing,
                                e.pos,
                                Vec2::ZERO,
                                3.8,
                                12.0 * dmg_mult,
                                52,
                            ));
                        }
                        EnemyKind::StaticGlitch => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 9.5,
                                0.35,
                                10.0 * dmg_mult,
                                90,
                            ));
                        }
                        EnemyKind::NoiseGateTurret => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 8.0,
                                0.4,
                                14.0 * dmg_mult,
                                110,
                            ));
                        }
                        EnemyKind::SubGolemBouncer => {
                            pending_hazards.push((
                                HazardKind::SubWave,
                                e.pos,
                                Vec2::ZERO,
                                4.4,
                                18.0 * dmg_mult,
                                48,
                            ));
                        }
                        EnemyKind::HiPassDrone => {
                            pending_hazards.push((
                                HazardKind::HiPassDart,
                                e.pos,
                                dir_to_player * 12.0,
                                0.32,
                                11.0 * dmg_mult,
                                85,
                            ));
                        }
                        EnemyKind::FeedbackSwarmer => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 8.5,
                                0.30,
                                9.0 * dmg_mult,
                                65,
                            ));
                        }
                        EnemyKind::PhaseLinker => {
                            if dist <= 6.5 {
                                pending_hazards.push((
                                    HazardKind::SineRing,
                                    e.pos,
                                    Vec2::ZERO,
                                    3.2,
                                    10.0 * dmg_mult,
                                    48,
                                ));
                            }
                        }
                        EnemyKind::CapacitorTower => {
                            pending_hazards.push((
                                HazardKind::StaticBolt,
                                e.pos,
                                dir_to_player * 7.5,
                                0.36,
                                10.0 * dmg_mult,
                                110,
                            ));
                        }
                        EnemyKind::RadiatorWardenMidBoss => {
                            if e.boss_phase == 1 {
                                pending_hazards.push((
                                    HazardKind::SteamWave,
                                    e.pos,
                                    dir_to_player * 8.2,
                                    0.65,
                                    16.0 * dmg_mult,
                                    90,
                                ));
                                pending_hazards.push((
                                    HazardKind::SubWave,
                                    e.pos,
                                    Vec2::ZERO,
                                    4.8,
                                    16.0 * dmg_mult,
                                    52,
                                ));
                            } else {
                                for spread in [-0.28_f32, 0.28] {
                                    let (s, c) = spread.sin_cos();
                                    let d = Vec2::new(
                                        dir_to_player.x * c - dir_to_player.y * s,
                                        dir_to_player.x * s + dir_to_player.y * c,
                                    );
                                    pending_hazards.push((
                                        HazardKind::SteamWave,
                                        e.pos,
                                        d * 9.5,
                                        0.68,
                                        18.0 * dmg_mult,
                                        95,
                                    ));
                                }
                            }
                        }
                        EnemyKind::EvictionTransformerBoss => match e.boss_phase {
                            1 => {
                                pending_hazards.push((
                                    HazardKind::SineRing,
                                    e.pos,
                                    Vec2::ZERO,
                                    5.2,
                                    16.0 * dmg_mult,
                                    64,
                                ));
                                if total_enemies_alive < 6 {
                                    pending_summons.push((
                                        EnemyKind::GroundHum,
                                        e.pos + Vec2::new(-2.5, 2.2),
                                    ));
                                }
                            }
                            2 => {
                                pending_hazards.push((
                                    HazardKind::SubWave,
                                    e.pos,
                                    Vec2::ZERO,
                                    5.6,
                                    18.0 * dmg_mult,
                                    64,
                                ));
                                pending_hazards.push((
                                    HazardKind::StaticBolt,
                                    e.pos,
                                    dir_to_player * 9.0,
                                    0.42,
                                    14.0 * dmg_mult,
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
                                        16.0 * dmg_mult,
                                        95,
                                    ));
                                }
                            }
                        },
                        EnemyKind::SoundcheckDummy => {}
                    }
                    e.action_cooldown_ticks = match e.kind {
                        EnemyKind::EvictionTransformerBoss => {
                            if e.boss_phase == 3 { 45 } else { 70 }
                        }
                        EnemyKind::RadiatorWardenMidBoss => {
                            if e.boss_phase == 2 { 55 } else { 74 }
                        }
                        EnemyKind::StaticGlitch => 70,
                        EnemyKind::HiPassDrone => 68,
                        EnemyKind::FeedbackSwarmer => 58,
                        EnemyKind::CapacitorTower => 170,
                        _ => 96,
                    };
                    e.cooldown_accum = 0.0;
                }
            } else if e.action_cooldown_ticks > 0 {
                let cd_rate = if e.kind == EnemyKind::StaticGlitch {
                    time_scale * glitch_aggro
                } else {
                    time_scale
                };
                e.cooldown_accum += cd_rate;
                let cd_steps = e.cooldown_accum.floor() as u16;
                e.cooldown_accum -= cd_steps as f32;
                e.action_cooldown_ticks = e.action_cooldown_ticks.saturating_sub(cd_steps);
            } else {
                e.telegraph_ticks = match e.kind {
                    EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss => 30,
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

        if let Some((pos, text, maybe_sfx)) = phase_banner {
            self.spawn_floating_text(pos, text, [255, 42, 133, 255]);
            if let Some(sfx) = maybe_sfx {
                cmds.push(AudioCommand::SfxEvent(sfx));
            }
            self.push_visual_event(VisualEvent::CameraShake {
                intensity: 0.35,
                dir: Vec2::Y,
            });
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

        // Snapshot obstacles for enemy bolt blocking
        let obstacles: Vec<(Vec2, f32)> = self
            .ecs
            .query::<&ArenaObstacle>()
            .iter(&self.ecs)
            .map(|o| (o.pos, o.radius))
            .collect();

        // Snapshot live enemies for parried-projectile flight collision checks
        let mut live_enemies: Vec<(u64, Vec2, f32)> = self
            .ecs
            .query::<(&SimId, &Enemy)>()
            .iter(&self.ecs)
            .filter(|(_, e)| e.kind != EnemyKind::SoundcheckDummy)
            .map(|(id, e)| (id.0, e.pos, e.radius))
            .collect();
        live_enemies.sort_unstable_by_key(|(id, _, _)| *id);

        // Advance EnemyHazards in deterministic SimId order
        let mut hazard_order: Vec<(u64, Entity)> = self
            .ecs
            .query::<(Entity, &SimId, &EnemyHazard)>()
            .iter(&self.ecs)
            .map(|(ent, id, _)| (id.0, ent))
            .collect();
        hazard_order.sort_unstable_by_key(|(id, _)| *id);

        let mut expired_hazards = Vec::new();
        let mut blocked_bursts: Vec<Vec2> = Vec::new();
        let mut player_damage = 0.0f32;
        let mut parry_vent_heat = false;
        let mut parried_nearest_bursts: Vec<(Vec2, f32)> = Vec::new();
        let mut parried_direct_hits: Vec<(u64, f32)> = Vec::new();

        for (_hz_id, ent) in hazard_order {
            let mut entity_ref = self.ecs.entity_mut(ent);
            let Some(mut hz) = entity_ref.get_mut::<EnemyHazard>() else {
                continue;
            };

            let in_pad = pad_zones.iter().any(|(c, r)| c.distance(hz.pos) <= *r);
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
                HazardKind::StaticBolt
                | HazardKind::TransformerArc
                | HazardKind::HiPassDart
                | HazardKind::SteamWave => {
                    let delta = hz.vel * (SIM_DT * h_scale);
                    hz.pos += delta;
                }
            }

            // Solid Cover Obstacles block enemy projectile bolts
            if !hz.parried
                && matches!(
                    hz.kind,
                    HazardKind::StaticBolt | HazardKind::TransformerArc | HazardKind::HiPassDart
                )
                && obstacles
                    .iter()
                    .any(|(o_pos, o_rad)| o_pos.distance(hz.pos) <= *o_rad + hz.radius)
            {
                blocked_bursts.push(hz.pos);
                expired_hazards.push(ent);
                continue;
            }

            let mut impacted_enemy = false;
            if !hz.parried {
                let dist_to_player = hz.pos.distance(player_snapshot.pos);
                let hit_player = match hz.kind {
                    HazardKind::SineRing | HazardKind::SubWave => {
                        (dist_to_player - hz.radius).abs() <= 0.45
                    }
                    HazardKind::StaticBolt
                    | HazardKind::TransformerArc
                    | HazardKind::HiPassDart
                    | HazardKind::SteamWave => dist_to_player <= hz.radius + 0.38,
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
                        if matches!(
                            hz.kind,
                            HazardKind::StaticBolt
                                | HazardKind::TransformerArc
                                | HazardKind::HiPassDart
                                | HazardKind::SteamWave
                        ) {
                            expired_hazards.push(ent);
                        }
                    }
                }
            } else {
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
        for pos in blocked_bursts {
            self.push_visual_event(VisualEvent::ParticleBurst {
                pos,
                color: [184, 196, 217, 255],
                count: 4,
                speed: 2.5,
            });
        }

        if parry_vent_heat {
            cmds.push(AudioCommand::SfxEvent(SfxKind::ParrySuccess));
            let vent_amt = if snare_window { 70.0 } else { 35.0 };
            {
                let mut sim = self.ecs.resource_mut::<SimState>();
                if sim.zone.is_combat_stage() {
                    sim.stage_parries += 1;
                }
            }
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.voice_heat = (p.voice_heat - vent_amt).max(0.0);
                p.overheated_ticks = 0;
                p.crowd_resonance = (p.crowd_resonance + 18.0).min(100.0);
                p.invuln_ticks = 14;
            }
            self.spawn_floating_text(
                player_snapshot.pos + Vec2::new(0.0, 1.2),
                format!("PARRY VENT -{vent_amt:.0} HEAT"),
                [0, 245, 212, 255],
            );
        }

        for (target_id, dmg) in parried_direct_hits {
            let hit = PendingHit {
                attack_sim_id: u64::MAX,
                enemy_id: target_id,
                waveform: Waveform::Noise,
                cutoff_hz: 3200.0,
                release_ms: 30.0,
                damage: dmg,
                poise_damage: 40.0,
                shield_break_mult: 1.8,
                armor_shred: 0.5,
                threshold_power: NOISE_GATE_THRESHOLD + 10.0,
                impulse: Vec2::ZERO,
                accent: true,
            };
            self.apply_damage_to_enemy(&hit, tick, cmds);
        }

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
                let hit = PendingHit {
                    attack_sim_id: u64::MAX,
                    enemy_id: target_id,
                    waveform: Waveform::Noise,
                    cutoff_hz: 3200.0,
                    release_ms: 30.0,
                    damage: burst_dmg,
                    poise_damage: 40.0,
                    shield_break_mult: 1.8,
                    armor_shred: 0.5,
                    threshold_power: NOISE_GATE_THRESHOLD + 10.0,
                    impulse: Vec2::ZERO,
                    accent: true,
                };
                self.apply_damage_to_enemy(&hit, tick, cmds);
            }
        }

        if player_damage > 0.0 {
            cmds.push(AudioCommand::SfxEvent(SfxKind::PlayerHit));
            self.push_visual_event(VisualEvent::CameraShake {
                intensity: 0.30,
                dir: Vec2::X,
            });
            {
                let mut sim = self.ecs.resource_mut::<SimState>();
                if sim.zone.is_combat_stage() {
                    sim.stage_damage_taken += player_damage;
                }
            }
            if let Some(mut p) = self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next() {
                p.hp = (p.hp - player_damage).max(0.0);
                p.invuln_ticks = 30;
                p.hit_flash_ticks = 10;
                p.anim_state = AoiAnimState::HitRecoil;
                p.anim_timer_ticks = 0;
            }
        }
    }

    fn resolve_obstacle_collision(&mut self, mut pos: Vec2, entity_radius: f32) -> Vec2 {
        let mut obstacles: Vec<(u64, Vec2, f32)> = self
            .ecs
            .query::<&ArenaObstacle>()
            .iter(&self.ecs)
            .map(|o| (o.id, o.pos, o.radius))
            .collect();
        obstacles.sort_unstable_by_key(|(id, _, _)| *id);

        for (_, o_pos, o_rad) in obstacles {
            let delta = pos - o_pos;
            let min_dist = o_rad + entity_radius;
            let d2 = delta.length_squared();
            if d2 < min_dist * min_dist {
                let d = d2.sqrt();
                let normal = if d > 1e-4 { delta / d } else { Vec2::X };
                pos = o_pos + normal * min_dist;
            }
        }
        pos
    }

    fn step_pickups(&mut self, cmds: &mut Vec<AudioCommand>) {
        let player_pos = self.player_pos();
        let mut collected: Vec<(u64, Entity, PickupKind, Vec2)> = Vec::new();
        for (ent, id, p) in self
            .ecs
            .query::<(Entity, &SimId, &WorldPickup)>()
            .iter(&self.ecs)
        {
            if p.pos.distance(player_pos) <= 1.15 {
                collected.push((id.0, ent, p.kind, p.pos));
            }
        }
        collected.sort_unstable_by_key(|(id, _, _, _)| *id);

        if collected.is_empty() {
            return;
        }

        let all = PatchCartridge::starter_cartridges();
        for (_, ent, kind, pos) in collected {
            self.ecs.despawn(ent);
            match kind {
                PickupKind::SignalShards(amount) => {
                    {
                        let mut sim = self.ecs.resource_mut::<SimState>();
                        sim.profile.signal_shards =
                            sim.profile.signal_shards.saturating_add(amount);
                        sim.stage_shards_collected =
                            sim.stage_shards_collected.saturating_add(amount);
                    }
                    cmds.push(AudioCommand::SfxEvent(SfxKind::PickupCartridge));
                    self.spawn_floating_text(
                        pos + Vec2::new(0.0, 0.9),
                        format!("+{amount} SHARDS"),
                        [255, 158, 44, 255],
                    );
                }
                PickupKind::BatteryHp(heal) => {
                    if let Some(mut p) =
                        self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next()
                    {
                        p.hp = (p.hp + heal).min(p.max_hp);
                    }
                    cmds.push(AudioCommand::SfxEvent(SfxKind::PickupCartridge));
                    self.spawn_floating_text(
                        pos + Vec2::new(0.0, 0.9),
                        format!("+{heal:.0} HP"),
                        [0, 245, 212, 255],
                    );
                }
                PickupKind::CryoHeatVent => {
                    if let Some(mut p) =
                        self.ecs.query::<&mut Player>().iter_mut(&mut self.ecs).next()
                    {
                        p.voice_heat = 0.0;
                        p.overheated_ticks = 0;
                    }
                    cmds.push(AudioCommand::SfxEvent(SfxKind::ParrySuccess));
                    self.spawn_floating_text(
                        pos + Vec2::new(0.0, 0.9),
                        "CRYO HEAT VENT!",
                        [102, 217, 255, 255],
                    );
                }
                PickupKind::Cartridge(idx) => {
                    if let Some(mut patch) = all.get(idx).cloned() {
                        patch.strip_fx_for_act1();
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
                            if !rack
                                .inventory
                                .iter()
                                .any(|c| c.patch_name == patch.patch_name)
                            {
                                rack.inventory.push(patch.clone());
                            }
                            let target_bank = if idx >= 6 { 2 } else { 1 };
                            rack.banks[target_bank][slot] = patch.clone();
                            if rack.active_bank == target_bank {
                                rack.compiled[slot] = CompiledPatchStats::compile_act1(&patch);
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
        sim.soundcheck_hits
            .retain(|h| tick.saturating_sub(h.tick) <= 240);
    }

    fn step_zone_and_waves(&mut self, input: &SimInput, cmds: &mut Vec<AudioCommand>) {
        let player_hp = self
            .ecs
            .query::<&Player>()
            .iter(&self.ecs)
            .next()
            .map(|p| p.hp)
            .unwrap_or(100.0);
        if player_hp <= 0.0 {
            self.enter_zone(Act1ZoneId::NeukoellnWgStudio);
            cmds.append(&mut self.pending_audio);
            return;
        }

        let (zone, wave, total_waves, portal_pos, portal_open, stage_cleared) = {
            let sim = self.ecs.resource::<SimState>();
            (
                sim.zone,
                sim.wave_index,
                sim.total_waves,
                sim.portal_pos,
                sim.portal_open,
                sim.stage_cleared,
            )
        };

        let combat_enemies_remaining = self
            .ecs
            .query::<&Enemy>()
            .iter(&self.ecs)
            .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
            .count();

        if zone.is_combat_stage() && combat_enemies_remaining == 0 && !stage_cleared {
            if wave < total_waves {
                let next_wave = wave + 1;
                self.ecs.resource_mut::<SimState>().wave_index = next_wave;
                self.spawn_wave_for_zone(zone, next_wave);
                let p_pos = self.player_pos();
                self.spawn_floating_text(
                    p_pos + Vec2::new(0.0, 1.3),
                    format!("WAVE {next_wave}/{total_waves}"),
                    [255, 158, 44, 255],
                );
            } else {
                // Stage cleared! Compute S/A/B/C rank and apply rewards to SaveProfile.
                self.finalize_stage_clear(zone, cmds);
            }
        }

        // Studio interactable dialogue cycling
        if zone == Act1ZoneId::NeukoellnWgStudio && input.interact_pressed {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.dialogue_index = sim.dialogue_index.wrapping_add(1);
        }

        // Portal traversal from Studio -> selected studio_audition_stage (if unlocked, else highest unlocked)
        if portal_open {
            if let Some(p_pos) = portal_pos {
                let player_pos = self.player_pos();
                if player_pos.distance(p_pos) <= 1.35 {
                    let next_zone = match zone {
                        Act1ZoneId::NeukoellnWgStudio => {
                            let sim = self.ecs.resource::<SimState>();
                            if sim.studio_audition_stage.is_combat_stage()
                                && sim.is_stage_unlocked(sim.studio_audition_stage)
                            {
                                Some(sim.studio_audition_stage)
                            } else {
                                let hi = sim.profile.highest_unlocked_stage;
                                Act1ZoneId::ALL_STAGES
                                    .get((hi as usize).saturating_sub(1))
                                    .copied()
                                    .or(Some(Act1ZoneId::Stage1SpaetiRain))
                            }
                        }
                        _ => zone.next_stage(),
                    };
                    if let Some(nz) = next_zone {
                        self.enter_zone(nz);
                        cmds.append(&mut self.pending_audio);
                    }
                }
            }
        }
    }

    fn finalize_stage_clear(&mut self, zone: Act1ZoneId, cmds: &mut Vec<AudioCommand>) {
        let summary = {
            let mut sim = self.ecs.resource_mut::<SimState>();
            sim.stage_cleared = true;
            if sim.portal_pos.is_some() {
                sim.portal_open = true;
            }

            let clear_time_secs = sim.zone_ticks as f32 * SIM_DT;
            let beat_accuracy_pct = if sim.stage_total_shots > 0 {
                (sim.stage_on_beat_shots as f32 / sim.stage_total_shots as f32) * 100.0
            } else {
                100.0
            };
            let parries = sim.stage_parries;
            let damage_taken = sim.stage_damage_taken;

            let par_secs = match zone {
                Act1ZoneId::Stage4BoilerMidBoss
                | Act1ZoneId::Stage7SwitchyardGauntlet
                | Act1ZoneId::Stage8SubstationBoss
                | Act1ZoneId::BSideKottiUnderground => 120.0,
                _ => 90.0,
            };
            let time_score = (35.0 * (par_secs / clear_time_secs.max(15.0)).clamp(0.3, 1.0)).min(35.0);
            let beat_score = (beat_accuracy_pct * 0.35).clamp(0.0, 35.0);
            let dmg_score = (30.0 - damage_taken * 0.25).clamp(0.0, 30.0);
            let parry_bonus = (parries * 3).min(15) as f32;
            let total_score = time_score + beat_score + dmg_score + parry_bonus;

            let rank = if total_score >= 85.0 {
                StageRank::S
            } else if total_score >= 70.0 {
                StageRank::A
            } else if total_score >= 50.0 {
                StageRank::B
            } else {
                StageRank::C
            };

            let record = StageRankRecord {
                rank,
                best_time_secs: clear_time_secs,
                beat_accuracy_pct,
                parries,
                damage_taken,
            };
            let reward_shards = zone.stage_unlock_reward().shards;
            let announcements = sim.profile.apply_stage_clear(zone, record);
            let beat = sim.profile.beat.clone();
            let drums = sim.profile.unlocked_drums.clone();
            sim.beat_engine.sync_mix_metrics(&beat, &drums);

            let summary = StageClearSummary {
                zone,
                rank,
                clear_time_secs,
                beat_accuracy_pct,
                parries,
                damage_taken,
                shards_earned: reward_shards + sim.stage_shards_collected,
                unlock_announcements: announcements,
            };
            sim.stage_clear_summary = Some(summary.clone());
            summary
        };

        cmds.push(AudioCommand::SfxEvent(SfxKind::ZoneClear));
        cmds.push(AudioCommand::SfxEvent(SfxKind::RankFanfare));
        let p_pos = self.player_pos();
        self.spawn_floating_text(
            p_pos + Vec2::new(0.0, 1.4),
            format!("STAGE CLEAR — RANK {}", summary.rank.label()),
            [0, 245, 212, 255],
        );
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
                tethered_shielded: e.tethered_shielded,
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

    fn collect_obstacles_snapshot(&mut self) -> Vec<ArenaObstacle> {
        self.ecs
            .query::<&ArenaObstacle>()
            .iter(&self.ecs)
            .copied()
            .collect()
    }

    fn collect_pylons_snapshot(&mut self) -> Vec<VoltagePylon> {
        self.ecs
            .query::<&VoltagePylon>()
            .iter(&self.ecs)
            .copied()
            .collect()
    }

    fn collect_crates_snapshot(&mut self) -> Vec<SupplyCrate> {
        self.ecs
            .query::<&SupplyCrate>()
            .iter(&self.ecs)
            .copied()
            .collect()
    }

    fn collect_pickups_snapshot(&mut self) -> Vec<PickupSnapshot> {
        self.ecs
            .query::<(&SimId, &WorldPickup)>()
            .iter(&self.ecs)
            .map(|(id, p)| PickupSnapshot {
                id: id.0,
                pos: p.pos,
                kind: p.kind,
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
        Act1ZoneId::Stage8SubstationBoss | Act1ZoneId::BSideKottiUnderground => 1.0,
        Act1ZoneId::Stage4BoilerMidBoss | Act1ZoneId::Stage7SwitchyardGauntlet => 0.90,
        Act1ZoneId::Stage5UBahnTunnel | Act1ZoneId::Stage6RelayPerimeter => 0.80,
        Act1ZoneId::Stage2BackAlley | Act1ZoneId::Stage3AltbauHinterhof => 0.70,
        Act1ZoneId::Stage1SpaetiRain => 0.60,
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
