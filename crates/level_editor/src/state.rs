//! Persistent and transient editor state, coordinate transforms, hit-testing,
//! undo/redo history, and RON disk/playtest integration for `kraftwerk_editor`.

use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{Pos2, Rect};
use engine_core::{RenderSnapshot, SpectralMixState};
use game_data::{
    BeatPlatformKind, BeatPlatformSpec, BeatSubdiv, BiomeKind, CratePlacement, DarkScale,
    EnemyCatalog, EnemyKind, EnemySpawnSpec, LadderSpec, LevelDefinition, LevelRegistry,
    ObstacleKind, ObstaclePlacement, PadZoneKind, PadZoneSpec, PickupPlacement, PlatformKind,
    PlatformSpec, PylonPlacement, SpectrumBandTarget, SpectrumGateSpec, StagePerspective,
    StageReward, SupplyDropKind, VistaZoneSpec, WaveDefinition, WorldRect,
};
use glam::Vec2;
use vector_render::{
    preview_snapshot_from_level, Isometric2To1, SideScroll25D, SideScrollVisualState,
};

pub const EDITOR_PIXELS_PER_UNIT: f32 = 44.0;
const MAX_UNDO_HISTORY: usize = 64;

/// Active placement or inspection tool in the level editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditorTool {
    Select,
    DrawPlatform(PlatformKind),
    DrawLadder,
    DrawBeatPlatform(BeatPlatformKind),
    DrawPadZone(PadZoneKind),
    DrawSpectrumGate,
    DrawVistaZone,
    PlaceEntry,
    PlaceExit,
    PlaceEnemy(EnemyKind),
    PlaceObstacle(ObstacleKind),
    PlacePylon,
    PlaceCrate(SupplyDropKind),
    PlacePickup,
    Delete,
}

impl EditorTool {
    /// Returns `true` for click-and-drag box/ladder authoring tools.
    pub fn is_box_draw(self) -> bool {
        matches!(
            self,
            Self::DrawPlatform(_)
                | Self::DrawLadder
                | Self::DrawBeatPlatform(_)
                | Self::DrawPadZone(_)
                | Self::DrawSpectrumGate
                | Self::DrawVistaZone
        )
    }
}

/// Center viewport projection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorViewMode {
    Isometric2To1,
    TopDownGrid,
    SideScroll25D,
    OrthoSchematic,
}

impl EditorViewMode {
    /// Returns the default WYSIWYG mode for `perspective`.
    pub fn default_for_perspective(p: StagePerspective) -> Self {
        match p {
            StagePerspective::Isometric2To1 => Self::Isometric2To1,
            StagePerspective::SideScroll25D => Self::SideScroll25D,
        }
    }

    /// Returns the crisp 2D CAD grid mode for `perspective`.
    pub fn cad_for_perspective(p: StagePerspective) -> Self {
        match p {
            StagePerspective::Isometric2To1 => Self::TopDownGrid,
            StagePerspective::SideScroll25D => Self::OrthoSchematic,
        }
    }

    /// Toggles between live vector preview and CAD grid for `perspective`.
    pub fn toggled_for_perspective(self, p: StagePerspective) -> Self {
        match p {
            StagePerspective::Isometric2To1 => match self {
                Self::Isometric2To1 => Self::TopDownGrid,
                _ => Self::Isometric2To1,
            },
            StagePerspective::SideScroll25D => match self {
                Self::SideScroll25D => Self::OrthoSchematic,
                _ => Self::SideScroll25D,
            },
        }
    }

    /// Returns `true` when rendering live `vello` vector scenes beneath egui.
    pub fn is_live_vector(self) -> bool {
        matches!(self, Self::Isometric2To1 | Self::SideScroll25D)
    }
}

/// 8-handle resize gizmo anchor on a selected `WorldRect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
}

impl ResizeHandle {
    pub const ALL: [ResizeHandle; 8] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
    ];

    /// World-space handle anchor `(x, y)` on `rect`.
    pub fn world_pos(self, rect: &WorldRect) -> Vec2 {
        let cx = 0.5 * (rect.min[0] + rect.max[0]);
        let cy = 0.5 * (rect.min[1] + rect.max[1]);
        match self {
            Self::TopLeft => Vec2::new(rect.min[0], rect.max[1]),
            Self::TopRight => Vec2::new(rect.max[0], rect.max[1]),
            Self::BottomLeft => Vec2::new(rect.min[0], rect.min[1]),
            Self::BottomRight => Vec2::new(rect.max[0], rect.min[1]),
            Self::Top => Vec2::new(cx, rect.max[1]),
            Self::Bottom => Vec2::new(cx, rect.min[1]),
            Self::Left => Vec2::new(rect.min[0], cy),
            Self::Right => Vec2::new(rect.max[0], cy),
        }
    }
}

/// Right-hand inspector panel tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    SelectedEntity,
    LevelConfig,
    EnemyDefaults,
}

/// Currently selected entity inside the active level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    None,
    Entry,
    Exit,
    Enemy { wave: usize, index: usize },
    Obstacle(usize),
    Pylon(usize),
    Crate(usize),
    Pickup(usize),
    Platform(usize),
    Ladder(usize),
    BeatPlatform(usize),
    PadZone(usize),
    SpectrumGate(usize),
    VistaZone(usize),
    CameraBounds,
}

/// Complete mutable state of `kraftwerk_editor`.
pub struct EditorState {
    pub assets_dir: PathBuf,
    pub available_files: Vec<PathBuf>,
    pub current_file: PathBuf,
    pub level: LevelDefinition,
    pub enemies: EnemyCatalog,
    pub dirty: bool,
    pub enemies_dirty: bool,
    pub status_toast: Option<(String, f32)>,
    pub undo_stack: Vec<LevelDefinition>,
    pub redo_stack: Vec<LevelDefinition>,
    pub tool: EditorTool,
    pub view_mode: EditorViewMode,
    pub inspector_tab: InspectorTab,
    pub active_wave: Option<usize>,
    pub selection: Selection,
    pub dragging: bool,
    pub drag_undo_pushed: bool,
    pub undo_drag_token: Option<egui::Id>,
    pub drag_box_start: Option<Vec2>,
    pub drag_box_current: Option<Vec2>,
    pub active_resize_handle: Option<ResizeHandle>,
    pub drag_last_world: Option<Vec2>,
    pub editor_channel_mask: u8,
    pub editor_beat_step: u8,
    pub cam_world: Vec2,
    pub zoom: f32,
    pub snap_grid: bool,
    pub grid_step: f32,
    pub show_colliders: bool,
    pub show_ranges: bool,
    pub new_map_open: bool,
    pub new_map_name: String,
    pub save_as_open: bool,
    pub save_as_name: String,
    pub selected_obstacle_kind: ObstacleKind,
    pub selected_crate_drop: SupplyDropKind,
    pub selected_platform_kind: PlatformKind,
    pub selected_beat_platform_kind: BeatPlatformKind,
    pub selected_pad_zone_kind: PadZoneKind,
}

