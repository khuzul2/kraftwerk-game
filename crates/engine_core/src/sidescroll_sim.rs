//! 120 Hz deterministic 2.5D side-scrolling *Gris*-fluid traversal, Beat/Pad/Spectrum
//! world mechanics, swept AABB collision with anti-crush, and side-scroll enemy behaviors.

use bevy_ecs::prelude::*;
use game_data::{
    AoiAnimState, AoiExpression, BeatPlatformKind, BeatPlatformSpec, BeatSubdiv, DrumInstrument,
    EnemyBehaviorSpec, EnemyKind, LadderSpec, LevelDefinition, PadZoneKind, PadZoneSpec,
    ParallaxTheme, PlatformKind, PlatformSpec, SlotType, SpectrumBandTarget, SpectrumGateSpec,
    StagePerspective, VistaZoneSpec, Waveform, WaveformKind,
};
use glam::Vec2;

use crate::audio_cmd::{AudioCommand, SfxKind};
use crate::clock::SIM_DT;
use crate::world::{
    slot_to_channel, ActiveAttack, BeatPlatformSnapshot, Enemy, GameWorld, PadField,
    PadZoneSnapshot, PendingHit, PlatformSnapshot, Player, RackState, SideScrollSnapshot, SimId,
    SimInput, SimState, SpectralMixState, SpectrumGateSnapshot, VisualEvent, BASE_POLYPHONY_BUDGET,
    HALF_TIME_DURATION_SECS, NOISE_GATE_THRESHOLD,
};

pub const PLAYER_HALF_W: f32 = 0.34;
pub const PLAYER_HEIGHT: f32 = 1.75;
const MAX_RUN_SPEED: f32 = 8.0;
const RUN_ACCEL_SECS: f32 = 0.060;
const RUN_DECEL_SECS: f32 = 0.110;
const JUMP_VEL: f32 = 13.8;
const DOUBLE_JUMP_VEL: f32 = 13.0;
const COYOTE_MAX_TICKS: u16 = 10;
const JUMP_BUFFER_MAX_TICKS: u16 = 12;
const LEDGE_VAULT_TICKS: u16 = 19;
const LEDGE_REGRAB_COOLDOWN_TICKS: u16 = 14;
const DASH_ACTIVE_TICKS: u16 = 22;
const DASH_SPEED: f32 = 15.5;
const DASH_EXIT_CARRY: f32 = 0.70;
const LADDER_SPEED: f32 = 5.2;
const WALL_SLIDE_MAX_FALL: f32 = -2.4;
const BASS_SLAM_VEL: f32 = -18.5;
const HIGH_CUTOFF_PAD_HZ: f32 = 1400.0;
const SUBSTEP_MAX_DISP: f32 = 0.22;
const SAW_REFLECT_WINDOW_TICKS: u16 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SolidPlatformId {
    Platform(usize),
    BeatPlatform(usize),
    PadZone(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LedgeHangState {
    pub anchor_x: f32,
    pub top_y: f32,
    pub facing: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LedgeVaultState {
    pub start_pos: Vec2,
    pub target_pos: Vec2,
    pub ticks_elapsed: u16,
    pub total_ticks: u16,
    pub facing: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct LivePlatform {
    pub spec: PlatformSpec,
    pub current_rect: game_data::WorldRect,
    pub prev_rect: game_data::WorldRect,
    pub broken: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct LiveBeatPlatform {
    pub spec: BeatPlatformSpec,
    pub current_rect: game_data::WorldRect,
    pub prev_rect: game_data::WorldRect,
    pub active: bool,
    pub was_solid: bool,
    pub frozen_by_mute: bool,
    pub piston_offset_y: f32,
    pub clank_polarity: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct LivePadZone {
    pub spec: PadZoneSpec,
    pub active: bool,
    pub was_solid: bool,
    pub tail_alpha: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct LiveSpectrumGate {
    pub spec: SpectrumGateSpec,
    pub sustain_accum: f32,
    pub breach_progress: f32,
    pub is_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandingPlatform {
    Platform(usize),
    BeatPlatform(usize),
}

/// Complete deterministic 2.5D side-scrolling ECS state.
#[derive(Resource, Debug, Clone)]
pub(crate) struct SideScrollState {
    pub enabled: bool,
    pub perspective: StagePerspective,
    pub parallax_theme: ParallaxTheme,
    pub gravity: f32,
    pub camera_bounds: Option<game_data::WorldRect>,
    pub vista_zoom_target: f32,
    pub grounded: bool,
    pub facing: f32,
    pub coyote_ticks: u16,
    pub jump_buffer_ticks: u16,
    pub jump_cut_applied: bool,
    pub double_jump_ready: bool,
    pub air_dash_ready: bool,
    pub on_ladder: Option<usize>,
    pub wall_slide_dir: i8,
    pub ledge_hang: Option<LedgeHangState>,
    pub ledge_vault: Option<LedgeVaultState>,
    pub ledge_regrab_cooldown_ticks: u16,
    pub ladder_regrab_cooldown_ticks: u16,
    pub suppress_jump_cut_while_rising: bool,
    pub bass_guard_active: bool,
    pub bass_guard_ticks: u16,
    pub bass_guard_waveform: WaveformKind,
    pub prev_bass_guard_held: bool,
    pub prev_climb_down: bool,
    pub bass_slam_active: bool,
    pub on_beat_jump_flash: f32,
    pub off_beat_jump_flash: f32,
    pub the_drop_flash: f32,
    pub min_platform_y: f32,
    pub playable_x_bounds: Option<(f32, f32)>,
    pub last_safe_pos: Vec2,
    pub standing_on: Option<StandingPlatform>,
    pub ignored_solid_ids: Vec<SolidPlatformId>,
    pub platforms: Vec<LivePlatform>,
    pub ladders: Vec<LadderSpec>,
    pub beat_platforms: Vec<LiveBeatPlatform>,
    pub pad_zones: Vec<LivePadZone>,
    pub spectrum_gates: Vec<LiveSpectrumGate>,
    pub vista_zones: Vec<VistaZoneSpec>,
    pub triggered_waves: Vec<bool>,
}

impl Default for SideScrollState {
    fn default() -> Self {
        Self {
            enabled: false,
            perspective: StagePerspective::Isometric2To1,
            parallax_theme: ParallaxTheme::NeukoellnRain,
            gravity: 34.0,
            camera_bounds: None,
            vista_zoom_target: 1.0,
            grounded: false,
            facing: 1.0,
            coyote_ticks: 0,
            jump_buffer_ticks: 0,
            jump_cut_applied: false,
            double_jump_ready: true,
            air_dash_ready: true,
            on_ladder: None,
            wall_slide_dir: 0,
            ledge_hang: None,
            ledge_vault: None,
            ledge_regrab_cooldown_ticks: 0,
            ladder_regrab_cooldown_ticks: 0,
            suppress_jump_cut_while_rising: false,
            bass_guard_active: false,
            bass_guard_ticks: 0,
            bass_guard_waveform: WaveformKind::Sine,
            prev_bass_guard_held: false,
            prev_climb_down: false,
            bass_slam_active: false,
            on_beat_jump_flash: 0.0,
            off_beat_jump_flash: 0.0,
            the_drop_flash: 0.0,
            min_platform_y: -2.0,
            playable_x_bounds: None,
            last_safe_pos: Vec2::ZERO,
            standing_on: None,
            ignored_solid_ids: Vec::new(),
            platforms: Vec::new(),
            ladders: Vec::new(),
            beat_platforms: Vec::new(),
            pad_zones: Vec::new(),
            spectrum_gates: Vec::new(),
            vista_zones: Vec::new(),
            triggered_waves: Vec::new(),
        }
    }
}

impl SideScrollState {
    /// Builds a fresh `SideScrollState` from an optional [`LevelDefinition`].
    pub fn from_level(level: Option<&LevelDefinition>, initial_channel_mask: u8) -> Self {
        let Some(lvl) = level else {
            return Self::default();
        };
        if lvl.perspective != StagePerspective::SideScroll25D {
            return Self::default();
        }

        let pad_on = ((initial_channel_mask >> 2) & 1) != 0;
        let beat_on = ((initial_channel_mask >> 3) & 1) != 0;

        let platforms = lvl
            .platforms
            .iter()
            .copied()
            .map(|spec| LivePlatform {
                spec,
                current_rect: spec.rect,
                prev_rect: spec.rect,
                broken: false,
            })
            .collect();

        let beat_platforms = lvl
            .beat_platforms
            .iter()
            .copied()
            .map(|spec| {
                let active = match spec.kind {
                    BeatPlatformKind::ClankAlternatingA => true,
                    BeatPlatformKind::ClankAlternatingB => false,
                    BeatPlatformKind::KickPiston => true,
                    BeatPlatformKind::Phasing => (spec.active_beats_mask & 1) != 0,
                };
                LiveBeatPlatform {
                    spec,
                    current_rect: spec.rect,
                    prev_rect: spec.rect,
                    active,
                    was_solid: active,
                    frozen_by_mute: !beat_on,
                    piston_offset_y: 0.0,
                    clank_polarity: true,
                }
            })
            .collect();

        let pad_zones = lvl
            .pad_zones
            .iter()
            .copied()
            .map(|spec| {
                let is_solid_bridge = matches!(
                    spec.kind,
                    PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep
                ) && pad_on;
                LivePadZone {
                    spec,
                    active: pad_on,
                    was_solid: is_solid_bridge,
                    tail_alpha: if pad_on { 1.0 } else { 0.14 },
                }
            })
            .collect();

        let spectrum_gates = lvl
            .spectrum_gates
            .iter()
            .cloned()
            .map(|spec| LiveSpectrumGate {
                spec,
                sustain_accum: 0.0,
                breach_progress: 0.0,
                is_open: false,
            })
            .collect();

        let triggered_waves = lvl
            .waves
            .iter()
            .enumerate()
            .map(|(idx, w)| idx == 0 && w.trigger_bounds.is_none())
            .collect();

        let min_platform_y = lvl
            .platforms
            .iter()
            .map(|p| p.rect.min[1].min(p.rect.min[1] + p.end_offset[1]))
            .chain(lvl.beat_platforms.iter().map(|bp| bp.rect.min[1]))
            .reduce(f32::min)
            .unwrap_or_else(|| lvl.camera_bounds.map(|cb| cb.min[1]).unwrap_or(-2.0));

        let mut x_bounds: Option<(f32, f32)> = None;
        let mut expand_x = |min_x: f32, max_x: f32| {
            x_bounds = Some(match x_bounds {
                Some((lo, hi)) => (lo.min(min_x), hi.max(max_x)),
                None => (min_x, max_x),
            });
        };
        for p in &lvl.platforms {
            let min_x = p.rect.min[0].min(p.rect.min[0] + p.end_offset[0]);
            let max_x = p.rect.max[0].max(p.rect.max[0] + p.end_offset[0]);
            expand_x(min_x, max_x);
        }
        for bp in &lvl.beat_platforms {
            expand_x(bp.rect.min[0], bp.rect.max[0]);
        }
        for pz in &lvl.pad_zones {
            if matches!(pz.kind, PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep) {
                expand_x(pz.rect.min[0], pz.rect.max[0]);
            }
        }
        let playable_x_bounds = x_bounds.map(|(mut lo, mut hi)| {
            lo = lo.min(lvl.entry_point[0] - 0.45);
            hi = hi.max(lvl.entry_point[0] + 0.45);
            if let Some(exit) = lvl.exit_point {
                lo = lo.min(exit[0] - 0.45);
                hi = hi.max(exit[0] + 0.45);
            }
            (lo, hi)
        });

        Self {
            enabled: true,
            perspective: lvl.perspective,
            parallax_theme: lvl.parallax_theme,
            gravity: if lvl.gravity.is_finite() && lvl.gravity > 0.5 {
                lvl.gravity
            } else {
                34.0
            },
            camera_bounds: lvl.camera_bounds,
            vista_zoom_target: 1.0,
            grounded: false,
            facing: 1.0,
            coyote_ticks: 0,
            jump_buffer_ticks: 0,
            jump_cut_applied: false,
            double_jump_ready: true,
            air_dash_ready: true,
            on_ladder: None,
            wall_slide_dir: 0,
            ledge_hang: None,
            ledge_vault: None,
            ledge_regrab_cooldown_ticks: 0,
            ladder_regrab_cooldown_ticks: 0,
            suppress_jump_cut_while_rising: false,
            bass_guard_active: false,
            bass_guard_ticks: 0,
            bass_guard_waveform: WaveformKind::Sine,
            prev_bass_guard_held: false,
            prev_climb_down: false,
            bass_slam_active: false,
            on_beat_jump_flash: 0.0,
            off_beat_jump_flash: 0.0,
            the_drop_flash: 0.0,
            min_platform_y,
            playable_x_bounds,
            last_safe_pos: Vec2::from_array(lvl.entry_point),
            standing_on: None,
            ignored_solid_ids: Vec::new(),
            platforms,
            ladders: lvl.ladders.clone(),
            beat_platforms,
            pad_zones,
            spectrum_gates,
            vista_zones: lvl.vista_zones.clone(),
            triggered_waves,
        }
    }
}

/// Builds the immutable `SideScrollSnapshot` for `RenderSnapshot` when active.
pub(crate) fn build_snapshot(ecs: &World) -> Option<SideScrollSnapshot> {
    let ss = ecs.resource::<SideScrollState>();
    if !ss.enabled {
        return None;
    }

    let platforms = ss
        .platforms
        .iter()
        .map(|p| PlatformSnapshot {
            rect: p.current_rect,
            kind: p.spec.kind,
            depth_z: p.spec.depth_z,
            broken: p.broken,
        })
        .collect();

    let beat_platforms = ss
        .beat_platforms
        .iter()
        .map(|bp| BeatPlatformSnapshot {
            rect: bp.current_rect,
            kind: bp.spec.kind,
            active: bp.active,
            frozen_by_mute: bp.frozen_by_mute,
            piston_offset_y: bp.piston_offset_y,
            one_way: bp.spec.one_way,
        })
        .collect();

    let pad_zones = ss
        .pad_zones
        .iter()
        .map(|pz| PadZoneSnapshot {
            rect: pz.spec.rect,
            kind: pz.spec.kind,
            active: pz.active,
            tail_alpha: pz.tail_alpha,
        })
        .collect();

    let spectrum_gates = ss
        .spectrum_gates
        .iter()
        .map(|sg| SpectrumGateSnapshot {
            rect: sg.spec.rect,
            target_band: sg.spec.target_band,
            min_threshold: sg.spec.min_threshold,
            max_threshold: sg.spec.max_threshold,
            breach_progress: sg.breach_progress,
            is_open: sg.is_open,
            label: sg.spec.label.clone(),
        })
        .collect();

    Some(SideScrollSnapshot {
        perspective: ss.perspective,
        parallax_theme: ss.parallax_theme,
        camera_bounds: ss.camera_bounds,
        vista_zoom_target: ss.vista_zoom_target,
        player_grounded: ss.grounded,
        player_facing: ss.facing,
        player_on_ladder: ss.on_ladder.is_some(),
        player_ledge_hanging: ss.ledge_hang.is_some(),
        double_jump_ready: ss.double_jump_ready,
        on_beat_jump_flash: ss.on_beat_jump_flash,
        off_beat_jump_flash: ss.off_beat_jump_flash,
        bass_guard_active: ss.bass_guard_active,
        bass_guard_waveform: ss.bass_guard_waveform,
        the_drop_flash: ss.the_drop_flash,
        platforms,
        ladders: ss.ladders.clone(),
        beat_platforms,
        pad_zones,
        spectrum_gates,
    })
}

#[derive(Debug, Clone, Copy)]
struct SolidRectEntry {
    id: Option<SolidPlatformId>,
    rect: game_data::WorldRect,
    one_way: bool,
    is_solid_block: bool,
}

#[inline]
fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        target
    } else {
        current + (target - current).signum() * max_delta
    }
}

#[inline]
fn player_aabb(pos: Vec2) -> game_data::WorldRect {
    game_data::WorldRect::new(
        [pos.x - PLAYER_HALF_W, pos.y],
        [pos.x + PLAYER_HALF_W, pos.y + PLAYER_HEIGHT],
    )
}

#[inline]
fn rect_overlaps_aabb(a: &game_data::WorldRect, b: &game_data::WorldRect) -> bool {
    a.min[0] < b.max[0] && a.max[0] > b.min[0] && a.min[1] < b.max[1] && a.max[1] > b.min[1]
}

#[inline]
fn pad_cutoff_hz(rack: &RackState) -> f32 {
    rack.compiled[2].cutoff_hz
}

fn register_ladder_detach_ignored_solids(
    ss: &mut SideScrollState,
    player_pos: Vec2,
    lad_y_max: f32,
) {
    let body = player_aabb(player_pos);
    for (idx, plat) in ss.platforms.iter().enumerate() {
        if !plat.broken
            && plat.spec.kind == PlatformKind::SolidBlock
            && plat.current_rect.max[1] <= lad_y_max + 0.05
            && rect_overlaps_aabb(&body, &plat.current_rect)
        {
            let id = SolidPlatformId::Platform(idx);
            if !ss.ignored_solid_ids.contains(&id) {
                ss.ignored_solid_ids.push(id);
            }
        }
    }
}

/// Advances MovingRail, BeatPlatforms, PadZones, SpectrumGates, VistaZones, and Crash air-dash refresh.
pub(crate) fn step_beat_and_world_mechanics(world: &mut GameWorld) {
    let just_crossed_16th = world.clock.just_crossed_sixteenth;
    let beat_in_bar = world.clock.beat_in_bar();
    let sixteenth_index = world.clock.sixteenth_index;
    let bpm = world.clock.bpm.max(40.0);
    let zone_ticks = world.ecs.resource::<SimState>().zone_ticks;

    let (
        spectrum,
        beat_mods,
        beat_pattern,
        unlocked_drums,
        pad_cutoff,
        bass_waveform,
    ) = {
        let sim = world.ecs.resource::<SimState>();
        let rack = world.ecs.resource::<RackState>();
        (
            sim.spectrum,
            sim.beat_engine.modifiers.clone(),
            sim.profile.beat.clone(),
            sim.profile.unlocked_drums.clone(),
            pad_cutoff_hz(rack),
            rack.compiled[0].primary_waveform.kind(),
        )
    };

    let player_pos = world
        .ecs
        .query::<&Player>()
        .iter(&world.ecs)
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::ZERO);

    let mut ss = world.ecs.resource::<SideScrollState>().clone();
    if !ss.enabled {
        return;
    }

    ss.bass_guard_waveform = bass_waveform;
    ss.on_beat_jump_flash = (ss.on_beat_jump_flash - SIM_DT * 1.4).max(0.0);
    ss.off_beat_jump_flash = (ss.off_beat_jump_flash - SIM_DT * 1.6).max(0.0);
    if spectrum.drop_burst_timer > 0.0 {
        ss.the_drop_flash = (spectrum.drop_burst_timer / 2.0).clamp(0.0, 1.0);
    } else {
        ss.the_drop_flash = (ss.the_drop_flash - SIM_DT * 1.8).max(0.0);
    }

    // Crash Cymbal refreshes air-dash!
    if just_crossed_16th
        && beat_mods.last_fired_drums[DrumInstrument::CrashCymbal.index()]
    {
        ss.air_dash_ready = true;
    }

    // 1. MovingRail platforms
    let time_secs = zone_ticks as f32 * SIM_DT;
    let bar_secs = (4.0 * 60.0) / bpm;
    for plat in &mut ss.platforms {
        plat.prev_rect = plat.current_rect;
        if plat.spec.kind == PlatformKind::MovingRail && !plat.broken {
            let cycle_secs = (f32::from(plat.spec.cycle_bars.max(1)) * bar_secs).max(0.5);
            let phase = (time_secs / cycle_secs) * std::f32::consts::TAU;
            let t = 0.5 - 0.5 * phase.cos();
            let dx = plat.spec.end_offset[0] * t;
            let dy = plat.spec.end_offset[1] * t;
            plat.current_rect = game_data::WorldRect::new(
                [plat.spec.rect.min[0] + dx, plat.spec.rect.min[1] + dy],
                [plat.spec.rect.max[0] + dx, plat.spec.rect.max[1] + dy],
            );
        }
    }

    // 2. Beat Platforms (KickPiston / ClankAlternatingA & B / Phasing)
    let beat_on = spectrum.channel_active[3] && spectrum.fuse_mute_timer <= 0.0;
    let clank_has_hits = unlocked_drums.contains(&DrumInstrument::MetallicClank)
        && beat_pattern.is_lane_audible(DrumInstrument::MetallicClank)
        && beat_pattern.lanes[DrumInstrument::MetallicClank.index()].count_ones() > 0;
    let snare_or_clap_has_hits = (beat_pattern.is_lane_audible(DrumInstrument::Snare)
        && beat_pattern.lanes[DrumInstrument::Snare.index()].count_ones() > 0)
        || (unlocked_drums.contains(&DrumInstrument::Clap909)
            && beat_pattern.is_lane_audible(DrumInstrument::Clap909)
            && beat_pattern.lanes[DrumInstrument::Clap909.index()].count_ones() > 0);
    let flip_clank = if just_crossed_16th && beat_on {
        if clank_has_hits {
            beat_mods.last_fired_drums[DrumInstrument::MetallicClank.index()]
        } else if snare_or_clap_has_hits {
            beat_mods.last_fired_drums[DrumInstrument::Snare.index()]
                || beat_mods.last_fired_drums[DrumInstrument::Clap909.index()]
        } else {
            sixteenth_index.is_multiple_of(8)
        }
    } else {
        false
    };

    for bp in &mut ss.beat_platforms {
        bp.prev_rect = bp.current_rect;
        bp.was_solid = bp.active;
        bp.frozen_by_mute = !beat_on;
        if bp.frozen_by_mute {
            // Freeze in place whenever Channel 4 (Beat) is muted!
            continue;
        }

        match bp.spec.kind {
            BeatPlatformKind::ClankAlternatingA => {
                if flip_clank {
                    bp.clank_polarity = !bp.clank_polarity;
                }
                bp.active = bp.clank_polarity;
            }
            BeatPlatformKind::ClankAlternatingB => {
                if flip_clank {
                    bp.clank_polarity = !bp.clank_polarity;
                }
                bp.active = !bp.clank_polarity;
            }
            BeatPlatformKind::Phasing => {
                let step = match bp.spec.subdivision {
                    BeatSubdiv::Quarter => beat_in_bar % 4,
                    BeatSubdiv::Eighth => ((sixteenth_index / 2) % 4) as u8,
                };
                bp.active = ((bp.spec.active_beats_mask >> step) & 1) == 1;
            }
            BeatPlatformKind::KickPiston => {
                bp.active = true;
                let kick_fired = beat_mods.kick_window_ticks > 0
                    || beat_mods.last_fired_drums[DrumInstrument::Kick.index()];
                let target_lift = if kick_fired {
                    bp.spec.piston_lift
                } else {
                    0.0
                };
                let speed = if target_lift > bp.piston_offset_y {
                    14.0
                } else {
                    5.0
                };
                bp.piston_offset_y = move_toward(bp.piston_offset_y, target_lift, speed * SIM_DT);
                bp.current_rect = game_data::WorldRect::new(
                    [bp.spec.rect.min[0], bp.spec.rect.min[1] + bp.piston_offset_y],
                    [bp.spec.rect.max[0], bp.spec.rect.max[1] + bp.piston_offset_y],
                );
            }
        }
    }

    // 3. Pad Zones (HarmonicBridge Tail-Walk / ThermalUpdraft / SkyStep / LowGravityAura)
    let pad_on = spectrum.channel_active[2] && spectrum.fuse_mute_timer <= 0.0;
    let tail_on = spectrum.pad_release_tail_secs > 0.0;
    for pz in &mut ss.pad_zones {
        pz.was_solid = pz.active
            && matches!(
                pz.spec.kind,
                PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep
            );
        match pz.spec.kind {
            PadZoneKind::HarmonicBridge => {
                pz.active = pad_on || tail_on;
                pz.tail_alpha = if pad_on {
                    1.0
                } else if tail_on {
                    (spectrum.pad_release_tail_secs / 2.5).clamp(0.22, 0.95)
                } else {
                    0.14
                };
            }
            PadZoneKind::SkyStep => {
                let cutoff_ok = pad_cutoff >= pz.spec.min_cutoff_hz;
                pz.active = pad_on && cutoff_ok;
                pz.tail_alpha = if pz.active { 1.0 } else { 0.14 };
            }
            PadZoneKind::ThermalUpdraft => {
                pz.active = pad_on;
                pz.tail_alpha = if pad_on { 1.0 } else { 0.16 };
            }
            PadZoneKind::LowGravityAura => {
                pz.active = pad_on || tail_on;
                pz.tail_alpha = if pad_on {
                    1.0
                } else if tail_on {
                    (spectrum.pad_release_tail_secs / 2.5).clamp(0.2, 0.9)
                } else {
                    0.14
                };
            }
        }
    }

    // 4. Spectrum Gates
    for gate in &mut ss.spectrum_gates {
        if gate.is_open && gate.spec.stay_open_once_breached {
            gate.breach_progress = 1.0;
            continue;
        }
        let matches = match gate.spec.target_band {
            SpectrumBandTarget::Low => {
                spectrum.low >= gate.spec.min_threshold
                    && gate.spec.max_threshold.is_none_or(|m| spectrum.low <= m)
            }
            SpectrumBandTarget::Mid => {
                spectrum.mid >= gate.spec.min_threshold
                    && gate.spec.max_threshold.is_none_or(|m| spectrum.mid <= m)
            }
            SpectrumBandTarget::High => {
                spectrum.high >= gate.spec.min_threshold
                    && gate.spec.max_threshold.is_none_or(|m| spectrum.high <= m)
            }
            SpectrumBandTarget::TotalEnergy => {
                spectrum.total_energy >= gate.spec.min_threshold
                    && gate
                        .spec
                        .max_threshold
                        .is_none_or(|m| spectrum.total_energy <= m)
            }
            SpectrumBandTarget::MasteredFlow => spectrum.mix_state == SpectralMixState::MasteredFlow,
        };
        if matches {
            if gate.spec.sustain_secs <= 0.0 {
                gate.sustain_accum = 1.0;
                gate.breach_progress = 1.0;
                gate.is_open = true;
            } else {
                gate.sustain_accum = (gate.sustain_accum + SIM_DT).min(gate.spec.sustain_secs);
                gate.breach_progress =
                    (gate.sustain_accum / gate.spec.sustain_secs).clamp(0.0, 1.0);
                if gate.sustain_accum >= gate.spec.sustain_secs {
                    gate.is_open = true;
                }
            }
        } else {
            gate.sustain_accum = (gate.sustain_accum - SIM_DT * 1.5).max(0.0);
            if !gate.spec.stay_open_once_breached {
                gate.is_open = false;
            }
            gate.breach_progress = if gate.is_open {
                1.0
            } else if gate.spec.sustain_secs > 0.0 {
                (gate.sustain_accum / gate.spec.sustain_secs).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    // 5. Vista Zones
    let body_center = player_pos + Vec2::new(0.0, PLAYER_HEIGHT * 0.5);
    ss.vista_zoom_target = ss
        .vista_zones
        .iter()
        .find(|vz| vz.trigger_rect.contains_point(body_center))
        .map(|vz| vz.zoom_scale)
        .unwrap_or(1.0);

    // 6. Anti-Crush registration for BeatPlatforms / MovingRails / KickPistons / HarmonicBridges / SkySteps
    //    that became solid or swept into Aoi's body AABB while she is not standing on them.
    let body = player_aabb(player_pos);
    for (idx, plat) in ss.platforms.iter().enumerate() {
        if plat.spec.kind == PlatformKind::MovingRail
            && !plat.broken
            && ss.standing_on != Some(StandingPlatform::Platform(idx))
            && !rect_overlaps_aabb(&body, &plat.prev_rect)
            && rect_overlaps_aabb(&body, &plat.current_rect)
            && player_pos.y < plat.current_rect.max[1] - 0.05
        {
            let id = SolidPlatformId::Platform(idx);
            if !ss.ignored_solid_ids.contains(&id) {
                ss.ignored_solid_ids.push(id);
            }
        }
    }
    for (idx, bp) in ss.beat_platforms.iter().enumerate() {
        let toggled_solid = !bp.was_solid
            && bp.active
            && !bp.spec.one_way
            && rect_overlaps_aabb(&body, &bp.current_rect);
        let piston_swept_into_body = bp.spec.kind == BeatPlatformKind::KickPiston
            && bp.active
            && !bp.spec.one_way
            && ss.standing_on != Some(StandingPlatform::BeatPlatform(idx))
            && !rect_overlaps_aabb(&body, &bp.prev_rect)
            && rect_overlaps_aabb(&body, &bp.current_rect)
            && player_pos.y < bp.current_rect.max[1] - 0.05;
        if toggled_solid || piston_swept_into_body {
            let id = SolidPlatformId::BeatPlatform(idx);
            if !ss.ignored_solid_ids.contains(&id) {
                ss.ignored_solid_ids.push(id);
            }
        }
    }
    for (idx, pz) in ss.pad_zones.iter().enumerate() {
        let is_solid = pz.active
            && matches!(
                pz.spec.kind,
                PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep
            );
        if !pz.was_solid && is_solid && rect_overlaps_aabb(&body, &pz.spec.rect) {
            let id = SolidPlatformId::PadZone(idx);
            if !ss.ignored_solid_ids.contains(&id) {
                ss.ignored_solid_ids.push(id);
            }
        }
    }
    // Retain ignored IDs only until Aoi clears above top_y or exits bounds
    ss.ignored_solid_ids.retain(|id| {
        let (still_solid, rect) = match *id {
            SolidPlatformId::BeatPlatform(idx) => ss
                .beat_platforms
                .get(idx)
                .map(|bp| (bp.active, bp.current_rect))
                .unwrap_or((false, game_data::WorldRect::default())),
            SolidPlatformId::PadZone(idx) => ss
                .pad_zones
                .get(idx)
                .map(|pz| {
                    (
                        pz.active
                            && matches!(
                                pz.spec.kind,
                                PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep
                            ),
                        pz.spec.rect,
                    )
                })
                .unwrap_or((false, game_data::WorldRect::default())),
            SolidPlatformId::Platform(idx) => ss
                .platforms
                .get(idx)
                .map(|p| (!p.broken, p.current_rect))
                .unwrap_or((false, game_data::WorldRect::default())),
        };
        still_solid && player_pos.y < rect.max[1] - 0.02 && rect_overlaps_aabb(&body, &rect)
    });

    *world.ecs.resource_mut::<SideScrollState>() = ss;
}

fn collect_solid_rects(ss: &SideScrollState) -> Vec<SolidRectEntry> {
    let mut out = Vec::with_capacity(
        ss.platforms.len()
            + ss.beat_platforms.len()
            + ss.pad_zones.len()
            + ss.spectrum_gates.len(),
    );
    for (idx, p) in ss.platforms.iter().enumerate() {
        if p.broken {
            continue;
        }
        out.push(SolidRectEntry {
            id: Some(SolidPlatformId::Platform(idx)),
            rect: p.current_rect,
            one_way: p.spec.kind == PlatformKind::OneWayLedge,
            is_solid_block: p.spec.kind == PlatformKind::SolidBlock,
        });
    }
    for (idx, bp) in ss.beat_platforms.iter().enumerate() {
        if !bp.active {
            continue;
        }
        out.push(SolidRectEntry {
            id: Some(SolidPlatformId::BeatPlatform(idx)),
            rect: bp.current_rect,
            one_way: bp.spec.one_way,
            is_solid_block: !bp.spec.one_way,
        });
    }
    for (idx, pz) in ss.pad_zones.iter().enumerate() {
        if !pz.active
            || !matches!(
                pz.spec.kind,
                PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep
            )
        {
            continue;
        }
        out.push(SolidRectEntry {
            id: Some(SolidPlatformId::PadZone(idx)),
            rect: pz.spec.rect,
            one_way: false,
            is_solid_block: false,
        });
    }
    for sg in &ss.spectrum_gates {
        if sg.is_open {
            continue;
        }
        out.push(SolidRectEntry {
            id: None,
            rect: sg.spec.rect,
            one_way: false,
            is_solid_block: false,
        });
    }
    out
}

fn is_on_beat_double_jump(world: &GameWorld) -> bool {
    let sim = world.ecs.resource::<SimState>();
    let assist_bonus = if sim.settings.rhythm_assist { 0.08 } else { 0.0 };
    let tol = sim.profile.upgrades.beat_window_bonus() + assist_bonus;
    let phase_shift =
        -(sim.settings.rhythm_offset_ms as f64 / 1000.0) * (world.clock.bpm as f64 / 60.0);
    let beat_phase = (world.clock.beat_phase + phase_shift).rem_euclid(1.0) as f32;
    let dist_to_beat = beat_phase.min(1.0 - beat_phase);
    dist_to_beat <= 0.24 + tol
}

fn trigger_bass_slam_landing(
    world: &mut GameWorld,
    landing_pos: Vec2,
    kick_or_tom: bool,
    cmds: &mut Vec<AudioCommand>,
) {
    let radius = if kick_or_tom { 5.1 } else { 3.4 };
    let mut shattered_any = false;
    {
        let mut ss = world.ecs.resource_mut::<SideScrollState>();
        for plat in &mut ss.platforms {
            if plat.spec.kind == PlatformKind::BrittleGrate && !plat.broken {
                let cx = landing_pos
                    .x
                    .clamp(plat.current_rect.min[0], plat.current_rect.max[0]);
                let cy = landing_pos
                    .y
                    .clamp(plat.current_rect.min[1], plat.current_rect.max[1]);
                let d = Vec2::new(cx, cy).distance(landing_pos);
                let beneath = landing_pos.x >= plat.current_rect.min[0] - 0.5
                    && landing_pos.x <= plat.current_rect.max[0] + 0.5
                    && (landing_pos.y - plat.current_rect.max[1]).abs() <= 0.45;
                if beneath || d <= radius {
                    plat.broken = true;
                    shattered_any = true;
                }
            }
        }
    }

    cmds.push(AudioCommand::SfxEvent(SfxKind::PylonEmp));
    world.push_visual_event(VisualEvent::EmpRing {
        pos: landing_pos,
        radius,
        color: [255, 158, 44, 255],
    });
    world.push_visual_event(VisualEvent::CameraShake {
        intensity: if shattered_any { 0.42 } else { 0.28 },
        dir: -Vec2::Y,
    });
    if shattered_any {
        world.spawn_floating_text(
            landing_pos + Vec2::new(0.0, 1.2),
            "GRATE SHATTERED!",
            [255, 158, 44, 255],
        );
    }

    // Damage enemies caught in BassSlam radial shockwave
    let mut enemy_ids: Vec<(u64, Vec2)> = world
        .ecs
        .query::<(&SimId, &Enemy)>()
        .iter(&world.ecs)
        .filter(|(_, e)| e.kind != EnemyKind::SoundcheckDummy)
        .map(|(id, e)| (id.0, e.pos))
        .collect();
    enemy_ids.sort_unstable_by_key(|(id, _)| *id);

    let tick = world.clock.tick;
    for (enemy_id, e_pos) in enemy_ids {
        if e_pos.distance(landing_pos) <= radius {
            let hit = PendingHit {
                attack_sim_id: u64::MAX - 2,
                enemy_id,
                waveform: Waveform::Sine,
                cutoff_hz: 240.0,
                release_ms: 80.0,
                damage: 28.0,
                poise_damage: 45.0,
                shield_break_mult: 1.5,
                armor_shred: 0.25,
                threshold_power: 45.0,
                impulse: (e_pos - landing_pos).normalize_or_zero() * 3.2,
                accent: true,
            };
            world.apply_damage_to_enemy(&hit, tick, cmds);
        }
    }
}

/// Steps 120 Hz deterministic *Gris* + parkour player movement, Bass Guard, BassSlam, and slot firing.
pub(crate) fn step_sidescroll_player(
    world: &mut GameWorld,
    input: &SimInput,
    tick: u64,
    cmds: &mut Vec<AudioCommand>,
) {
    let (
        arena_half,
        cool_mult,
        dash_cd_mult,
        hat_bonus,
        mix_state,
        fuse_muted,
        auto_engage_bass,
        pad_cutoff,
        channel_active,
    ) = {
        let sim = world.ecs.resource::<SimState>();
        let rack = world.ecs.resource::<RackState>();
        (
            sim.arena_half_size,
            sim.profile.upgrades.heat_cooling_mult(),
            sim.profile.upgrades.dash_cd_mult(),
            sim.beat_engine.modifiers.hat_speed_bonus,
            sim.spectrum.mix_state,
            sim.spectrum.fuse_mute_timer > 0.0,
            sim.settings.auto_engage_bass_on_guard,
            pad_cutoff_hz(rack),
            sim.spectrum.channel_active,
        )
    };
    let beat_mods = world.ecs.resource::<SimState>().beat_engine.modifiers.clone();
    let half_time = world.clock.is_half_time();
    let stealth_cool = if mix_state == SpectralMixState::BreakdownStealth {
        2.0
    } else {
        1.0
    };
    let flow_speed = if mix_state == SpectralMixState::MasteredFlow {
        1.15
    } else {
        1.0
    };
    let pad_on = channel_active[2] && !fuse_muted;
    let high_cutoff_pads = pad_on && pad_cutoff >= HIGH_CUTOFF_PAD_HZ;

    let mut p = world
        .ecs
        .query::<&Player>()
        .iter(&world.ecs)
        .next()
        .expect("Player must exist")
        .clone();
    let mut ss = world.ecs.resource::<SideScrollState>().clone();

    // Cooldowns & status timers
    p.dash_cooldown_ticks = p.dash_cooldown_ticks.saturating_sub(1);
    p.invuln_ticks = p.invuln_ticks.saturating_sub(1);
    p.parry_window_ticks = p.parry_window_ticks.saturating_sub(1);
    p.hit_flash_ticks = p.hit_flash_ticks.saturating_sub(1);
    p.anim_timer_ticks = p.anim_timer_ticks.saturating_add(1);
    ss.ledge_regrab_cooldown_ticks = ss.ledge_regrab_cooldown_ticks.saturating_sub(1);
    ss.ladder_regrab_cooldown_ticks = ss.ladder_regrab_cooldown_ticks.saturating_sub(1);

    if p.overheated_ticks > 0 {
        p.overheated_ticks -= 1;
        p.voice_heat = (p.voice_heat - (40.0 * cool_mult * stealth_cool) * SIM_DT).max(0.0);
    } else {
        p.voice_heat = (p.voice_heat - (11.0 * cool_mult * stealth_cool) * SIM_DT).max(0.0);
    }
    if half_time {
        p.voice_heat = 0.0;
        p.overheated_ticks = 0;
    }

    let move_x = input.move_vec.x.clamp(-1.0, 1.0);
    if move_x.abs() > 0.05 && ss.ledge_hang.is_none() && ss.ledge_vault.is_none() {
        ss.facing = move_x.signum();
    }

    if input.aim_world.length_squared() > 1e-6 {
        let to_aim = input.aim_world - p.pos;
        if to_aim.length_squared() > 1e-4 {
            p.aim_dir = to_aim.normalize();
        }
    } else {
        p.aim_dir = Vec2::new(ss.facing, 0.0);
    }

    // Bass Guard channel check & auto-engage
    let mut bass_active = world.ecs.resource::<SimState>().spectrum.channel_active[1];
    let bass_guard_just_pressed = input.bass_guard_held && !ss.prev_bass_guard_held;
    if input.bass_guard_held && !fuse_muted && !bass_active {
        if auto_engage_bass {
            world.ecs.resource_mut::<SimState>().spectrum.channel_active[1] = true;
            bass_active = true;
            cmds.push(AudioCommand::SetChannelActive {
                channel: 1,
                active: true,
            });
        } else if bass_guard_just_pressed {
            let should_cue = {
                let mut sim = world.ecs.resource_mut::<SimState>();
                if sim.bass_off_cue_ticks == 0 {
                    sim.bass_off_cue_ticks = 36;
                    true
                } else {
                    false
                }
            };
            if should_cue {
                world.spawn_floating_text(
                    p.pos + Vec2::new(0.0, 1.45),
                    "BASS OFF [2]",
                    [255, 158, 44, 255],
                );
            }
        }
    }
    ss.bass_guard_active = input.bass_guard_held && bass_active && !fuse_muted;
    if ss.bass_guard_active {
        ss.bass_guard_ticks = ss.bass_guard_ticks.saturating_add(1);
    } else {
        ss.bass_guard_ticks = 0;
    }
    let climb_down_just_pressed = input.climb_axis < -0.5 && !ss.prev_climb_down;
    ss.prev_bass_guard_held = input.bass_guard_held;
    ss.prev_climb_down = input.climb_axis < -0.5;

    // Carry player with MovingRail or KickPiston she was standing on
    if ss.grounded && ss.on_ladder.is_none() && ss.ledge_hang.is_none() && ss.ledge_vault.is_none()
    {
        match ss.standing_on {
            Some(StandingPlatform::Platform(idx)) => {
                if let Some(plat) = ss.platforms.get(idx) {
                    if !plat.broken {
                        let dx = plat.current_rect.min[0] - plat.prev_rect.min[0];
                        let dy = plat.current_rect.min[1] - plat.prev_rect.min[1];
                        p.pos += Vec2::new(dx, dy);
                    }
                }
            }
            Some(StandingPlatform::BeatPlatform(idx)) => {
                if let Some(bp) = ss.beat_platforms.get(idx) {
                    if bp.active {
                        let dy = bp.current_rect.max[1] - bp.prev_rect.max[1];
                        p.pos.y += dy;
                        if bp.spec.kind == BeatPlatformKind::KickPiston && dy > 0.03 {
                            // KickPiston extends upward and launches standing Aoi!
                            p.vel.y = p.vel.y.max(10.8);
                            ss.grounded = false;
                            ss.coyote_ticks = 0;
                            ss.standing_on = None;
                            p.anim_state = AoiAnimState::JumpAscend;
                        }
                    }
                }
            }
            None => {}
        }
    }

    // Coyote & Jump Buffer updates
    if ss.grounded {
        ss.coyote_ticks = COYOTE_MAX_TICKS;
        ss.double_jump_ready = true;
        ss.air_dash_ready = true;
        ss.jump_cut_applied = false;
        ss.suppress_jump_cut_while_rising = false;
    } else {
        ss.coyote_ticks = ss.coyote_ticks.saturating_sub(1);
    }
    if input.jump_pressed {
        ss.jump_buffer_ticks = JUMP_BUFFER_MAX_TICKS;
    } else {
        ss.jump_buffer_ticks = ss.jump_buffer_ticks.saturating_sub(1);
    }

    // S + Space drop-through on any OneWayLedge / one-way BeatPlatform
    let mut dropped_through_one_way = false;
    if ss.grounded
        && ss.on_ladder.is_none()
        && ss.ledge_hang.is_none()
        && ss.ledge_vault.is_none()
        && input.climb_axis < -0.5
        && input.jump_pressed
    {
        let drop_id = match ss.standing_on {
            Some(StandingPlatform::Platform(idx)) => ss
                .platforms
                .get(idx)
                .filter(|plat| !plat.broken && plat.spec.kind == PlatformKind::OneWayLedge)
                .map(|_| SolidPlatformId::Platform(idx)),
            Some(StandingPlatform::BeatPlatform(idx)) => ss
                .beat_platforms
                .get(idx)
                .filter(|bp| bp.active && bp.spec.one_way)
                .map(|_| SolidPlatformId::BeatPlatform(idx)),
            None => None,
        };
        if let Some(id) = drop_id {
            if !ss.ignored_solid_ids.contains(&id) {
                ss.ignored_solid_ids.push(id);
            }
            p.pos.y -= 0.08;
            ss.grounded = false;
            ss.coyote_ticks = 0;
            ss.standing_on = None;
            ss.jump_buffer_ticks = 0;
            dropped_through_one_way = true;
        }
    }

    // State machine: LedgeVault -> LedgeHang -> LadderClimb -> Dash -> Normal/Air Traversal
    let mut skip_physics_step = false;

    if let Some(mut vault) = ss.ledge_vault {
        vault.ticks_elapsed += 1;
        let t = (f32::from(vault.ticks_elapsed) / f32::from(vault.total_ticks.max(1))).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        p.pos.x = vault.start_pos.x + (vault.target_pos.x - vault.start_pos.x) * t;
        p.pos.y = vault.start_pos.y + (vault.target_pos.y - vault.start_pos.y) * smooth;
        p.vel = Vec2::ZERO;
        p.anim_state = AoiAnimState::LedgeVault;
        ss.facing = vault.facing;
        if vault.ticks_elapsed >= vault.total_ticks {
            p.pos = vault.target_pos;
            ss.grounded = true;
            ss.double_jump_ready = true;
            ss.air_dash_ready = true;
            ss.ledge_vault = None;
            p.vel = if move_x.abs() > 0.1 {
                Vec2::new(move_x.signum() * 5.2, 0.0)
            } else {
                Vec2::ZERO
            };
        } else {
            ss.ledge_vault = Some(vault);
        }
        skip_physics_step = true;
    } else if let Some(hang) = ss.ledge_hang {
        let solids = collect_solid_rects(&ss);
        let ledge_still_solid = solids.iter().any(|s| {
            if s.one_way || !s.is_solid_block || (s.rect.max[1] - hang.top_y).abs() > 0.05 {
                return false;
            }
            if hang.facing > 0.0 {
                (s.rect.min[0] - (hang.anchor_x + PLAYER_HALF_W + 0.04)).abs() <= 0.10
            } else {
                (s.rect.max[0] - (hang.anchor_x - PLAYER_HALF_W - 0.04)).abs() <= 0.10
            }
        });
        if !ledge_still_solid {
            ss.ledge_hang = None;
            ss.ledge_regrab_cooldown_ticks = LEDGE_REGRAB_COOLDOWN_TICKS;
            p.anim_state = AoiAnimState::FallDescend;
        } else {
            p.vel = Vec2::ZERO;
            ss.grounded = false;
            ss.facing = hang.facing;
            p.anim_state = AoiAnimState::LedgeHang;

            let wants_vault =
                input.climb_axis > 0.25 || input.jump_pressed || (move_x * hang.facing > 0.25);
            let wants_drop = input.climb_axis < -0.25 || (move_x * hang.facing < -0.25);
            let target_pos =
                Vec2::new(hang.anchor_x + hang.facing * (PLAYER_HALF_W + 0.45), hang.top_y);
            let target_blocked = solids
                .iter()
                .any(|s| !s.one_way && rect_overlaps_aabb(&player_aabb(target_pos), &s.rect));

            if wants_vault && !target_blocked {
                ss.ledge_hang = None;
                ss.ledge_vault = Some(LedgeVaultState {
                    start_pos: p.pos,
                    target_pos,
                    ticks_elapsed: 0,
                    total_ticks: LEDGE_VAULT_TICKS,
                    facing: hang.facing,
                });
                ss.double_jump_ready = true;
                ss.air_dash_ready = true;
                ss.jump_buffer_ticks = 0;
                p.anim_state = AoiAnimState::LedgeVault;
                p.anim_timer_ticks = 0;
            } else if wants_drop {
                ss.ledge_hang = None;
                ss.ledge_regrab_cooldown_ticks = LEDGE_REGRAB_COOLDOWN_TICKS;
                p.anim_state = AoiAnimState::FallDescend;
            }
            skip_physics_step = true;
        }
    } else if let Some(lad_idx) = ss.on_ladder {
        if let Some(lad) = ss.ladders.get(lad_idx).copied() {
            ss.grounded = false;
            ss.double_jump_ready = true;
            ss.air_dash_ready = true;
            p.pos.x = move_toward(p.pos.x, lad.x, 8.0 * SIM_DT);
            p.vel.x = 0.0;
            p.vel.y = if input.climb_axis.abs() > 0.1 {
                input.climb_axis.clamp(-1.0, 1.0) * LADDER_SPEED
            } else {
                0.0
            };
            p.pos.y += p.vel.y * SIM_DT;
            p.anim_state = AoiAnimState::LadderClimb;

            if input.jump_pressed {
                ss.on_ladder = None;
                ss.ladder_regrab_cooldown_ticks = 18;
                register_ladder_detach_ignored_solids(&mut ss, p.pos, lad.y_max);
                p.vel.y = 12.2;
                p.vel.x = move_x * 6.5;
                ss.jump_buffer_ticks = 0;
                ss.jump_cut_applied = false;
                ss.suppress_jump_cut_while_rising = false;
                p.anim_state = AoiAnimState::JumpAscend;
                p.anim_timer_ticks = 0;
            } else if p.pos.y >= lad.y_max {
                p.pos.y = lad.y_max;
                p.vel = Vec2::ZERO;
                ss.on_ladder = None;
                ss.grounded = true;
                ss.double_jump_ready = true;
            } else if p.pos.y <= lad.y_min && input.climb_axis < -0.1 {
                p.pos.y = lad.y_min;
                p.vel = Vec2::ZERO;
                ss.on_ladder = None;
            } else if input.dash_pressed && p.dash_cooldown_ticks == 0 {
                ss.on_ladder = None;
                ss.ladder_regrab_cooldown_ticks = 18;
                register_ladder_detach_ignored_solids(&mut ss, p.pos, lad.y_max);
            }
            skip_physics_step = ss.on_ladder.is_some();
        } else {
            ss.on_ladder = None;
        }
    }

    // Check Ladder Latch when pressing W / S while overlapping a ladder
    if !skip_physics_step
        && ss.ladder_regrab_cooldown_ticks == 0
        && input.climb_axis.abs() > 0.25
        && ss.ledge_vault.is_none()
    {
        for (idx, lad) in ss.ladders.iter().enumerate() {
            let x_ok = (p.pos.x - lad.x).abs() <= (lad.width * 0.5 + 0.38);
            let y_ok = if input.climb_axis > 0.25 {
                p.pos.y >= lad.y_min - 0.15 && p.pos.y < lad.y_max - 0.05
            } else {
                p.pos.y > lad.y_min + 0.05 && p.pos.y <= lad.y_max + 0.25
            };
            if x_ok && y_ok {
                ss.on_ladder = Some(idx);
                ss.grounded = false;
                ss.double_jump_ready = true;
                ss.air_dash_ready = true;
                ss.bass_slam_active = false;
                p.vel = Vec2::ZERO;
                p.pos.x = move_toward(p.pos.x, lad.x, 8.0 * SIM_DT);
                p.pos.y += input.climb_axis.clamp(-1.0, 1.0) * LADDER_SPEED * SIM_DT;
                p.anim_state = AoiAnimState::LadderClimb;
                skip_physics_step = true;
                break;
            }
        }
    }

    // Frame-1 Dash / AirDash (180 ms, 15.5 m/s, 70% exit carry, High-Cutoff Pads +20%)
    if !skip_physics_step
        && input.dash_pressed
        && p.dash_cooldown_ticks == 0
        && p.dash_active_ticks == 0
        && (ss.grounded || ss.air_dash_ready)
    {
        if !ss.grounded {
            ss.air_dash_ready = false;
        }
        let dash_dir_x = if move_x.abs() > 0.1 {
            move_x.signum()
        } else {
            ss.facing
        };
        ss.facing = dash_dir_x;
        let dash_speed = DASH_SPEED * if high_cutoff_pads { 1.20 } else { 1.0 };
        p.dash_dir = Vec2::new(dash_dir_x, 0.0);
        p.dash_active_ticks = DASH_ACTIVE_TICKS;
        let cd = (36.0 * dash_cd_mult * (1.0 - hat_bonus * 0.8))
            .round()
            .max(14.0) as u16;
        p.dash_cooldown_ticks = cd;
        p.invuln_ticks = 18;
        ss.bass_slam_active = false;
        p.vel = Vec2::new(dash_dir_x * dash_speed, 0.0);
        p.anim_state = if ss.grounded {
            AoiAnimState::TempoDash
        } else {
            AoiAnimState::AirDash
        };
        p.anim_timer_ticks = 0;

        let beat_q = world.evaluate_slot_timing_with_upgrades(SlotType::PercTrigger);
        if beat_q.is_on_beat() {
            p.crowd_resonance = (p.crowd_resonance + 8.0).min(100.0);
        }
        cmds.push(AudioCommand::SfxEvent(SfxKind::Dash));
    }

    if !skip_physics_step {
        if p.dash_active_ticks > 0 {
            let dash_speed = DASH_SPEED * if high_cutoff_pads { 1.20 } else { 1.0 };
            p.dash_active_ticks -= 1;
            p.vel = Vec2::new(p.dash_dir.x * dash_speed, 0.0);
            if p.dash_active_ticks == 0 {
                p.vel.x *= DASH_EXIT_CARRY;
            }
        } else {
            // Horizontal momentum (~60 ms accel, ~110 ms coasting friction)
            let hat_speed_mult = if hat_bonus > 0.0 {
                1.0 + (hat_bonus * (0.12 / 0.18)).min(0.12)
            } else {
                1.0
            };
            let slow_factor = if p.charge_slot.is_some() { 0.48 } else { 1.0 };
            let max_speed = MAX_RUN_SPEED * hat_speed_mult * flow_speed * slow_factor;
            let mud_accel_mult = if mix_state == SpectralMixState::LowMudClip {
                0.85
            } else {
                1.0
            };
            let air_mult = if ss.grounded { 1.0 } else { 0.72 };
            let target_vx = move_x * max_speed;
            let rate = if move_x.abs() > 0.05 {
                (max_speed / RUN_ACCEL_SECS) * mud_accel_mult * air_mult
            } else {
                (max_speed / RUN_DECEL_SECS) * if ss.grounded { 1.0 } else { 0.55 }
            };
            p.vel.x = move_toward(p.vel.x, target_vx, rate * SIM_DT);

            // Jumps: 1. Ground/Coyote -> 2. Wall-Kick -> 3. On-Beat Double Jump
            if !dropped_through_one_way && ss.jump_buffer_ticks > 0 && (ss.grounded || ss.coyote_ticks > 0) {
                let mut j_vel = JUMP_VEL;
                if bass_active && !fuse_muted {
                    j_vel *= 0.86;
                }
                if mix_state == SpectralMixState::LowMudClip {
                    j_vel *= 0.82;
                }
                p.vel.y = j_vel;
                ss.grounded = false;
                ss.coyote_ticks = 0;
                ss.jump_buffer_ticks = 0;
                ss.jump_cut_applied = false;
                ss.suppress_jump_cut_while_rising = false;
                ss.standing_on = None;
                ss.bass_slam_active = false;
                p.anim_state = AoiAnimState::JumpAscend;
                p.anim_timer_ticks = 0;
            } else if !dropped_through_one_way && input.jump_pressed && ss.wall_slide_dir != 0 {
                let kick_dir = -(ss.wall_slide_dir as f32);
                let mut kick_y = 11.2_f32;
                if high_cutoff_pads {
                    kick_y *= 1.25;
                }
                p.vel = Vec2::new(kick_dir * 9.8, kick_y);
                ss.facing = kick_dir;
                ss.wall_slide_dir = 0;
                ss.double_jump_ready = true;
                ss.air_dash_ready = true;
                ss.jump_cut_applied = false;
                ss.jump_buffer_ticks = 0;
                ss.bass_slam_active = false;
                ss.suppress_jump_cut_while_rising = true;
                p.anim_state = AoiAnimState::JumpAscend;
                p.anim_timer_ticks = 0;
                cmds.push(AudioCommand::SfxEvent(SfxKind::Dash));
            } else if !dropped_through_one_way
                && ss.jump_buffer_ticks > 0
                && !ss.grounded
                && ss.coyote_ticks == 0
                && ss.double_jump_ready
            {
                if is_on_beat_double_jump(world) {
                    p.vel.y = DOUBLE_JUMP_VEL;
                    ss.double_jump_ready = false;
                    ss.jump_cut_applied = false;
                    ss.jump_buffer_ticks = 0;
                    ss.bass_slam_active = false;
                    ss.on_beat_jump_flash = 0.45;
                    ss.suppress_jump_cut_while_rising = true;
                    p.crowd_resonance = (p.crowd_resonance + 4.0).min(100.0);
                    p.anim_state = AoiAnimState::DoubleJumpSpin;
                    p.anim_timer_ticks = 0;
                    world.spawn_floating_text(
                        p.pos + Vec2::new(0.0, 1.35),
                        "ON-BEAT!",
                        [0, 245, 212, 255],
                    );
                    world.push_visual_event(VisualEvent::BeatRing {
                        color: [0, 245, 212, 255],
                        radius: 1.6,
                    });
                    cmds.push(AudioCommand::SfxEvent(SfxKind::Dash));
                } else if input.jump_pressed {
                    ss.off_beat_jump_flash = 0.30;
                    world.spawn_floating_text(
                        p.pos + Vec2::new(0.0, 1.25),
                        "OFF-BEAT",
                        [255, 158, 44, 255],
                    );
                }
            }

            if p.vel.y <= 0.0 {
                ss.suppress_jump_cut_while_rising = false;
            }
            // Variable jump cut when releasing Space while ascending
            if !input.jump_held
                && p.vel.y > 0.0
                && !ss.jump_cut_applied
                && !ss.suppress_jump_cut_while_rising
            {
                p.vel.y *= 0.55;
                ss.jump_cut_applied = true;
            }

            // BassSlam trigger mid-air (or rate-limited "BASS OFF [2]" cue if Channel 2 is muted)
            if !ss.grounded && !dropped_through_one_way && !fuse_muted && !ss.bass_slam_active {
                if bass_active && (climb_down_just_pressed || (bass_guard_just_pressed && p.vel.y <= 2.0)) {
                    ss.bass_slam_active = true;
                    p.vel.y = BASS_SLAM_VEL;
                    p.anim_state = AoiAnimState::BassSlam;
                    p.anim_timer_ticks = 0;
                } else if !bass_active && input.climb_axis < -0.5 {
                    let should_cue = {
                        let mut sim = world.ecs.resource_mut::<SimState>();
                        if sim.bass_off_cue_ticks == 0 {
                            sim.bass_off_cue_ticks = 36;
                            true
                        } else {
                            false
                        }
                    };
                    if should_cue {
                        world.spawn_floating_text(
                            p.pos + Vec2::new(0.0, 1.45),
                            "BASS OFF [2]",
                            [255, 158, 44, 255],
                        );
                    }
                }
            }

            // Pad Zones (ThermalUpdraft / LowGravityAura) + Gravity + Pad Slow-Fall Glide
            let body_center = p.pos + Vec2::new(0.0, PLAYER_HEIGHT * 0.5);
            let mut in_low_grav = false;
            let mut updraft_lift: Option<f32> = None;
            for pz in &ss.pad_zones {
                if !pz.active || !pz.spec.rect.contains_point(body_center) {
                    continue;
                }
                match pz.spec.kind {
                    PadZoneKind::ThermalUpdraft => {
                        updraft_lift = Some(pz.spec.lift_force);
                    }
                    PadZoneKind::LowGravityAura => {
                        in_low_grav = true;
                    }
                    PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep => {}
                }
            }

            if let Some(lift_force) = updraft_lift {
                let open_hat_boost = if beat_mods.last_fired_drums[DrumInstrument::OpenHat.index()]
                    || pad_on
                {
                    1.15
                } else {
                    1.0
                };
                p.vel.y = (p.vel.y + (ss.gravity + lift_force * open_hat_boost) * SIM_DT)
                    .min(9.8);
                ss.grounded = false;
            } else {
                let mut grav = ss.gravity;
                if in_low_grav {
                    grav *= 0.58;
                }
                if !ss.grounded && p.vel.y.abs() < 1.2 {
                    grav *= 0.72;
                }
                let gliding = !ss.grounded && input.jump_held && p.vel.y < 0.0 && pad_on && !ss.bass_slam_active;
                if gliding {
                    grav *= 0.55;
                }
                p.vel.y -= grav * SIM_DT;
                if gliding {
                    let open_hat_active =
                        beat_mods.last_fired_drums[DrumInstrument::OpenHat.index()];
                    let max_fall = if open_hat_active { -3.0 } else { -3.8 };
                    p.vel.y = p.vel.y.max(max_fall);
                } else if ss.bass_slam_active {
                    p.vel.y = p.vel.y.max(BASS_SLAM_VEL);
                } else {
                    p.vel.y = p.vel.y.max(-24.0);
                }
            }
        }

        // Swept AABB Collision Resolution (X then Y, sub-stepped when > 0.22 m/tick)
        let solids = collect_solid_rects(&ss);
        let disp = p.vel * SIM_DT;
        let substeps = ((disp.x.abs().max(disp.y.abs())) / SUBSTEP_MAX_DISP)
            .ceil()
            .clamp(1.0, 16.0) as usize;
        let sub_dt = SIM_DT / substeps as f32;

        let was_grounded = ss.grounded;
        let mut landed_this_tick = false;
        let mut new_standing: Option<StandingPlatform> = None;
        let mut hit_left_wall = false;
        let mut hit_right_wall = false;

        for _ in 0..substeps {
            // 1. Move X
            p.pos.x += p.vel.x * sub_dt;
            let body_x = game_data::WorldRect::new(
                [p.pos.x - PLAYER_HALF_W, p.pos.y + 0.05],
                [p.pos.x + PLAYER_HALF_W, p.pos.y + PLAYER_HEIGHT - 0.05],
            );
            for s in &solids {
                if s.one_way {
                    continue;
                }
                if let Some(id) = s.id {
                    if ss.ignored_solid_ids.contains(&id) {
                        continue;
                    }
                }
                if rect_overlaps_aabb(&body_x, &s.rect) {
                    if p.vel.x > 0.0 {
                        p.pos.x = s.rect.min[0] - PLAYER_HALF_W;
                        p.vel.x = 0.0;
                        if s.is_solid_block {
                            hit_right_wall = true;
                        }
                    } else if p.vel.x < 0.0 {
                        p.pos.x = s.rect.max[0] + PLAYER_HALF_W;
                        p.vel.x = 0.0;
                        if s.is_solid_block {
                            hit_left_wall = true;
                        }
                    } else {
                        let c_x = 0.5 * (s.rect.min[0] + s.rect.max[0]);
                        if p.pos.x < c_x {
                            p.pos.x = s.rect.min[0] - PLAYER_HALF_W;
                        } else {
                            p.pos.x = s.rect.max[0] + PLAYER_HALF_W;
                        }
                    }
                }
            }

            // 2. Move Y
            let prev_feet_y = p.pos.y;
            p.pos.y += p.vel.y * sub_dt;
            let body_y = player_aabb(p.pos);
            for s in &solids {
                if let Some(id) = s.id {
                    if ss.ignored_solid_ids.contains(&id) {
                        continue;
                    }
                }
                if s.one_way {
                    let x_overlap =
                        p.pos.x + PLAYER_HALF_W > s.rect.min[0] && p.pos.x - PLAYER_HALF_W < s.rect.max[0];
                    if x_overlap
                        && p.vel.y <= 0.0
                        && prev_feet_y >= s.rect.max[1] - 0.14
                        && p.pos.y <= s.rect.max[1]
                    {
                        p.pos.y = s.rect.max[1];
                        p.vel.y = 0.0;
                        landed_this_tick = true;
                        new_standing = match s.id {
                            Some(SolidPlatformId::Platform(i)) => Some(StandingPlatform::Platform(i)),
                            Some(SolidPlatformId::BeatPlatform(i)) => {
                                Some(StandingPlatform::BeatPlatform(i))
                            }
                            _ => None,
                        };
                    }
                } else if rect_overlaps_aabb(&body_y, &s.rect) {
                    if p.vel.y <= 0.0 && prev_feet_y >= s.rect.max[1] - 0.18 {
                        p.pos.y = s.rect.max[1];
                        p.vel.y = 0.0;
                        landed_this_tick = true;
                        new_standing = match s.id {
                            Some(SolidPlatformId::Platform(i)) => Some(StandingPlatform::Platform(i)),
                            Some(SolidPlatformId::BeatPlatform(i)) => {
                                Some(StandingPlatform::BeatPlatform(i))
                            }
                            _ => None,
                        };
                    } else if p.vel.y > 0.0 && prev_feet_y + PLAYER_HEIGHT <= s.rect.min[1] + 0.18 {
                        p.pos.y = s.rect.min[1] - PLAYER_HEIGHT;
                        p.vel.y = 0.0;
                    } else {
                        let mid_y = 0.5 * (s.rect.min[1] + s.rect.max[1]);
                        if p.pos.y + PLAYER_HEIGHT * 0.5 >= mid_y {
                            p.pos.y = s.rect.max[1];
                            p.vel.y = 0.0;
                            landed_this_tick = true;
                        } else {
                            p.pos.y = s.rect.min[1] - PLAYER_HEIGHT;
                            p.vel.y = 0.0;
                        }
                    }
                }
            }
        }

        // Ground contact check for flat walking/standing
        if !landed_this_tick && p.vel.y <= 0.0 {
            for s in &solids {
                if let Some(id) = s.id {
                    if ss.ignored_solid_ids.contains(&id) {
                        continue;
                    }
                }
                let x_overlap =
                    p.pos.x + PLAYER_HALF_W > s.rect.min[0] && p.pos.x - PLAYER_HALF_W < s.rect.max[0];
                if x_overlap && (p.pos.y - s.rect.max[1]).abs() <= 0.03 {
                    landed_this_tick = true;
                    new_standing = match s.id {
                        Some(SolidPlatformId::Platform(i)) => Some(StandingPlatform::Platform(i)),
                        Some(SolidPlatformId::BeatPlatform(i)) => {
                            Some(StandingPlatform::BeatPlatform(i))
                        }
                        _ => None,
                    };
                    break;
                }
            }
        }

        ss.grounded = landed_this_tick;
        ss.standing_on = if landed_this_tick { new_standing } else { None };
        if ss.grounded {
            if let Some(StandingPlatform::Platform(i)) = ss.standing_on {
                if let Some(plat) = ss.platforms.get(i) {
                    if matches!(
                        plat.spec.kind,
                        PlatformKind::SolidBlock | PlatformKind::OneWayLedge
                    ) && !plat.broken
                    {
                        let min_x = plat.current_rect.min[0] + 0.5;
                        let max_x = plat.current_rect.max[0] - 0.5;
                        let safe_x = if min_x <= max_x {
                            p.pos.x.clamp(min_x, max_x)
                        } else {
                            0.5 * (plat.current_rect.min[0] + plat.current_rect.max[0])
                        };
                        ss.last_safe_pos = Vec2::new(safe_x, plat.current_rect.max[1]);
                    }
                }
            }
        }

        // World bounds & prompt pit safety respawn
        let (x_min, x_max) = if let Some((lo_x, hi_x)) = ss.playable_x_bounds {
            (lo_x + 0.45, hi_x - 0.45)
        } else {
            (-arena_half.x + 0.45, arena_half.x - 0.45)
        };
        if x_min <= x_max {
            p.pos.x = p.pos.x.clamp(x_min, x_max);
        }
        let pit_y = (ss.min_platform_y - 6.0).max(-arena_half.y - 4.0);
        if p.pos.y < pit_y {
            p.pos = ss.last_safe_pos;
            p.vel = Vec2::ZERO;
            p.hp = (p.hp - 12.0).max(1.0);
            p.invuln_ticks = 30;
            ss.bass_slam_active = false;
            world.spawn_floating_text(p.pos + Vec2::new(0.0, 1.2), "RESPAWN", [255, 42, 133, 255]);
        }

        // Wall-Slide detection when falling against a SolidBlock
        ss.wall_slide_dir = 0;
        if !ss.grounded && p.vel.y < 0.0 && p.dash_active_ticks == 0 && !ss.bass_slam_active {
            let probe_y_min = p.pos.y + 0.2;
            let probe_y_max = p.pos.y + PLAYER_HEIGHT - 0.2;
            for s in &solids {
                if !s.is_solid_block {
                    continue;
                }
                if probe_y_max <= s.rect.min[1] || probe_y_min >= s.rect.max[1] {
                    continue;
                }
                if (move_x > 0.1 || hit_right_wall)
                    && ((p.pos.x + PLAYER_HALF_W) - s.rect.min[0]).abs() <= 0.08
                {
                    ss.wall_slide_dir = 1;
                    break;
                }
                if (move_x < -0.1 || hit_left_wall)
                    && ((p.pos.x - PLAYER_HALF_W) - s.rect.max[0]).abs() <= 0.08
                {
                    ss.wall_slide_dir = -1;
                    break;
                }
            }
            if ss.wall_slide_dir != 0 {
                p.vel.y = p.vel.y.max(WALL_SLIDE_MAX_FALL);
                ss.air_dash_ready = true;
            }
        }

        // Ledge Grab detection (LedgeHang)
        if !ss.grounded
            && ss.ledge_regrab_cooldown_ticks == 0
            && input.climb_axis >= -0.25
            && p.vel.y <= 3.0
            && p.dash_active_ticks == 0
            && !ss.bass_slam_active
        {
            let hands_y = p.pos.y + PLAYER_HEIGHT;
            for s in &solids {
                if s.one_way || !s.is_solid_block {
                    continue;
                }
                if (hands_y - s.rect.max[1]).abs() > 0.45 || p.pos.y >= s.rect.max[1] - 0.15 {
                    continue;
                }
                // Left upper lip
                if p.pos.x < s.rect.min[0]
                    && (ss.facing > 0.0 || move_x > 0.1)
                    && ((p.pos.x + PLAYER_HALF_W) - s.rect.min[0]).abs() <= 0.34
                {
                    let anchor_x = s.rect.min[0] - PLAYER_HALF_W - 0.04;
                    p.pos = Vec2::new(anchor_x, s.rect.max[1] - PLAYER_HEIGHT);
                    p.vel = Vec2::ZERO;
                    ss.ledge_hang = Some(LedgeHangState {
                        anchor_x,
                        top_y: s.rect.max[1],
                        facing: 1.0,
                    });
                    ss.facing = 1.0;
                    ss.double_jump_ready = true;
                    ss.air_dash_ready = true;
                    ss.coyote_ticks = 0;
                    ss.wall_slide_dir = 0;
                    p.anim_state = AoiAnimState::LedgeHang;
                    p.anim_timer_ticks = 0;
                    break;
                }
                // Right upper lip
                if p.pos.x > s.rect.max[0]
                    && (ss.facing < 0.0 || move_x < -0.1)
                    && ((p.pos.x - PLAYER_HALF_W) - s.rect.max[0]).abs() <= 0.34
                {
                    let anchor_x = s.rect.max[0] + PLAYER_HALF_W + 0.04;
                    p.pos = Vec2::new(anchor_x, s.rect.max[1] - PLAYER_HEIGHT);
                    p.vel = Vec2::ZERO;
                    ss.ledge_hang = Some(LedgeHangState {
                        anchor_x,
                        top_y: s.rect.max[1],
                        facing: -1.0,
                    });
                    ss.facing = -1.0;
                    ss.double_jump_ready = true;
                    ss.air_dash_ready = true;
                    ss.coyote_ticks = 0;
                    ss.wall_slide_dir = 0;
                    p.anim_state = AoiAnimState::LedgeHang;
                    p.anim_timer_ticks = 0;
                    break;
                }
            }
        }

        // Landing from BassSlam -> radial shockwave + shatter BrittleGrates!
        if ss.grounded && !was_grounded && ss.bass_slam_active {
            ss.bass_slam_active = false;
            let kick_or_tom = beat_mods.kick_window_ticks > 0 || beat_mods.tom_window_ticks > 0;
            let land_pos = p.pos;
            *world.ecs.resource_mut::<SideScrollState>() = ss.clone();
            if let Some(mut ent_p) = world.ecs.query::<&mut Player>().iter_mut(&mut world.ecs).next() {
                *ent_p = p.clone();
            }
            trigger_bass_slam_landing(world, land_pos, kick_or_tom, cmds);
            ss = world.ecs.resource::<SideScrollState>().clone();
        } else if ss.grounded && ss.bass_slam_active {
            ss.bass_slam_active = false;
        }
    }

    // Half-Time Drop Overload activation
    if input.drop_overload_pressed && p.crowd_resonance >= 100.0 && !half_time {
        p.crowd_resonance = 0.0;
        p.voice_heat = 0.0;
        p.overheated_ticks = 0;
        world.clock.trigger_half_time(HALF_TIME_DURATION_SECS);
        let profile = world.ecs.resource::<SimState>().active_audio_profile();
        cmds.push(AudioCommand::SfxEvent(SfxKind::DropOverload));
        cmds.push(AudioCommand::SetZoneMusic {
            bpm: profile.bpm,
            root_midi: profile.root_midi,
            scale: profile.scale,
            intensity: 1.0,
            half_time: true,
        });
        world.push_visual_event(VisualEvent::EmpRing {
            pos: p.pos,
            radius: 7.0,
            color: [0, 245, 212, 255],
        });
        world.push_visual_event(VisualEvent::CameraShake {
            intensity: 0.45,
            dir: Vec2::Y,
        });
        p.expression = AoiExpression::Ecstatic;
    }

    // Write back intermediate player + sidescroll state before slot firing
    *world.ecs.resource_mut::<SideScrollState>() = ss.clone();
    if let Some(mut ent_p) = world.ecs.query::<&mut Player>().iter_mut(&mut world.ecs).next() {
        *ent_p = p.clone();
    }

    // Slot cooldowns & Firing (mirrors 2D Iso rack logic cleanly)
    {
        let mut rack = world.ecs.resource_mut::<RackState>();
        for cd in &mut rack.slot_cooldown_ticks {
            *cd = cd.saturating_sub(1);
        }
    }

    let mut fired_parry_this_tick = false;
    let slot3_cd = world.ecs.resource::<RackState>().slot_cooldown_ticks[3];
    if !fuse_muted && input.slot_just_pressed[3] && slot3_cd == 0 {
        if p.charge_slot.is_some() {
            p.charge_slot = None;
            p.charge_ticks_remaining = 0;
            p.charge_total_ticks = 0;
        }
        let beat_q = world.evaluate_slot_timing_with_upgrades(SlotType::PercTrigger);
        world.fire_slot(3, true, beat_q, tick, &mut p, cmds);
        fired_parry_this_tick = true;
    }

    if let Some(c_slot) = p.charge_slot {
        if p.charge_ticks_remaining > 0 {
            p.charge_ticks_remaining -= 1;
        }
        if p.charge_ticks_remaining == 0 {
            let beat_q = p.charge_beat_quality;
            p.charge_slot = None;
            let ch_ok =
                world.ecs.resource::<SimState>().spectrum.channel_active[slot_to_channel(c_slot)];
            if p.overheated_ticks == 0 && !fuse_muted && ch_ok {
                world.fire_slot(c_slot, true, beat_q, tick, &mut p, cmds);
            }
        }
    }

    if !fuse_muted && p.overheated_ticks == 0 && p.charge_slot.is_none() {
        for slot in 0..4 {
            if slot == 3 && fired_parry_this_tick {
                continue;
            }
            let just_pressed = input.slot_just_pressed[slot];
            let held = input.slot_held[slot];
            if !just_pressed && !held {
                continue;
            }
            let ch = slot_to_channel(slot);
            let mut ch_active = world.ecs.resource::<SimState>().spectrum.channel_active[ch];
            if !ch_active {
                if slot == 0 && just_pressed {
                    if auto_engage_bass {
                        world.ecs.resource_mut::<SimState>().spectrum.channel_active[1] = true;
                        ch_active = true;
                        bass_active = true;
                        cmds.push(AudioCommand::SetChannelActive {
                            channel: 1,
                            active: true,
                        });
                    } else {
                        let should_cue = {
                            let mut sim = world.ecs.resource_mut::<SimState>();
                            if sim.bass_off_cue_ticks == 0 {
                                sim.bass_off_cue_ticks = 36;
                                true
                            } else {
                                false
                            }
                        };
                        if should_cue {
                            world.spawn_floating_text(
                                p.pos + Vec2::new(0.0, 1.45),
                                "BASS OFF [2]",
                                [255, 158, 44, 255],
                            );
                        }
                    }
                }
                if !ch_active && slot != 3 {
                    continue;
                }
            }
            if just_pressed {
                let (cd, windup) = {
                    let rack = world.ecs.resource::<RackState>();
                    (rack.slot_cooldown_ticks[slot], rack.compiled[slot].windup_ticks)
                };
                if cd == 0 {
                    let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                    let beat_q = world.evaluate_slot_timing_with_upgrades(slot_type);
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
                        world.fire_slot(slot, true, beat_q, tick, &mut p, cmds);
                    }
                }
            } else if held && world.clock.just_crossed_sixteenth && p.charge_slot.is_none() {
                let (cd, windup) = {
                    let rack = world.ecs.resource::<RackState>();
                    (rack.slot_cooldown_ticks[slot], rack.compiled[slot].windup_ticks)
                };
                if cd == 0 {
                    let slot_type = SlotType::from_index(slot).unwrap_or(SlotType::LeadArp);
                    let beat_q = world.evaluate_slot_timing_with_upgrades(slot_type);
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
                        world.fire_slot(slot, false, beat_q, tick, &mut p, cmds);
                    }
                }
            }
        }
    }

    // Harmonic Lock Synergy check
    {
        let rack = world.ecs.resource::<RackState>();
        let allows = rack.compiled[0].allows_harmonic_lock && rack.compiled[1].allows_harmonic_lock;
        let interval =
            (rack.last_midi_notes[1] as i32 - rack.last_midi_notes[0] as i32).rem_euclid(12);
        let consonant = matches!(interval, 0 | 3 | 7);
        p.harmonic_lock_active = allows && consonant;
    }

    // Derive final AoiAnimState
    if p.dash_active_ticks == 0
        && p.charge_slot.is_none()
        && ss.on_ladder.is_none()
        && ss.ledge_hang.is_none()
        && ss.ledge_vault.is_none()
    {
        let in_action = matches!(
            p.anim_state,
            AoiAnimState::LeadSlash
                | AoiAnimState::SubSlam
                | AoiAnimState::PadCast
                | AoiAnimState::PercParry
                | AoiAnimState::HitRecoil
                | AoiAnimState::DoubleJumpSpin
        ) && p.anim_timer_ticks < 16;

        if !in_action {
            p.anim_state = if ss.bass_slam_active {
                AoiAnimState::BassSlam
            } else if ss.bass_guard_active && bass_active && !fuse_muted {
                AoiAnimState::BassGuard
            } else if ss.wall_slide_dir != 0 {
                AoiAnimState::WallSlide
            } else if !ss.grounded {
                if p.vel.y >= 0.0 {
                    AoiAnimState::JumpAscend
                } else {
                    AoiAnimState::FallDescend
                }
            } else if move_x.abs() > 0.05 || p.vel.x.abs() > 0.35 {
                AoiAnimState::Run
            } else {
                AoiAnimState::Idle
            };
        }
    }

    // Expression & polyphony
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

    let attack_poly: f32 = world
        .ecs
        .query::<&ActiveAttack>()
        .iter(&world.ecs)
        .map(|a| a.polyphony_cost)
        .sum();
    let pad_poly: f32 = world
        .ecs
        .query::<&PadField>()
        .iter(&world.ecs)
        .map(|f| f.polyphony_cost)
        .sum();
    let echo_poly: f32 = world
        .ecs
        .resource::<SimState>()
        .delayed_echoes
        .iter()
        .map(|e| e.stats.polyphony_cost * 0.5)
        .sum();
    let poly_budget = BASE_POLYPHONY_BUDGET
        + f32::from(
            world
                .ecs
                .resource::<SimState>()
                .profile
                .upgrades
                .polyphony_bonus(),
        );
    p.polyphony_used = (attack_poly + pad_poly + echo_poly).min(poly_budget * 1.5);

    if let Some(mut ent_p) = world.ecs.query::<&mut Player>().iter_mut(&mut world.ecs).next() {
        *ent_p = p;
    }
}

/// Checks if a solid wall or closed SpectrumGate blocks a projectile at `pos` with `radius`.
pub(crate) fn solid_blocks_projectile(ss: &SideScrollState, pos: Vec2, radius: f32) -> bool {
    for p in &ss.platforms {
        if p.broken || p.spec.kind == PlatformKind::OneWayLedge {
            continue;
        }
        let cx = pos.x.clamp(p.current_rect.min[0], p.current_rect.max[0]);
        let cy = pos.y.clamp(p.current_rect.min[1], p.current_rect.max[1]);
        if Vec2::new(cx, cy).distance_squared(pos) <= radius * radius {
            return true;
        }
    }
    for sg in &ss.spectrum_gates {
        if sg.is_open {
            continue;
        }
        let cx = pos.x.clamp(sg.spec.rect.min[0], sg.spec.rect.max[0]);
        let cy = pos.y.clamp(sg.spec.rect.min[1], sg.spec.rect.max[1]);
        if Vec2::new(cx, cy).distance_squared(pos) <= radius * radius {
            return true;
        }
    }
    false
}

/// Steps 2.5D side-scrolling enemy movement, gravity, platform landing, and edge-turn behavior.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_sidescroll_enemy_motion(
    e: &mut Enemy,
    e_id: u64,
    player_pos: Vec2,
    ss: &SideScrollState,
    tick: u64,
    time_scale: f32,
    glitch_aggro: f32,
    just_crossed_sixteenth: bool,
) {
    let is_hover = e.kind == EnemyKind::HiPassDrone
        || matches!(e.behavior, EnemyBehaviorSpec::HoverSine { .. });
    let is_turret_fixture = matches!(
        e.kind,
        EnemyKind::NoiseGateTurret
            | EnemyKind::PhaseLinker
            | EnemyKind::CapacitorTower
            | EnemyKind::SoundcheckDummy
    );

    // 1. Horizontal AI / Hovering per EnemyBehaviorSpec
    match e.behavior {
        EnemyBehaviorSpec::Patrol { min_x, max_x } => {
            let speed = e.move_speed.max(1.5) * time_scale;
            if e.patrol_dir.abs() < 0.1 {
                e.patrol_dir = 1.0;
            }
            let next_x = e.pos.x + e.patrol_dir * speed * SIM_DT;
            let probe_x = next_x + e.patrol_dir * (e.radius + 0.25);
            let has_floor_ahead = has_support_floor(ss, probe_x, e.pos.y);
            if next_x <= min_x || next_x >= max_x || !has_floor_ahead {
                e.patrol_dir = -e.patrol_dir;
                e.vel.x = 0.0;
            } else {
                e.vel.x = e.patrol_dir * speed;
            }
            e.pos.x += e.vel.x * SIM_DT;
        }
        EnemyBehaviorSpec::HoverSine { amp_y, freq_hz } => {
            let phase = tick as f32 * SIM_DT * freq_hz.max(0.1) * std::f32::consts::TAU + e_id as f32;
            let target_y = e.spawn_pos.y + phase.sin() * amp_y;
            e.vel.y = (target_y - e.pos.y) / SIM_DT;
            e.pos.y = target_y;
            if e.kind == EnemyKind::HiPassDrone {
                let dx = player_pos.x - e.pos.x;
                let desired_x = if dx.abs() > 5.0 {
                    dx.signum() * e.move_speed * 0.75 * time_scale
                } else if dx.abs() < 2.8 {
                    -dx.signum() * e.move_speed * 0.75 * time_scale
                } else {
                    (tick as f32 * 1.4 + e_id as f32).cos() * 1.2
                };
                e.vel.x = desired_x;
                e.pos.x += e.vel.x * SIM_DT;
            }
        }
        EnemyBehaviorSpec::GuardLedge => {
            let dx = player_pos.x - e.pos.x;
            let dy = (player_pos.y - e.pos.y).abs();
            if dx.abs() > 1.8 && dx.abs() < 10.5 && dy < 2.8 && e.move_speed > 0.0 {
                let dir = dx.signum();
                let probe_x = e.pos.x + dir * (e.radius + 0.30);
                if has_support_floor(ss, probe_x, e.pos.y) {
                    e.vel.x = dir * e.move_speed * time_scale;
                    e.pos.x += e.vel.x * SIM_DT;
                } else {
                    e.vel.x = 0.0;
                }
            } else {
                e.vel.x = 0.0;
            }
        }
        EnemyBehaviorSpec::BossArena => {
            let dx = player_pos.x - e.pos.x;
            if dx.abs() > 4.0 && e.move_speed > 0.0 {
                e.vel.x = dx.signum() * e.move_speed * time_scale;
                e.pos.x += e.vel.x * SIM_DT;
            } else {
                e.vel.x = 0.0;
            }
        }
        EnemyBehaviorSpec::Stationary => {
            if !is_turret_fixture && e.move_speed > 0.0 {
                match e.kind {
                    EnemyKind::StaticGlitch => {
                        e.phase_shift_accum += time_scale * glitch_aggro * e.speed_mult;
                        if just_crossed_sixteenth && e.phase_shift_accum >= 24.0 {
                            e.phase_shift_accum = 0.0;
                            let dx = (player_pos.x - e.pos.x).signum();
                            let hop = if (tick / 16).is_multiple_of(2) { 0.8 } else { -0.5 };
                            let probe = e.pos.x + dx * hop;
                            if has_support_floor(ss, probe, e.pos.y) {
                                e.pos.x = probe;
                            }
                        }
                    }
                    EnemyKind::HiPassDrone => {
                        let dx = player_pos.x - e.pos.x;
                        let target_vx = if dx.abs() > 5.5 {
                            dx.signum() * e.move_speed * time_scale
                        } else if dx.abs() < 3.0 {
                            -dx.signum() * e.move_speed * time_scale
                        } else {
                            0.0
                        };
                        e.vel.x = target_vx;
                        e.pos.x += e.vel.x * SIM_DT;
                    }
                    _ => {
                        let dx = player_pos.x - e.pos.x;
                        let dy = (player_pos.y - e.pos.y).abs();
                        if dx.abs() > 1.8 && dx.abs() < 12.0 && dy < 2.5 {
                            let dir = dx.signum();
                            let probe = e.pos.x + dir * (e.radius + 0.25);
                            if has_support_floor(ss, probe, e.pos.y) {
                                e.vel.x = dir * e.move_speed * time_scale;
                                e.pos.x += e.vel.x * SIM_DT;
                            }
                        }
                    }
                }
            }
        }
    }

    // Horizontal solid block / gate wall containment for moving enemies
    let e_aabb = game_data::WorldRect::new(
        [e.pos.x - e.radius, e.pos.y + 0.08],
        [e.pos.x + e.radius, e.pos.y + e.radius * 1.8],
    );
    for p in &ss.platforms {
        if p.broken || p.spec.kind == PlatformKind::OneWayLedge {
            continue;
        }
        if rect_overlaps_aabb(&e_aabb, &p.current_rect) {
            let cx = 0.5 * (p.current_rect.min[0] + p.current_rect.max[0]);
            if e.pos.x < cx {
                e.pos.x = p.current_rect.min[0] - e.radius;
                if matches!(e.behavior, EnemyBehaviorSpec::Patrol { .. }) {
                    e.patrol_dir = -1.0;
                }
            } else {
                e.pos.x = p.current_rect.max[0] + e.radius;
                if matches!(e.behavior, EnemyBehaviorSpec::Patrol { .. }) {
                    e.patrol_dir = 1.0;
                }
            }
        }
    }
    for sg in &ss.spectrum_gates {
        if sg.is_open {
            continue;
        }
        if rect_overlaps_aabb(&e_aabb, &sg.spec.rect) {
            let cx = 0.5 * (sg.spec.rect.min[0] + sg.spec.rect.max[0]);
            if e.pos.x < cx {
                e.pos.x = sg.spec.rect.min[0] - e.radius;
                e.patrol_dir = -1.0;
            } else {
                e.pos.x = sg.spec.rect.max[0] + e.radius;
                e.patrol_dir = 1.0;
            }
        }
    }

    // 2. Gravity & floor landing for non-hovering enemies
    if !is_hover {
        let prev_y = e.pos.y;
        e.vel.y = (e.vel.y - ss.gravity * SIM_DT).max(-22.0);
        e.pos.y += e.vel.y * SIM_DT;

        for p in &ss.platforms {
            if p.broken {
                continue;
            }
            if e.pos.x + e.radius > p.current_rect.min[0]
                && e.pos.x - e.radius < p.current_rect.max[0]
                && e.vel.y <= 0.0
                && prev_y >= p.current_rect.max[1] - 0.18
                && e.pos.y <= p.current_rect.max[1]
            {
                e.pos.y = p.current_rect.max[1];
                e.vel.y = 0.0;
            }
        }
        for bp in &ss.beat_platforms {
            if !bp.active {
                continue;
            }
            if e.pos.x + e.radius > bp.current_rect.min[0]
                && e.pos.x - e.radius < bp.current_rect.max[0]
                && e.vel.y <= 0.0
                && prev_y >= bp.current_rect.max[1] - 0.18
                && e.pos.y <= bp.current_rect.max[1]
            {
                e.pos.y = bp.current_rect.max[1];
                e.vel.y = 0.0;
            }
        }
        if e.pos.y < ss.min_platform_y - 6.0 {
            e.pos = e.spawn_pos;
            e.vel = Vec2::ZERO;
        }
    }
}

fn has_support_floor(ss: &SideScrollState, probe_x: f32, feet_y: f32) -> bool {
    for p in &ss.platforms {
        if p.broken {
            continue;
        }
        if probe_x >= p.current_rect.min[0]
            && probe_x <= p.current_rect.max[0]
            && (feet_y - p.current_rect.max[1]).abs() <= 0.35
        {
            return true;
        }
    }
    for bp in &ss.beat_platforms {
        if !bp.active {
            continue;
        }
        if probe_x >= bp.current_rect.min[0]
            && probe_x <= bp.current_rect.max[0]
            && (feet_y - bp.current_rect.max[1]).abs() <= 0.35
        {
            return true;
        }
    }
    false
}

/// Evaluates whether `BassGuard` absorbs or reflects an incoming `EnemyHazard`.
/// Returns `(absorbed, reflected)`.
pub(crate) fn evaluate_bass_guard_on_hazard(
    ss: &SideScrollState,
    player_pos: Vec2,
    hazard_pos: Vec2,
    is_projectile: bool,
) -> (bool, bool) {
    if !ss.bass_guard_active {
        return (false, false);
    }
    match ss.bass_guard_waveform {
        WaveformKind::Sawtooth | WaveformKind::SuperSaw | WaveformKind::HardSyncAcid => {
            if is_projectile && ss.bass_guard_ticks <= SAW_REFLECT_WINDOW_TICKS {
                (false, true)
            } else {
                let facing_hazard = (hazard_pos.x - player_pos.x) * ss.facing >= -0.35;
                (facing_hazard, false)
            }
        }
        WaveformKind::Square | WaveformKind::PwmSquare => {
            let facing_hazard = (hazard_pos.x - player_pos.x) * ss.facing >= -0.35;
            (facing_hazard, false)
        }
        WaveformKind::Sine | WaveformKind::TriangleSub | WaveformKind::Noise => (true, false),
    }
}

/// Evaluates spatial `WaveDefinition::trigger_bounds` encounters in 2.5D side-scrolling levels.
pub(crate) fn step_spatial_wave_triggers(world: &mut GameWorld) -> bool {
    let player_body = world
        .ecs
        .query::<&Player>()
        .iter(&world.ecs)
        .next()
        .map(|p| p.pos + Vec2::new(0.0, PLAYER_HEIGHT * 0.5))
        .unwrap_or(Vec2::ZERO);

    let waves_opt = world
        .ecs
        .resource::<SimState>()
        .active_level
        .as_ref()
        .map(|l| l.waves.clone());
    let Some(waves) = waves_opt else {
        return true;
    };

    let to_spawn: Vec<(usize, Vec<game_data::EnemySpawnSpec>)> = {
        let mut ss = world.ecs.resource_mut::<SideScrollState>();
        if !ss.enabled {
            return false;
        }
        let mut list = Vec::new();
        for (idx, wave) in waves.iter().enumerate() {
            let triggered = ss.triggered_waves.get(idx).copied().unwrap_or(false);
            if triggered {
                continue;
            }
            if let Some(bounds) = wave.trigger_bounds {
                if bounds.contains_point(player_body) {
                    if let Some(slot) = ss.triggered_waves.get_mut(idx) {
                        *slot = true;
                    }
                    list.push((idx, wave.enemies.clone()));
                }
            }
        }
        list
    };

    for (idx, enemies) in to_spawn {
        for spec in enemies {
            world.spawn_enemy_from_spec(&spec);
        }
        world.ecs.resource_mut::<SimState>().wave_index = (idx as u8).saturating_add(1);
    }

    let ss = world.ecs.resource::<SideScrollState>();
    ss.triggered_waves.iter().all(|&t| t)
}

#[inline]
pub(crate) fn point_to_player_body_distance(p: Vec2, player_feet: Vec2) -> f32 {
    let clamped_y = p
        .y
        .clamp(player_feet.y + 0.25, player_feet.y + PLAYER_HEIGHT - 0.25);
    p.distance(Vec2::new(player_feet.x, clamped_y))
}

#[allow(dead_code)]
#[inline]
pub(crate) fn _threshold_ref() -> f32 {
    NOISE_GATE_THRESHOLD
}