impl EditorState {
    /// Initializes the editor, resolving `assets/` and loading `initial_level` (or the first stage).
    pub fn new(initial_level: Option<&Path>) -> Result<Self, String> {
        let assets_dir =
            LevelRegistry::resolve_assets_dir().unwrap_or_else(|| PathBuf::from("assets"));
        let available_files = scan_level_files(&assets_dir);

        let enemies_path = assets_dir.join("config").join("enemies.ron");
        let enemies = if enemies_path.is_file() {
            EnemyCatalog::load_from_path(&enemies_path)?
        } else {
            EnemyCatalog::default()
        };

        let target_path = if let Some(p) = initial_level {
            if p.is_file() {
                p.to_path_buf()
            } else {
                let joined = assets_dir.join("levels").join(p);
                if joined.is_file() {
                    joined
                } else {
                    p.to_path_buf()
                }
            }
        } else {
            available_files
                .iter()
                .find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n == "stage_03_altbau_hinterhof.level.ron")
                })
                .cloned()
                .or_else(|| available_files.first().cloned())
                .unwrap_or_else(|| {
                    assets_dir
                        .join("levels")
                        .join("stage_03_altbau_hinterhof.level.ron")
                })
        };

        let level = if target_path.is_file() {
            LevelDefinition::load_from_path(&target_path)?
        } else {
            let reg = LevelRegistry::load_from_disk_or_embedded();
            reg.levels
                .iter()
                .find(|(name, _)| name == "stage_03_altbau_hinterhof.level.ron")
                .or_else(|| reg.levels.first())
                .map(|(_, def)| def.clone())
                .unwrap_or_else(|| blank_level_template("custom_stage"))
        };

        let init_view = EditorViewMode::default_for_perspective(level.perspective);
        let init_mask = level.initial_channel_mask;

        let mut state = Self {
            assets_dir,
            available_files,
            current_file: target_path,
            level,
            enemies,
            dirty: false,
            enemies_dirty: false,
            status_toast: None,
            undo_stack: Vec::with_capacity(MAX_UNDO_HISTORY),
            redo_stack: Vec::with_capacity(MAX_UNDO_HISTORY),
            tool: EditorTool::Select,
            view_mode: init_view,
            inspector_tab: InspectorTab::SelectedEntity,
            active_wave: None,
            selection: Selection::None,
            dragging: false,
            drag_undo_pushed: false,
            undo_drag_token: None,
            drag_box_start: None,
            drag_box_current: None,
            active_resize_handle: None,
            drag_last_world: None,
            editor_channel_mask: init_mask,
            editor_beat_step: 0,
            cam_world: Vec2::ZERO,
            zoom: 0.62,
            snap_grid: true,
            grid_step: 0.5,
            show_colliders: true,
            show_ranges: true,
            new_map_open: false,
            new_map_name: "custom_arena".to_string(),
            save_as_open: false,
            save_as_name: "custom_arena.level.ron".to_string(),
            selected_obstacle_kind: ObstacleKind::ConcretePillar,
            selected_crate_drop: SupplyDropKind::SignalShards(15),
            selected_platform_kind: PlatformKind::SolidBlock,
            selected_beat_platform_kind: BeatPlatformKind::KickPiston,
            selected_pad_zone_kind: PadZoneKind::HarmonicBridge,
        };
        state.fit_camera_to_level();
        Ok(state)
    }

    /// Sets a temporary status notification banner.
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), 3.5));
    }

    /// Advances toast timer by `dt` seconds.
    pub fn tick_toast(&mut self, dt: f32) {
        if let Some((_, ttl)) = &mut self.status_toast {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.status_toast = None;
            }
        }
    }

    /// Rescans `assets/levels/*.level.ron`.
    pub fn refresh_available_files(&mut self) {
        self.available_files = scan_level_files(&self.assets_dir);
    }

    /// Converts the active `LevelDefinition` and `EnemyCatalog` into a `RenderSnapshot`
    /// for live 2:1 isometric or 2.5D side-scrolling `vector_render` previewing, feeding
    /// the toolbar's live Musical Scrubbing Bar state.
    pub fn build_preview_snapshot(&self) -> RenderSnapshot {
        let mut snap = preview_snapshot_from_level(&self.level, &self.enemies, self.active_wave);
        let beat_step = self.editor_beat_step % 4;
        snap.clock.beat_in_bar = beat_step;
        snap.clock.sixteenth_index = u64::from(beat_step) * 4;
        snap.clock.beat_phase = 0.08;
        snap.clock.beat_pulse = 0.92;
        for (ch, active) in snap.spectrum.channel_active.iter_mut().enumerate().take(4) {
            *active = ((self.editor_channel_mask >> ch) & 1) != 0;
        }
        let ch_on = |idx: usize| -> f32 {
            if snap.spectrum.channel_active[idx] {
                0.42
            } else {
                0.0
            }
        };
        snap.spectrum.low = ch_on(1) + ch_on(3) * 0.65;
        snap.spectrum.mid = ch_on(2) + ch_on(3) * 0.45;
        snap.spectrum.high = ch_on(0) + ch_on(3) * 0.40;
        snap.spectrum.total_energy =
            (snap.spectrum.low + snap.spectrum.mid + snap.spectrum.high) * 0.50;
        snap.spectrum.mix_state = if snap.spectrum.total_energy < 0.25 {
            SpectralMixState::BreakdownStealth
        } else if snap.spectrum.low <= 0.85
            && snap.spectrum.mid <= 0.85
            && snap.spectrum.high <= 0.85
            && [snap.spectrum.low, snap.spectrum.mid, snap.spectrum.high]
                .into_iter()
                .filter(|&v| v >= 0.25)
                .count()
                >= 2
        {
            SpectralMixState::MasteredFlow
        } else {
            SpectralMixState::BreakdownStealth
        };
        snap
    }

    /// Builds a [`SideScrollVisualState`] driven by the editor's live Musical Scrubbing Bar.
    pub fn build_sidescroll_visual_state(&self) -> SideScrollVisualState {
        let snap = self.build_preview_snapshot();
        let beat = snap.clock.beat_in_bar;
        let beat_on = snap.spectrum.channel_active[3];
        let clank_parity = beat.is_multiple_of(2);

        let mut beat_platform_active = Vec::with_capacity(self.level.beat_platforms.len());
        let mut beat_platform_lifts = Vec::with_capacity(self.level.beat_platforms.len());
        for bp in &self.level.beat_platforms {
            let mask_ok = ((bp.active_beats_mask >> (beat % 4)) & 1) == 1;
            let active = match bp.kind {
                BeatPlatformKind::ClankAlternatingA => clank_parity,
                BeatPlatformKind::ClankAlternatingB => !clank_parity,
                BeatPlatformKind::Phasing => mask_ok,
                BeatPlatformKind::KickPiston => true,
            };
            let lift = if bp.kind == BeatPlatformKind::KickPiston && beat_on && mask_ok {
                bp.piston_lift
            } else {
                0.0
            };
            beat_platform_active.push(active);
            beat_platform_lifts.push(lift);
        }

        let mut gate_breach_progress = Vec::with_capacity(self.level.spectrum_gates.len());
        let mut gate_open = Vec::with_capacity(self.level.spectrum_gates.len());
        for gate in &self.level.spectrum_gates {
            let (val, matches) = match gate.target_band {
                SpectrumBandTarget::Low => (
                    snap.spectrum.low,
                    snap.spectrum.low >= gate.min_threshold
                        && gate.max_threshold.is_none_or(|m| snap.spectrum.low <= m),
                ),
                SpectrumBandTarget::Mid => (
                    snap.spectrum.mid,
                    snap.spectrum.mid >= gate.min_threshold
                        && gate.max_threshold.is_none_or(|m| snap.spectrum.mid <= m),
                ),
                SpectrumBandTarget::High => (
                    snap.spectrum.high,
                    snap.spectrum.high >= gate.min_threshold
                        && gate.max_threshold.is_none_or(|m| snap.spectrum.high <= m),
                ),
                SpectrumBandTarget::TotalEnergy => (
                    snap.spectrum.total_energy,
                    snap.spectrum.total_energy >= gate.min_threshold
                        && gate
                            .max_threshold
                            .is_none_or(|m| snap.spectrum.total_energy <= m),
                ),
                SpectrumBandTarget::MasteredFlow => {
                    let ok = snap.spectrum.mix_state == SpectralMixState::MasteredFlow;
                    (if ok { 1.0 } else { snap.spectrum.total_energy * 0.7 }, ok)
                }
            };
            let prog = if matches {
                1.0
            } else {
                (val / gate.min_threshold.max(0.05)).clamp(0.0, 0.95)
            };
            gate_breach_progress.push(prog);
            gate_open.push(matches);
        }

        SideScrollVisualState {
            scale: self.level.scale,
            beat_platform_active,
            beat_platform_lifts,
            gate_breach_progress,
            gate_open,
            time_secs: f32::from(beat) * 0.5,
            ..Default::default()
        }
    }

    /// Computes a physical-pixel `SideScroll25D` camera aligned to `canvas_rect_pts` at `ppp`.
    pub fn aligned_sidescroll_camera_hidpi(
        &self,
        full_viewport_px: Vec2,
        canvas_rect_pts: Rect,
        ppp: f32,
    ) -> SideScroll25D {
        let ppp = ppp.max(0.5);
        let vp_factor = (full_viewport_px.y.max(1.0) / 1080.0).clamp(0.35, 4.0);
        let scale_px = (EDITOR_PIXELS_PER_UNIT * self.zoom * ppp).max(1e-4);
        let canvas_center_px = canvas_rect_pts.center() * ppp;
        let ox = canvas_center_px.x - full_viewport_px.x * 0.5;
        let oy = canvas_center_px.y - full_viewport_px.y * 0.5;
        let shifted_cam = Vec2::new(
            self.cam_world.x - ox / scale_px,
            self.cam_world.y + oy / scale_px,
        );
        SideScroll25D::new(
            shifted_cam,
            self.zoom,
            (EDITOR_PIXELS_PER_UNIT * ppp) / vp_factor,
        )
    }

    /// Computes a physical-pixel `Isometric2To1` camera for `vector_render` over `full_viewport_px`
    /// given a logical-point `canvas_rect_pts` and `pixels_per_point` (`ppp`).
    pub fn aligned_iso_camera_hidpi(
        &self,
        full_viewport_px: Vec2,
        canvas_rect_pts: Rect,
        ppp: f32,
    ) -> Isometric2To1 {
        let ppp = ppp.max(0.5);
        let scale_px = (EDITOR_PIXELS_PER_UNIT * self.zoom * ppp).max(1e-4);
        let canvas_center_px = canvas_rect_pts.center() * ppp;
        let ox = canvas_center_px.x - full_viewport_px.x * 0.5;
        let oy = canvas_center_px.y - full_viewport_px.y * 0.5;
        let dx = (ox + 2.0 * oy) / (2.0 * scale_px);
        let dy = (2.0 * oy - ox) / (2.0 * scale_px);
        let shifted_cam = Vec2::new(self.cam_world.x - dx, self.cam_world.y - dy);
        Isometric2To1::new(shifted_cam, self.zoom * ppp, EDITOR_PIXELS_PER_UNIT)
    }

    /// Projects a ground-plane world coordinate `(x, y)` into canvas screen space.
    #[inline]
    pub fn world_to_canvas(&self, world: Vec2, canvas_rect: Rect) -> Pos2 {
        let scale = (EDITOR_PIXELS_PER_UNIT * self.zoom).max(1e-4);
        let cx = canvas_rect.center().x;
        let cy = canvas_rect.center().y;
        let dx = world.x - self.cam_world.x;
        let dy = world.y - self.cam_world.y;
        match self.view_mode {
            EditorViewMode::Isometric2To1 => {
                Pos2::new(cx + (dx - dy) * scale, cy + (dx + dy) * 0.5 * scale)
            }
            EditorViewMode::TopDownGrid => Pos2::new(cx + dx * scale, cy + dy * scale),
            EditorViewMode::SideScroll25D | EditorViewMode::OrthoSchematic => {
                Pos2::new(cx + dx * scale, cy - dy * scale)
            }
        }
    }

    /// Unprojects a canvas screen coordinate back into ground-plane world `(x, y)`.
    #[inline]
    pub fn canvas_to_world(&self, pos: Pos2, canvas_rect: Rect) -> Vec2 {
        let scale = (EDITOR_PIXELS_PER_UNIT * self.zoom).max(1e-4);
        let cx = canvas_rect.center().x;
        let cy = canvas_rect.center().y;
        match self.view_mode {
            EditorViewMode::Isometric2To1 => {
                let rx = (pos.x - cx) / scale;
                let ry = (pos.y - cy) / (0.5 * scale);
                let dx = 0.5 * (rx + ry);
                let dy = 0.5 * (ry - rx);
                Vec2::new(self.cam_world.x + dx, self.cam_world.y + dy)
            }
            EditorViewMode::TopDownGrid => Vec2::new(
                self.cam_world.x + (pos.x - cx) / scale,
                self.cam_world.y + (pos.y - cy) / scale,
            ),
            EditorViewMode::SideScroll25D | EditorViewMode::OrthoSchematic => Vec2::new(
                self.cam_world.x + (pos.x - cx) / scale,
                self.cam_world.y - (pos.y - cy) / scale,
            ),
        }
    }

    /// Pans `cam_world` so a canvas drag of `delta_px` shifts the world directly under the cursor.
    pub fn pan_by_screen_delta(&mut self, delta_px: Vec2) {
        let scale = (EDITOR_PIXELS_PER_UNIT * self.zoom).max(1e-4);
        match self.view_mode {
            EditorViewMode::Isometric2To1 => {
                let rx = delta_px.x / scale;
                let ry = delta_px.y / (0.5 * scale);
                self.cam_world.x -= 0.5 * (rx + ry);
                self.cam_world.y -= 0.5 * (ry - rx);
            }
            EditorViewMode::TopDownGrid => {
                self.cam_world -= delta_px / scale;
            }
            EditorViewMode::SideScroll25D | EditorViewMode::OrthoSchematic => {
                self.cam_world.x -= delta_px.x / scale;
                self.cam_world.y += delta_px.y / scale;
            }
        }
    }

    /// Returns the world-space `(min, max)` clamping bounds of the active level.
    pub fn world_bounds(&self) -> (Vec2, Vec2) {
        let mut min_x = -self.level.arena_half_size[0].max(2.0);
        let mut max_x = self.level.arena_half_size[0].max(2.0);
        let mut min_y = -self.level.arena_half_size[1].max(2.0);
        let mut max_y = self.level.arena_half_size[1].max(2.0);
        if let Some(cb) = self.level.camera_bounds {
            min_x = min_x.min(cb.min[0]);
            max_x = max_x.max(cb.max[0]);
            min_y = min_y.min(cb.min[1]);
            max_y = max_y.max(cb.max[1]);
        }
        (Vec2::new(min_x, min_y), Vec2::new(max_x, max_y))
    }

    /// Snaps `world` to `grid_step` (when enabled) and clamps within arena/camera boundaries.
    pub fn snap_and_clamp(&self, world: Vec2) -> Vec2 {
        let p = if self.snap_grid && self.grid_step > 0.0 {
            Vec2::new(
                (world.x / self.grid_step).round() * self.grid_step,
                (world.y / self.grid_step).round() * self.grid_step,
            )
        } else {
            world
        };
        let (bmin, bmax) = self.world_bounds();
        Vec2::new(p.x.clamp(bmin.x, bmax.x), p.y.clamp(bmin.y, bmax.y))
    }

    /// Centers `cam_world` and computes `zoom` so the entire level fits inside the center canvas.
    pub fn fit_camera_to_level(&mut self) {
        #[inline]
        fn expand_pt(min: &mut Vec2, max: &mut Vec2, p: [f32; 2]) {
            min.x = min.x.min(p[0]);
            min.y = min.y.min(p[1]);
            max.x = max.x.max(p[0]);
            max.y = max.y.max(p[1]);
        }
        #[inline]
        fn expand_rect(min: &mut Vec2, max: &mut Vec2, r: &WorldRect) {
            expand_pt(min, max, r.min);
            expand_pt(min, max, r.max);
        }

        let mut min = Vec2::splat(f32::MAX);
        let mut max = Vec2::splat(f32::MIN);

        expand_pt(&mut min, &mut max, self.level.entry_point);
        if let Some(exit) = self.level.exit_point {
            expand_pt(&mut min, &mut max, exit);
        }
        for plat in &self.level.platforms {
            expand_rect(&mut min, &mut max, &plat.rect);
            if plat.kind == PlatformKind::MovingRail {
                expand_pt(
                    &mut min,
                    &mut max,
                    [
                        plat.rect.min[0] + plat.end_offset[0],
                        plat.rect.min[1] + plat.end_offset[1],
                    ],
                );
                expand_pt(
                    &mut min,
                    &mut max,
                    [
                        plat.rect.max[0] + plat.end_offset[0],
                        plat.rect.max[1] + plat.end_offset[1],
                    ],
                );
            }
        }
        for lad in &self.level.ladders {
            expand_pt(&mut min, &mut max, [lad.x - 0.5, lad.y_min]);
            expand_pt(&mut min, &mut max, [lad.x + 0.5, lad.y_max]);
        }
        for bp in &self.level.beat_platforms {
            expand_rect(&mut min, &mut max, &bp.rect);
            if bp.kind == BeatPlatformKind::KickPiston && bp.piston_lift > 0.0 {
                expand_pt(
                    &mut min,
                    &mut max,
                    [bp.rect.max[0], bp.rect.max[1] + bp.piston_lift],
                );
            }
        }
        for pz in &self.level.pad_zones {
            expand_rect(&mut min, &mut max, &pz.rect);
        }
        for sg in &self.level.spectrum_gates {
            expand_rect(&mut min, &mut max, &sg.rect);
        }
        for vz in &self.level.vista_zones {
            expand_rect(&mut min, &mut max, &vz.trigger_rect);
        }
        for w in &self.level.waves {
            for e in &w.enemies {
                expand_pt(&mut min, &mut max, e.pos);
            }
        }
        for o in &self.level.obstacles {
            expand_pt(&mut min, &mut max, [o.pos[0] - o.radius, o.pos[1] - o.radius]);
            expand_pt(&mut min, &mut max, [o.pos[0] + o.radius, o.pos[1] + o.radius]);
        }
        for p in &self.level.pylons {
            expand_pt(&mut min, &mut max, p.pos);
        }
        for c in &self.level.crates {
            expand_pt(&mut min, &mut max, c.pos);
        }
        for pk in &self.level.pickups {
            expand_pt(&mut min, &mut max, pk.pos);
        }

        if self.level.perspective == StagePerspective::Isometric2To1 {
            let hx = self.level.arena_half_size[0];
            let hy = self.level.arena_half_size[1];
            expand_pt(&mut min, &mut max, [-hx, -hy]);
            expand_pt(&mut min, &mut max, [hx, hy]);
        } else if !min.x.is_finite() || max.x <= min.x {
            if let Some(cb) = self.level.camera_bounds {
                expand_rect(&mut min, &mut max, &cb);
            } else {
                let hx = self.level.arena_half_size[0];
                let hy = self.level.arena_half_size[1];
                expand_pt(&mut min, &mut max, [-hx, -hy]);
                expand_pt(&mut min, &mut max, [hx, hy]);
            }
        }

        if !min.x.is_finite() || !max.x.is_finite() {
            self.cam_world = Vec2::ZERO;
            self.zoom = 0.62;
            return;
        }

        self.cam_world = (min + max) * 0.5;
        let canvas_w = 750.0_f32;
        let canvas_h = 680.0_f32;
        if self.level.perspective == StagePerspective::SideScroll25D {
            let span_x = (max.x - min.x).max(6.0) * 1.10;
            let span_y = (max.y - min.y).max(4.0) * 1.25;
            let zoom_x = canvas_w / (span_x * EDITOR_PIXELS_PER_UNIT);
            let zoom_y = canvas_h / (span_y * EDITOR_PIXELS_PER_UNIT);
            self.zoom = zoom_x.min(zoom_y).clamp(0.25, 2.5);
        } else {
            let iso_span = ((max.x - min.x) + (max.y - min.y)).max(8.0) * 1.12;
            let zoom_x = canvas_w / (iso_span * EDITOR_PIXELS_PER_UNIT);
            let zoom_y = canvas_h / (iso_span * 0.5 * EDITOR_PIXELS_PER_UNIT);
            self.zoom = zoom_x.min(zoom_y).clamp(0.25, 2.5);
        }
    }

    /// Pushes a snapshot onto the undo stack (capped at 64) and clears redo history.
    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.level.clone());
        if self.undo_stack.len() > MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn clamp_active_wave(&mut self) {
        if let Some(w) = self.active_wave {
            if self.level.waves.is_empty() {
                self.active_wave = None;
            } else if w >= self.level.waves.len() {
                self.active_wave = Some(self.level.waves.len() - 1);
            }
        }
    }

    /// Restores the most recent undo snapshot.
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.level.clone());
            if self.redo_stack.len() > MAX_UNDO_HISTORY {
                self.redo_stack.remove(0);
            }
            self.level = prev;
            self.selection = Selection::None;
            self.undo_drag_token = None;
            self.clamp_active_wave();
            self.dirty = true;
            self.set_toast("Undid edit");
            true
        } else {
            false
        }
    }

    /// Re-applies the most recent undone snapshot.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.level.clone());
            if self.undo_stack.len() > MAX_UNDO_HISTORY {
                self.undo_stack.remove(0);
            }
            self.level = next;
            self.selection = Selection::None;
            self.undo_drag_token = None;
            self.clamp_active_wave();
            self.dirty = true;
            self.set_toast("Redid edit");
            true
        } else {
            false
        }
    }

    /// Returns the `WorldRect` of `selection` if it is a resizable box entity.
    pub fn selection_world_rect(&self, sel: Selection) -> Option<WorldRect> {
        match sel {
            Selection::Platform(i) => self.level.platforms.get(i).map(|p| p.rect),
            Selection::BeatPlatform(i) => self.level.beat_platforms.get(i).map(|b| b.rect),
            Selection::PadZone(i) => self.level.pad_zones.get(i).map(|z| z.rect),
            Selection::SpectrumGate(i) => self.level.spectrum_gates.get(i).map(|g| g.rect),
            Selection::VistaZone(i) => self.level.vista_zones.get(i).map(|v| v.trigger_rect),
            Selection::CameraBounds => self.level.camera_bounds,
            _ => None,
        }
    }

    fn set_selection_world_rect(&mut self, sel: Selection, rect: WorldRect) -> bool {
        match sel {
            Selection::Platform(i) => {
                if let Some(p) = self.level.platforms.get_mut(i) {
                    p.rect = rect;
                    return true;
                }
            }
            Selection::BeatPlatform(i) => {
                if let Some(b) = self.level.beat_platforms.get_mut(i) {
                    b.rect = rect;
                    return true;
                }
            }
            Selection::PadZone(i) => {
                if let Some(z) = self.level.pad_zones.get_mut(i) {
                    z.rect = rect;
                    return true;
                }
            }
            Selection::SpectrumGate(i) => {
                if let Some(g) = self.level.spectrum_gates.get_mut(i) {
                    g.rect = rect;
                    return true;
                }
            }
            Selection::VistaZone(i) => {
                if let Some(v) = self.level.vista_zones.get_mut(i) {
                    v.trigger_rect = rect;
                    return true;
                }
            }
            Selection::CameraBounds => {
                self.level.camera_bounds = Some(rect);
                return true;
            }
            _ => {}
        }
        false
    }

    /// Hit-tests the 8 resize handles of the currently selected `WorldRect`.
    pub fn hit_test_resize_handle(&self, pointer_px: Pos2, canvas_rect: Rect) -> Option<ResizeHandle> {
        let rect = self.selection_world_rect(self.selection)?;
        for handle in ResizeHandle::ALL {
            let hp = self.world_to_canvas(handle.world_pos(&rect), canvas_rect);
            if hp.distance(pointer_px) <= 10.0 {
                return Some(handle);
            }
        }
        None
    }

    /// Returns the closest selectable entity within click threshold of `world_pos`.
    pub fn hit_test(&self, world_pos: Vec2) -> Selection {
        let mut best_sel = Selection::None;
        let mut best_dist = f32::MAX;

        let mut check = |sel: Selection, pos: [f32; 2], radius: f32| {
            let d = world_pos.distance(Vec2::new(pos[0], pos[1]));
            let thresh = (radius + 0.32).max(0.72);
            if d <= thresh && d < best_dist {
                best_dist = d;
                best_sel = sel;
            }
        };

        check(Selection::Entry, self.level.entry_point, 0.55);
        if let Some(exit) = self.level.exit_point {
            check(Selection::Exit, exit, 0.75);
        }

        for (w_idx, wave) in self.level.waves.iter().enumerate() {
            if let Some(filter) = self.active_wave {
                if w_idx != filter {
                    continue;
                }
            }
            for (e_idx, spec) in wave.enemies.iter().enumerate() {
                let r = self.enemies.get(spec.kind).radius;
                check(
                    Selection::Enemy {
                        wave: w_idx,
                        index: e_idx,
                    },
                    spec.pos,
                    r,
                );
            }
        }

        for (idx, obs) in self.level.obstacles.iter().enumerate() {
            check(Selection::Obstacle(idx), obs.pos, obs.radius);
        }
        for (idx, pylon) in self.level.pylons.iter().enumerate() {
            check(Selection::Pylon(idx), pylon.pos, 0.6);
        }
        for (idx, c) in self.level.crates.iter().enumerate() {
            check(Selection::Crate(idx), c.pos, 0.58);
        }
        for (idx, p) in self.level.pickups.iter().enumerate() {
            check(Selection::Pickup(idx), p.pos, 0.5);
        }

        if best_sel != Selection::None {
            return best_sel;
        }

        // 2.5D Ladders & WorldRect geometry hit-test (front-to-back priority)
        for (idx, lad) in self.level.ladders.iter().enumerate().rev() {
            let hw = (lad.width * 0.5).max(0.45);
            if (world_pos.x - lad.x).abs() <= hw + 0.25
                && world_pos.y >= lad.y_min - 0.25
                && world_pos.y <= lad.y_max + 0.25
            {
                return Selection::Ladder(idx);
            }
        }
        for (idx, sg) in self.level.spectrum_gates.iter().enumerate().rev() {
            if rect_contains_padded(&sg.rect, world_pos, 0.25) {
                return Selection::SpectrumGate(idx);
            }
        }
        for (idx, bp) in self.level.beat_platforms.iter().enumerate().rev() {
            if rect_contains_padded(&bp.rect, world_pos, 0.22) {
                return Selection::BeatPlatform(idx);
            }
        }
        for (idx, plat) in self.level.platforms.iter().enumerate().rev() {
            if rect_contains_padded(&plat.rect, world_pos, 0.22) {
                return Selection::Platform(idx);
            }
        }
        for (idx, pz) in self.level.pad_zones.iter().enumerate().rev() {
            if rect_contains_padded(&pz.rect, world_pos, 0.2) {
                return Selection::PadZone(idx);
            }
        }
        for (idx, vz) in self.level.vista_zones.iter().enumerate().rev() {
            if rect_contains_padded(&vz.trigger_rect, world_pos, 0.15) {
                return Selection::VistaZone(idx);
            }
        }

        Selection::None
    }

    /// Starts a click-and-drag rectangle/ladder creation gesture.
    pub fn begin_drag_box(&mut self, world_pos: Vec2) {
        let p = self.snap_and_clamp(world_pos);
        self.drag_box_start = Some(p);
        self.drag_box_current = Some(p);
    }

    /// Updates an in-progress click-and-drag rectangle/ladder preview.
    pub fn update_drag_box(&mut self, world_pos: Vec2) {
        if self.drag_box_start.is_some() {
            self.drag_box_current = Some(self.snap_and_clamp(world_pos));
        }
    }

    /// Finalizes an in-progress click-and-drag box/ladder creation gesture.
    pub fn finish_drag_box(&mut self) {
        let (Some(start), Some(end)) = (self.drag_box_start.take(), self.drag_box_current.take())
        else {
            return;
        };

        let min_x = start.x.min(end.x);
        let mut max_x = start.x.max(end.x);
        let min_y = start.y.min(end.y);
        let mut max_y = start.y.max(end.y);

        match self.tool {
            EditorTool::DrawLadder => {
                if max_y - min_y < 1.0 {
                    max_y = min_y + 3.0;
                }
                self.push_undo();
                self.level.ladders.push(LadderSpec {
                    x: start.x,
                    y_min: min_y,
                    y_max: max_y,
                    width: 0.9,
                });
                self.selection = Selection::Ladder(self.level.ladders.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::DrawPlatform(kind) => {
                if max_x - min_x < 0.5 {
                    max_x = min_x + 4.0;
                }
                if max_y - min_y < 0.4 {
                    max_y = min_y + if kind == PlatformKind::OneWayLedge { 0.5 } else { 1.0 };
                }
                self.push_undo();
                self.level.platforms.push(PlatformSpec {
                    rect: WorldRect::new([min_x, min_y], [max_x, max_y]),
                    kind,
                    depth_z: 1.0,
                    end_offset: if kind == PlatformKind::MovingRail {
                        [4.0, 0.0]
                    } else {
                        [0.0, 0.0]
                    },
                    cycle_bars: 2,
                });
                self.selection = Selection::Platform(self.level.platforms.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::DrawBeatPlatform(kind) => {
                if max_x - min_x < 0.5 {
                    max_x = min_x + 3.0;
                }
                if max_y - min_y < 0.4 {
                    max_y = min_y + 0.6;
                }
                self.push_undo();
                self.level.beat_platforms.push(BeatPlatformSpec {
                    rect: WorldRect::new([min_x, min_y], [max_x, max_y]),
                    kind,
                    active_beats_mask: 0b0000_1111,
                    subdivision: BeatSubdiv::Quarter,
                    piston_lift: if kind == BeatPlatformKind::KickPiston {
                        2.5
                    } else {
                        0.0
                    },
                    one_way: false,
                });
                self.selection = Selection::BeatPlatform(self.level.beat_platforms.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::DrawPadZone(kind) => {
                if max_x - min_x < 0.5 {
                    max_x = min_x + 4.0;
                }
                if max_y - min_y < 0.4 {
                    max_y = min_y
                        + if kind == PadZoneKind::ThermalUpdraft {
                            5.0
                        } else {
                            0.5
                        };
                }
                self.push_undo();
                self.level.pad_zones.push(PadZoneSpec {
                    rect: WorldRect::new([min_x, min_y], [max_x, max_y]),
                    kind,
                    lift_force: if kind == PadZoneKind::ThermalUpdraft {
                        18.0
                    } else {
                        0.0
                    },
                    min_cutoff_hz: if kind == PadZoneKind::SkyStep {
                        1200.0
                    } else {
                        0.0
                    },
                });
                self.selection = Selection::PadZone(self.level.pad_zones.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::DrawSpectrumGate => {
                if max_x - min_x < 0.5 {
                    max_x = min_x + 1.0;
                }
                if max_y - min_y < 0.5 {
                    max_y = min_y + 4.0;
                }
                self.push_undo();
                self.level.spectrum_gates.push(SpectrumGateSpec {
                    rect: WorldRect::new([min_x, min_y], [max_x, max_y]),
                    target_band: SpectrumBandTarget::TotalEnergy,
                    min_threshold: 0.30,
                    max_threshold: None,
                    sustain_secs: 0.4,
                    stay_open_once_breached: true,
                    label: "SPECTRUM GATE".to_string(),
                });
                self.selection = Selection::SpectrumGate(self.level.spectrum_gates.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::DrawVistaZone => {
                let mut vx_min = min_x;
                if max_x - min_x < 0.5 {
                    vx_min -= 3.0;
                    max_x += 3.0;
                }
                if max_y - min_y < 0.5 {
                    max_y = min_y + 4.0;
                }
                self.push_undo();
                self.level.vista_zones.push(VistaZoneSpec {
                    trigger_rect: WorldRect::new([vx_min, min_y], [max_x, max_y]),
                    zoom_scale: 0.65,
                });
                self.selection = Selection::VistaZone(self.level.vista_zones.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            _ => {}
        }
    }

    /// Resizes the selected `WorldRect` via one of its 8 handles, enforcing a `0.5 m` minimum span.
    pub fn resize_selected_by_handle(&mut self, handle: ResizeHandle, world_pos: Vec2) {
        let Some(mut rect) = self.selection_world_rect(self.selection) else {
            return;
        };
        let p = self.snap_and_clamp(world_pos);
        const MIN_SPAN: f32 = 0.5;
        let prev = rect;

        match handle {
            ResizeHandle::TopLeft => {
                rect.min[0] = p.x.min(rect.max[0] - MIN_SPAN);
                rect.max[1] = p.y.max(rect.min[1] + MIN_SPAN);
            }
            ResizeHandle::TopRight => {
                rect.max[0] = p.x.max(rect.min[0] + MIN_SPAN);
                rect.max[1] = p.y.max(rect.min[1] + MIN_SPAN);
            }
            ResizeHandle::BottomLeft => {
                rect.min[0] = p.x.min(rect.max[0] - MIN_SPAN);
                rect.min[1] = p.y.min(rect.max[1] - MIN_SPAN);
            }
            ResizeHandle::BottomRight => {
                rect.max[0] = p.x.max(rect.min[0] + MIN_SPAN);
                rect.min[1] = p.y.min(rect.max[1] - MIN_SPAN);
            }
            ResizeHandle::Top => {
                rect.max[1] = p.y.max(rect.min[1] + MIN_SPAN);
            }
            ResizeHandle::Bottom => {
                rect.min[1] = p.y.min(rect.max[1] - MIN_SPAN);
            }
            ResizeHandle::Left => {
                rect.min[0] = p.x.min(rect.max[0] - MIN_SPAN);
            }
            ResizeHandle::Right => {
                rect.max[0] = p.x.max(rect.min[0] + MIN_SPAN);
            }
        }
        if rect != prev {
            if !self.drag_undo_pushed {
                self.push_undo();
                self.drag_undo_pushed = true;
            }
            self.set_selection_world_rect(self.selection, rect);
            self.dirty = true;
        }
    }

    /// Executes a primary click on the canvas according to the active `EditorTool`.
    pub fn apply_click_place(&mut self, world_pos: Vec2) {
        let pos = self.snap_and_clamp(world_pos);
        match self.tool {
            EditorTool::Select => {
                self.selection = self.hit_test(world_pos);
                self.dragging = self.selection != Selection::None;
                self.drag_undo_pushed = false;
                self.drag_last_world = Some(pos);
                if self.selection != Selection::None {
                    self.inspector_tab = InspectorTab::SelectedEntity;
                }
            }
            EditorTool::DrawPlatform(_)
            | EditorTool::DrawLadder
            | EditorTool::DrawBeatPlatform(_)
            | EditorTool::DrawPadZone(_)
            | EditorTool::DrawSpectrumGate
            | EditorTool::DrawVistaZone => {
                self.begin_drag_box(world_pos);
            }
            EditorTool::PlaceEntry => {
                self.push_undo();
                self.level.entry_point = [pos.x, pos.y];
                self.selection = Selection::Entry;
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlaceExit => {
                self.push_undo();
                self.level.exit_point = Some([pos.x, pos.y]);
                self.selection = Selection::Exit;
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlaceEnemy(kind) => {
                self.push_undo();
                if self.level.waves.is_empty() {
                    self.level.waves.push(WaveDefinition::default());
                }
                let wave_idx = self
                    .active_wave
                    .unwrap_or(0)
                    .min(self.level.waves.len().saturating_sub(1));
                self.level.waves[wave_idx]
                    .enemies
                    .push(EnemySpawnSpec::new(kind, [pos.x, pos.y]));
                let index = self.level.waves[wave_idx].enemies.len() - 1;
                self.selection = Selection::Enemy {
                    wave: wave_idx,
                    index,
                };
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlaceObstacle(kind) => {
                self.push_undo();
                let radius = match kind {
                    ObstacleKind::ConcretePillar => 0.9,
                    ObstacleKind::SpaetiBollard => 0.75,
                    ObstacleKind::UBahnBeam => 0.9,
                };
                self.level.obstacles.push(ObstaclePlacement {
                    kind,
                    pos: [pos.x, pos.y],
                    radius,
                });
                self.selection = Selection::Obstacle(self.level.obstacles.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlacePylon => {
                self.push_undo();
                self.level
                    .pylons
                    .push(PylonPlacement { pos: [pos.x, pos.y] });
                self.selection = Selection::Pylon(self.level.pylons.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlaceCrate(drop) => {
                self.push_undo();
                self.level.crates.push(CratePlacement {
                    pos: [pos.x, pos.y],
                    hp: 20.0,
                    drop,
                });
                self.selection = Selection::Crate(self.level.crates.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::PlacePickup => {
                self.push_undo();
                self.level.pickups.push(PickupPlacement {
                    pos: [pos.x, pos.y],
                    cartridge_index: 0,
                    label: "Signal Patch".to_string(),
                });
                self.selection = Selection::Pickup(self.level.pickups.len() - 1);
                self.inspector_tab = InspectorTab::SelectedEntity;
                self.dirty = true;
            }
            EditorTool::Delete => {
                let hit = self.hit_test(world_pos);
                if hit != Selection::None {
                    self.selection = hit;
                    self.delete_selected();
                }
            }
        }
    }

    /// Moves the currently selected entity to `world_pos` (snapped & clamped).
    pub fn drag_selected_to(&mut self, world_pos: Vec2) {
        if self.selection == Selection::None {
            return;
        }
        if let Some(handle) = self.active_resize_handle {
            self.resize_selected_by_handle(handle, world_pos);
            return;
        }
        let pos = self.snap_and_clamp(world_pos);

        if let Some(mut rect) = self.selection_world_rect(self.selection) {
            let prev_w = self.drag_last_world.unwrap_or(pos);
            let delta = pos - prev_w;
            if delta.length_squared() < 1e-6 {
                return;
            }
            self.drag_last_world = Some(pos);
            let w = rect.max[0] - rect.min[0];
            let h = rect.max[1] - rect.min[1];
            if self.selection == Selection::CameraBounds {
                rect.min[0] += delta.x;
                rect.max[0] = rect.min[0] + w;
                rect.min[1] += delta.y;
                rect.max[1] = rect.min[1] + h;
            } else {
                let (bmin, bmax) = self.world_bounds();
                let new_min_x = (rect.min[0] + delta.x).clamp(bmin.x, (bmax.x - w).max(bmin.x));
                let new_min_y = (rect.min[1] + delta.y).clamp(bmin.y, (bmax.y - h).max(bmin.y));
                rect.min[0] = new_min_x;
                rect.max[0] = new_min_x + w;
                rect.min[1] = new_min_y;
                rect.max[1] = new_min_y + h;
            }
            if !self.drag_undo_pushed {
                self.push_undo();
                self.drag_undo_pushed = true;
            }
            self.set_selection_world_rect(self.selection, rect);
            self.dirty = true;
            return;
        }

        if let Selection::Ladder(i) = self.selection {
            let prev_w = self.drag_last_world.unwrap_or(pos);
            let delta = pos - prev_w;
            if delta.length_squared() < 1e-6 {
                return;
            }
            self.drag_last_world = Some(pos);
            if i < self.level.ladders.len() {
                if !self.drag_undo_pushed {
                    self.push_undo();
                    self.drag_undo_pushed = true;
                }
                if let Some(lad) = self.level.ladders.get_mut(i) {
                    lad.x += delta.x;
                    lad.y_min += delta.y;
                    lad.y_max += delta.y;
                    self.dirty = true;
                }
            }
            return;
        }

        let new_pos = [pos.x, pos.y];

        let changed = match self.selection {
            Selection::None => false,
            Selection::Entry => self.level.entry_point != new_pos,
            Selection::Exit => self.level.exit_point.is_some_and(|p| p != new_pos),
            Selection::Enemy { wave, index } => self
                .level
                .waves
                .get(wave)
                .and_then(|w| w.enemies.get(index))
                .is_some_and(|e| e.pos != new_pos),
            Selection::Obstacle(i) => self.level.obstacles.get(i).is_some_and(|o| o.pos != new_pos),
            Selection::Pylon(i) => self.level.pylons.get(i).is_some_and(|p| p.pos != new_pos),
            Selection::Crate(i) => self.level.crates.get(i).is_some_and(|c| c.pos != new_pos),
            Selection::Pickup(i) => self.level.pickups.get(i).is_some_and(|p| p.pos != new_pos),
            Selection::Platform(_)
            | Selection::Ladder(_)
            | Selection::BeatPlatform(_)
            | Selection::PadZone(_)
            | Selection::SpectrumGate(_)
            | Selection::VistaZone(_)
            | Selection::CameraBounds => false,
        };
        if !changed {
            return;
        }

        if !self.drag_undo_pushed {
            self.push_undo();
            self.drag_undo_pushed = true;
        }

        match self.selection {
            Selection::None => {}
            Selection::Entry => self.level.entry_point = new_pos,
            Selection::Exit => self.level.exit_point = Some(new_pos),
            Selection::Enemy { wave, index } => {
                if let Some(e) = self
                    .level
                    .waves
                    .get_mut(wave)
                    .and_then(|w| w.enemies.get_mut(index))
                {
                    e.pos = new_pos;
                }
            }
            Selection::Obstacle(i) => {
                if let Some(o) = self.level.obstacles.get_mut(i) {
                    o.pos = new_pos;
                }
            }
            Selection::Pylon(i) => {
                if let Some(p) = self.level.pylons.get_mut(i) {
                    p.pos = new_pos;
                }
            }
            Selection::Crate(i) => {
                if let Some(c) = self.level.crates.get_mut(i) {
                    c.pos = new_pos;
                }
            }
            Selection::Pickup(i) => {
                if let Some(p) = self.level.pickups.get_mut(i) {
                    p.pos = new_pos;
                }
            }
            Selection::Platform(_)
            | Selection::Ladder(_)
            | Selection::BeatPlatform(_)
            | Selection::PadZone(_)
            | Selection::SpectrumGate(_)
            | Selection::VistaZone(_)
            | Selection::CameraBounds => {}
        }
        self.dirty = true;
    }

    /// Deletes the currently selected entity (except `Entry`, which is mandatory).
    pub fn delete_selected(&mut self) {
        match self.selection {
            Selection::None => {}
            Selection::Entry => {
                self.set_toast("Entry point cannot be deleted — drag or place to move it");
            }
            Selection::Exit => {
                self.push_undo();
                self.level.exit_point = None;
                self.selection = Selection::None;
                self.dirty = true;
            }
            Selection::Enemy { wave, index } => {
                if self
                    .level
                    .waves
                    .get(wave)
                    .is_some_and(|w| index < w.enemies.len())
                {
                    self.push_undo();
                    self.level.waves[wave].enemies.remove(index);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Obstacle(i) => {
                if i < self.level.obstacles.len() {
                    self.push_undo();
                    self.level.obstacles.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Pylon(i) => {
                if i < self.level.pylons.len() {
                    self.push_undo();
                    self.level.pylons.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Crate(i) => {
                if i < self.level.crates.len() {
                    self.push_undo();
                    self.level.crates.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Pickup(i) => {
                if i < self.level.pickups.len() {
                    self.push_undo();
                    self.level.pickups.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Platform(i) => {
                if i < self.level.platforms.len() {
                    self.push_undo();
                    self.level.platforms.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::Ladder(i) => {
                if i < self.level.ladders.len() {
                    self.push_undo();
                    self.level.ladders.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::BeatPlatform(i) => {
                if i < self.level.beat_platforms.len() {
                    self.push_undo();
                    self.level.beat_platforms.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::PadZone(i) => {
                if i < self.level.pad_zones.len() {
                    self.push_undo();
                    self.level.pad_zones.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::SpectrumGate(i) => {
                if i < self.level.spectrum_gates.len() {
                    self.push_undo();
                    self.level.spectrum_gates.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::VistaZone(i) => {
                if i < self.level.vista_zones.len() {
                    self.push_undo();
                    self.level.vista_zones.remove(i);
                    self.selection = Selection::None;
                    self.dirty = true;
                }
            }
            Selection::CameraBounds => {
                self.push_undo();
                self.level.camera_bounds = None;
                self.selection = Selection::None;
                self.dirty = true;
            }
        }
    }

    /// Loads a `.level.ron` file from disk into the editor.
    pub fn load_level_file(&mut self, path: &Path) {
        match LevelDefinition::load_from_path(path) {
            Ok(def) => {
                self.view_mode = EditorViewMode::default_for_perspective(def.perspective);
                self.editor_channel_mask = def.initial_channel_mask;
                self.level = def;
                self.current_file = path.to_path_buf();
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.selection = Selection::None;
                self.active_wave = None;
                self.undo_drag_token = None;
                self.drag_box_start = None;
                self.drag_box_current = None;
                self.active_resize_handle = None;
                self.dirty = false;
                self.fit_camera_to_level();
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("level");
                self.set_toast(format!("Loaded {name}"));
            }
            Err(e) => self.set_toast(format!("Load error: {e}")),
        }
    }

    /// Saves `self.level` back to `self.current_file`.
    pub fn save_current_level(&mut self) -> bool {
        match self.level.save_to_path(&self.current_file) {
            Ok(()) => {
                self.dirty = false;
                self.refresh_available_files();
                let name = self
                    .current_file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("level.ron");
                self.set_toast(format!("Saved {name}"));
                true
            }
            Err(e) => {
                self.set_toast(format!("Save error: {e}"));
                false
            }
        }
    }

    /// Saves `self.level` to `assets/levels/<filename>`.
    pub fn save_level_as(&mut self, filename: &str) -> bool {
        let clean = ensure_level_ron_ext(filename);
        let dest = self.assets_dir.join("levels").join(&clean);
        self.level.id = clean.trim_end_matches(".level.ron").to_string();
        match self.level.save_to_path(&dest) {
            Ok(()) => {
                self.current_file = dest;
                self.dirty = false;
                self.refresh_available_files();
                self.set_toast(format!("Saved as {clean}"));
                true
            }
            Err(e) => {
                self.set_toast(format!("Save As error: {e}"));
                false
            }
        }
    }

    /// Saves `self.enemies` to `assets/config/enemies.ron`.
    pub fn save_enemy_catalog(&mut self) -> bool {
        let dest = self.assets_dir.join("config").join("enemies.ron");
        match self.enemies.save_to_path(&dest) {
            Ok(()) => {
                self.enemies_dirty = false;
                self.set_toast("Saved config/enemies.ron");
                true
            }
            Err(e) => {
                self.set_toast(format!("Save enemies.ron error: {e}"));
                false
            }
        }
    }

    /// Creates a clean new `.level.ron` file, saves it, and opens it.
    pub fn create_new_level(&mut self, filename: &str) -> bool {
        let clean = ensure_level_ron_ext(filename);
        let id = clean.trim_end_matches(".level.ron").to_string();
        let dest = self.assets_dir.join("levels").join(&clean);
        let new_def = blank_level_template(&id);
        match new_def.save_to_path(&dest) {
            Ok(()) => {
                self.level = new_def;
                self.current_file = dest;
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.selection = Selection::None;
                self.active_wave = None;
                self.undo_drag_token = None;
                self.dirty = false;
                self.fit_camera_to_level();
                self.refresh_available_files();
                self.set_toast(format!("Created {clean}"));
                true
            }
            Err(e) => {
                self.set_toast(format!("Create error: {e}"));
                false
            }
        }
    }

    /// Saves the current level (and `enemies.ron` if modified) and spawns `kraftwerk.exe --level <current_file>`.
    pub fn launch_playtest(&mut self) {
        if self.enemies_dirty && !self.save_enemy_catalog() {
            return;
        }
        if !self.save_current_level() {
            return;
        }
        if let Some(exe_path) = resolve_game_executable() {
            match Command::new(&exe_path)
                .arg("--level")
                .arg(&self.current_file)
                .spawn()
            {
                Ok(_) => self.set_toast(format!(
                    "Launched playtest: {}",
                    self.current_file
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("level")
                )),
                Err(e) => self.set_toast(format!("Failed to launch playtest: {e}")),
            }
        } else {
            self.set_toast("kraftwerk.exe not found — build app_runner first");
        }
    }
}

fn rect_contains_padded(r: &WorldRect, p: Vec2, pad: f32) -> bool {
    p.x >= r.min[0] - pad
        && p.x <= r.max[0] + pad
        && p.y >= r.min[1] - pad
        && p.y <= r.max[1] + pad
}

fn ensure_level_ron_ext(raw: &str) -> String {
    let base = raw
        .trim()
        .split(['/', '\\'])
        .next_back()
        .and_then(|seg| Path::new(seg).file_name())
        .and_then(|os| os.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .unwrap_or("custom_stage");
    if base.ends_with(".level.ron") {
        base.to_string()
    } else if base.ends_with(".ron") {
        format!("{}.level.ron", base.trim_end_matches(".ron"))
    } else {
        format!("{base}.level.ron")
    }
}

fn scan_level_files(assets_dir: &Path) -> Vec<PathBuf> {
    let levels_dir = assets_dir.join("levels");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&levels_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".level.ron"))
            {
                out.push(path);
            }
        }
    }
    out.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    out
}

fn resolve_game_executable() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "kraftwerk.exe"
    } else {
        "kraftwerk"
    };
    let mut candidates = Vec::new();
    if let Ok(curr) = std::env::current_exe() {
        if let Some(dir) = curr.parent() {
            candidates.push(dir.join(bin_name));
        }
    }
    candidates.push(PathBuf::from("target/x86_64-pc-windows-gnullvm/release").join(bin_name));
    candidates.push(PathBuf::from("target/x86_64-pc-windows-gnullvm/debug").join(bin_name));
    candidates.push(PathBuf::from("target/release").join(bin_name));
    candidates.push(PathBuf::from("target/debug").join(bin_name));
    candidates.into_iter().find(|p| p.is_file())
}

fn blank_level_template(id: &str) -> LevelDefinition {
    LevelDefinition {
        id: id.to_string(),
        zone_id: game_data::Act1ZoneId::Stage1SpaetiRain,
        stage_number: None,
        display_name: id.to_uppercase().replace('_', " "),
        subtitle: "Custom Berlin synth arena.".to_string(),
        biome: BiomeKind::SpaetiStreet,
        bpm: 128.0,
        root_midi: 57,
        scale: DarkScale::Hirajoshi,
        rain_level: 0.35,
        arena_half_size: [12.5, 8.5],
        entry_point: [-8.0, 0.0],
        exit_point: Some([10.5, 0.0]),
        studio_markers: None,
        rail_surge: None,
        obstacles: vec![ObstaclePlacement {
            kind: ObstacleKind::ConcretePillar,
            pos: [0.0, 0.0],
            radius: 0.9,
        }],
        pylons: Vec::new(),
        crates: Vec::new(),
        pickups: Vec::new(),
        waves: vec![WaveDefinition {
            enemies: vec![
                EnemySpawnSpec::new(EnemyKind::GroundHum, [5.0, -2.5]),
                EnemySpawnSpec::new(EnemyKind::StaticGlitch, [5.0, 2.5]),
            ],
            trigger_bounds: None,
        }],
        intel_enemies: "Custom Encounter".to_string(),
        intel_reward: "Playtest Arena".to_string(),
        dialogue: Vec::new(),
        reward: StageReward::default(),
        perspective: Default::default(),
        camera_bounds: None,
        gravity: 34.0,
        parallax_theme: Default::default(),
        initial_channel_mask: 0b0000_1111,
        platforms: Vec::new(),
        ladders: Vec::new(),
        beat_platforms: Vec::new(),
        pad_zones: Vec::new(),
        spectrum_gates: Vec::new(),
        vista_zones: Vec::new(),
    }
}

/// Human-readable display label and signature RGB accent for each `EnemyKind`.
pub fn enemy_visual_meta(kind: EnemyKind) -> (&'static str, [u8; 3]) {
    match kind {
        EnemyKind::SoundcheckDummy => ("Soundcheck Dummy", [140, 220, 230]),
        EnemyKind::GroundHum => ("Ground Hum", [255, 158, 44]),
        EnemyKind::StaticGlitch => ("Static Glitch", [255, 42, 133]),
        EnemyKind::NoiseGateTurret => ("Noise-Gate Turret", [255, 108, 44]),
        EnemyKind::SubGolemBouncer => ("Sub-Golem Bouncer", [146, 108, 255]),
        EnemyKind::HiPassDrone => ("Hi-Pass Drone", [0, 245, 212]),
        EnemyKind::FeedbackSwarmer => ("Feedback Swarmer", [255, 214, 72]),
        EnemyKind::PhaseLinker => ("Phase Linker", [176, 128, 255]),
        EnemyKind::RadiatorWardenMidBoss => ("Radiator Warden", [255, 84, 52]),
        EnemyKind::EvictionTransformerBoss => ("Eviction Transformer", [255, 42, 133]),
        EnemyKind::CapacitorTower => ("Capacitor Tower", [61, 245, 156]),
    }
}

/// All 10 combat & boss enemy archetypes in brush display order.
pub const COMBAT_ENEMY_KINDS: [EnemyKind; 10] = [
    EnemyKind::GroundHum,
    EnemyKind::StaticGlitch,
    EnemyKind::FeedbackSwarmer,
    EnemyKind::NoiseGateTurret,
    EnemyKind::HiPassDrone,
    EnemyKind::SubGolemBouncer,
    EnemyKind::PhaseLinker,
    EnemyKind::CapacitorTower,
    EnemyKind::RadiatorWardenMidBoss,
    EnemyKind::EvictionTransformerBoss,
];

/// All 9 `DarkScale` presets for dropdown selection.
pub const ALL_DARK_SCALES: [DarkScale; 9] = [
    DarkScale::Hirajoshi,
    DarkScale::Aeolian,
    DarkScale::MinorPentatonic,
    DarkScale::Dorian,
    DarkScale::Phrygian,
    DarkScale::PhrygianDominant,
    DarkScale::Locrian,
    DarkScale::InSen,
    DarkScale::HarmonicMinor,
];

#[cfg(test)]
mod tests {
    use super::*;
    use vector_render::Projection25D;

    #[test]
    fn coordinate_roundtrip_iso_and_topdown() {
        let mut state = EditorState::new(None).expect("editor state initializes");
        state.cam_world = Vec2::new(1.5, -2.25);
        state.zoom = 1.15;
        let canvas_rect = Rect::from_min_max(Pos2::new(230.0, 40.0), Pos2::new(1140.0, 860.0));
        let full_vp = Vec2::new(1440.0, 860.0);

        let points = [
            Vec2::ZERO,
            Vec2::new(4.5, -3.25),
            Vec2::new(-9.0, 6.75),
            Vec2::new(11.2, 7.8),
        ];

        for mode in [EditorViewMode::Isometric2To1, EditorViewMode::TopDownGrid] {
            state.view_mode = mode;
            for p in points {
                let c = state.world_to_canvas(p, canvas_rect);
                let recovered = state.canvas_to_world(c, canvas_rect);
                assert!(
                    (recovered - p).length() < 1e-4,
                    "{mode:?} round-trip mismatch: {p:?} -> {c:?} -> {recovered:?}"
                );
            }
        }

        // Verify aligned_iso_camera_hidpi aligns world points with canvas_rect-based world_to_canvas
        state.view_mode = EditorViewMode::Isometric2To1;
        let aligned_iso = state.aligned_iso_camera_hidpi(full_vp, canvas_rect, 1.0);
        for p in points {
            let proj = aligned_iso.project(glam::Vec3::new(p.x, p.y, 0.0), full_vp);
            let canvas_p = state.world_to_canvas(p, canvas_rect);
            assert!(
                (proj.x - canvas_p.x).abs() < 1e-3 && (proj.y - canvas_p.y).abs() < 1e-3,
                "Iso/overlay alignment mismatch for {p:?}: iso=({}, {}), canvas=({}, {})",
                proj.x,
                proj.y,
                canvas_p.x,
                canvas_p.y
            );
        }

        // Verify HiDPI alignment at 1.5x scale factor
        let ppp = 1.5_f32;
        let full_vp_px = full_vp * ppp;
        let aligned_hidpi = state.aligned_iso_camera_hidpi(full_vp_px, canvas_rect, ppp);
        for p in points {
            let proj_px = aligned_hidpi.project(glam::Vec3::new(p.x, p.y, 0.0), full_vp_px);
            let canvas_p = state.world_to_canvas(p, canvas_rect);
            assert!(
                (proj_px.x - canvas_p.x * ppp).abs() < 1e-2
                    && (proj_px.y - canvas_p.y * ppp).abs() < 1e-2,
                "HiDPI iso/overlay mismatch for {p:?}: iso=({}, {}), expected=({}, {})",
                proj_px.x,
                proj_px.y,
                canvas_p.x * ppp,
                canvas_p.y * ppp
            );
        }
    }

    #[test]
    fn ensure_level_ron_ext_strips_path_traversal() {
        assert_eq!(ensure_level_ron_ext("my_map"), "my_map.level.ron");
        assert_eq!(ensure_level_ron_ext("my_map.ron"), "my_map.level.ron");
        assert_eq!(ensure_level_ron_ext("my_map.level.ron"), "my_map.level.ron");
        assert_eq!(ensure_level_ron_ext("../../etc/passwd"), "passwd.level.ron");
        assert_eq!(
            ensure_level_ron_ext("..\\..\\secret\\arena.level.ron"),
            "arena.level.ron"
        );
        assert_eq!(ensure_level_ron_ext(".."), "custom_stage.level.ron");
        assert_eq!(ensure_level_ron_ext("   "), "custom_stage.level.ron");
        assert_eq!(ensure_level_ron_ext("sub/../"), "custom_stage.level.ron");
    }

    #[test]
    fn active_wave_clamps_on_undo_and_redo() {
        let mut state = EditorState::new(None).expect("editor state initializes");
        state.level = blank_level_template("test_wave_clamp");
        state.undo_stack.clear();
        state.redo_stack.clear();
        assert_eq!(state.level.waves.len(), 1);

        // Add a second wave and select it
        state.push_undo();
        state.level.waves.push(WaveDefinition::default());
        state.active_wave = Some(1);

        // Undo reverts to 1 wave -> active_wave must clamp to Some(0)
        assert!(state.undo());
        assert_eq!(state.level.waves.len(), 1);
        assert_eq!(state.active_wave, Some(0));

        // Redo restores 2 waves; active_wave remains valid Some(0)
        assert!(state.redo());
        assert_eq!(state.level.waves.len(), 2);
        assert_eq!(state.active_wave, Some(0));

        // If waves becomes empty on undo, active_wave clears to None
        state.push_undo();
        state.level.waves.clear();
        state.push_undo();
        state.level.waves.push(WaveDefinition::default());
        state.active_wave = Some(0);
        assert!(state.undo());
        assert!(state.level.waves.is_empty());
        assert_eq!(state.active_wave, None);
    }

    #[test]
    fn place_override_undo_redo_and_ron_roundtrip() {
        let mut state = EditorState::new(None).expect("editor state initializes");
        state.level = blank_level_template("test_editor_roundtrip");
        state.undo_stack.clear();
        state.redo_stack.clear();
        state.active_wave = Some(0);

        // Place Entry
        state.tool = EditorTool::PlaceEntry;
        state.apply_click_place(Vec2::new(-7.0, 1.5));
        assert_eq!(state.level.entry_point, [-7.0, 1.5]);

        // Place Exit
        state.tool = EditorTool::PlaceExit;
        state.apply_click_place(Vec2::new(9.5, -1.0));
        assert_eq!(state.level.exit_point, Some([9.5, -1.0]));

        // Place Enemy with custom HP and Shield overrides
        state.tool = EditorTool::PlaceEnemy(EnemyKind::SubGolemBouncer);
        state.apply_click_place(Vec2::new(3.0, 2.0));
        let sel = state.selection;
        let Selection::Enemy { wave, index } = sel else {
            panic!("Expected enemy selection");
        };
        state.push_undo();
        {
            let spec = &mut state.level.waves[wave].enemies[index];
            spec.hp_override = Some(320.0);
            spec.shield_override = Some(175.0);
            spec.custom_tag = Some("ELITE_BOUNCER".to_string());
        }

        // Place Obstacle
        let prev_obs_len = state.level.obstacles.len();
        state.tool = EditorTool::PlaceObstacle(ObstacleKind::UBahnBeam);
        state.apply_click_place(Vec2::new(-1.0, -2.0));
        assert_eq!(state.level.obstacles.len(), prev_obs_len + 1);

        // Undo obstacle placement, then redo it
        assert!(state.undo());
        assert_eq!(state.level.obstacles.len(), prev_obs_len);
        assert!(state.redo());
        assert_eq!(state.level.obstacles.len(), prev_obs_len + 1);

        // Save to temp RON file and reload
        let tmp_path = std::env::temp_dir().join("kraftwerk_editor_test_roundtrip.level.ron");
        state.current_file = tmp_path.clone();
        assert!(state.save_current_level());
        assert!(!state.dirty);

        let reloaded = LevelDefinition::load_from_path(&tmp_path).expect("reload temp RON");
        assert_eq!(reloaded.entry_point, [-7.0, 1.5]);
        assert_eq!(reloaded.exit_point, Some([9.5, -1.0]));
        let placed_enemy = &reloaded.waves[wave].enemies[index];
        assert_eq!(placed_enemy.kind, EnemyKind::SubGolemBouncer);
        assert_eq!(placed_enemy.hp_override, Some(320.0));
        assert_eq!(placed_enemy.shield_override, Some(175.0));
        assert_eq!(placed_enemy.custom_tag.as_deref(), Some("ELITE_BOUNCER"));
        assert_eq!(reloaded.obstacles.len(), prev_obs_len + 1);
        assert_eq!(reloaded.obstacles.last().unwrap().kind, ObstacleKind::UBahnBeam);

        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn sidescroll_box_drag_8handle_resize_and_anechoic_roundtrip() {
        let anechoic_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/levels/anechoic_chamber.level.ron");
        let mut state = EditorState::new(Some(&anechoic_path))
            .expect("editor loads anechoic_chamber.level.ron cleanly");
        assert_eq!(state.level.perspective, StagePerspective::SideScroll25D);
        assert_eq!(state.view_mode, EditorViewMode::SideScroll25D);

        // 1. Verify SideScroll25D & OrthoSchematic coordinate round-trip + HiDPI alignment
        let canvas_rect = Rect::from_min_max(Pos2::new(230.0, 40.0), Pos2::new(1140.0, 860.0));
        let full_vp = Vec2::new(1440.0, 860.0);
        let ppp = 1.5_f32;
        let aligned_ss = state.aligned_sidescroll_camera_hidpi(full_vp * ppp, canvas_rect, ppp);
        for p in [Vec2::ZERO, Vec2::new(-12.5, 3.0), Vec2::new(18.0, -1.5)] {
            let c = state.world_to_canvas(p, canvas_rect);
            let rec = state.canvas_to_world(c, canvas_rect);
            assert!((rec - p).length() < 1e-4);
            let proj = aligned_ss.project_ground(p, full_vp * ppp);
            assert!(
                (proj.x as f32 - c.x * ppp).abs() < 1e-2
                    && (proj.y as f32 - c.y * ppp).abs() < 1e-2,
                "HiDPI sidescroll alignment mismatch for {p:?}"
            );
        }

        // 2. Drag-box creation for Platform & Ladder
        let orig_plats = state.level.platforms.len();
        state.tool = EditorTool::DrawPlatform(PlatformKind::OneWayLedge);
        state.begin_drag_box(Vec2::new(-4.0, 2.0));
        state.update_drag_box(Vec2::new(2.0, 2.5));
        state.finish_drag_box();
        assert_eq!(state.level.platforms.len(), orig_plats + 1);
        assert_eq!(state.selection, Selection::Platform(orig_plats));
        let created_rect = state.level.platforms[orig_plats].rect;
        assert!((created_rect.width() - 6.0).abs() < 1e-4);

        // 3. 8-Handle Resize + Undo/Redo
        state.drag_undo_pushed = false;
        state.resize_selected_by_handle(ResizeHandle::TopRight, Vec2::new(4.0, 3.5));
        let resized = state.level.platforms[orig_plats].rect;
        assert!((resized.max[0] - 4.0).abs() < 1e-4);
        assert!((resized.max[1] - 3.5).abs() < 1e-4);

        assert!(state.undo());
        assert_eq!(state.level.platforms[orig_plats].rect, created_rect);
        assert!(state.redo());
        assert_eq!(state.level.platforms[orig_plats].rect, resized);

        // 4. Musical scrubbing bar updates BeatPlatform active state & SpectrumGate state
        state.editor_channel_mask = 0b0000_0000;
        let vis_muted = state.build_sidescroll_visual_state();
        assert!(!vis_muted.gate_open[0]);
        state.editor_channel_mask = 0b0000_1111;
        let vis_on = state.build_sidescroll_visual_state();
        assert!(vis_on.gate_open[0]);

        // 5. Save/reload round-trip on temp file
        let tmp_path = std::env::temp_dir().join("kraftwerk_anechoic_roundtrip.level.ron");
        state.current_file = tmp_path.clone();
        assert!(state.save_current_level());
        let reloaded = LevelDefinition::load_from_path(&tmp_path).expect("reload anechoic RON");
        assert_eq!(reloaded.platforms.len(), orig_plats + 1);
        assert_eq!(reloaded.perspective, StagePerspective::SideScroll25D);
        let _ = std::fs::remove_file(&tmp_path);

        // 6. Auto-fit camera & moved WorldRect bounds clamping
        state.fit_camera_to_level();
        assert!(state.zoom >= 0.25 && state.zoom <= 0.55);
        state.selection = Selection::Platform(orig_plats);
        state.drag_last_world = Some(Vec2::ZERO);
        state.drag_selected_to(Vec2::new(200.0, 200.0));
        let (bmin, bmax) = state.world_bounds();
        let clamped_rect = state.level.platforms[orig_plats].rect;
        assert!(clamped_rect.min[0] >= bmin.x - 1e-4 && clamped_rect.max[0] <= bmax.x + 1e-4);
        assert!(clamped_rect.min[1] >= bmin.y - 1e-4 && clamped_rect.max[1] <= bmax.y + 1e-4);
    }
}
