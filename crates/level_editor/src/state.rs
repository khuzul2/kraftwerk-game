//! Persistent and transient editor state, coordinate transforms, hit-testing,
//! undo/redo history, and RON disk/playtest integration for `kraftwerk_editor`.

use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{Pos2, Rect};
use engine_core::RenderSnapshot;
use game_data::{
    EnemyCatalog, EnemyKind, EnemySpawnSpec, LevelDefinition, LevelRegistry, ObstacleKind,
    ObstaclePlacement, PickupPlacement, PylonPlacement, CratePlacement, SupplyDropKind,
    WaveDefinition, BiomeKind, DarkScale, StageReward,
};
use glam::Vec2;
use vector_render::{preview_snapshot_from_level, Isometric2To1};

pub const EDITOR_PIXELS_PER_UNIT: f32 = 44.0;
const MAX_UNDO_HISTORY: usize = 64;

/// Active placement or inspection tool in the level editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditorTool {
    Select,
    PlaceEntry,
    PlaceExit,
    PlaceEnemy(EnemyKind),
    PlaceObstacle(ObstacleKind),
    PlacePylon,
    PlaceCrate(SupplyDropKind),
    PlacePickup,
    Delete,
}

/// Center viewport projection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorViewMode {
    Isometric2To1,
    TopDownGrid,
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

        Ok(Self {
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
            view_mode: EditorViewMode::Isometric2To1,
            inspector_tab: InspectorTab::SelectedEntity,
            active_wave: None,
            selection: Selection::None,
            dragging: false,
            drag_undo_pushed: false,
            undo_drag_token: None,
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
        })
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
    /// for live 2:1 isometric `vector_render` previewing.
    pub fn build_preview_snapshot(&self) -> RenderSnapshot {
        preview_snapshot_from_level(&self.level, &self.enemies, self.active_wave)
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
        }
    }

    /// Snaps `world` to `grid_step` (when enabled) and clamps within arena boundaries.
    pub fn snap_and_clamp(&self, world: Vec2) -> Vec2 {
        let p = if self.snap_grid && self.grid_step > 0.0 {
            Vec2::new(
                (world.x / self.grid_step).round() * self.grid_step,
                (world.y / self.grid_step).round() * self.grid_step,
            )
        } else {
            world
        };
        let hx = self.level.arena_half_size[0].max(2.0);
        let hy = self.level.arena_half_size[1].max(2.0);
        Vec2::new(p.x.clamp(-hx, hx), p.y.clamp(-hy, hy))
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

        best_sel
    }

    /// Executes a primary click on the canvas according to the active `EditorTool`.
    pub fn apply_click_place(&mut self, world_pos: Vec2) {
        let pos = self.snap_and_clamp(world_pos);
        match self.tool {
            EditorTool::Select => {
                self.selection = self.hit_test(world_pos);
                self.dragging = self.selection != Selection::None;
                self.drag_undo_pushed = false;
                if self.selection != Selection::None {
                    self.inspector_tab = InspectorTab::SelectedEntity;
                }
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
        let pos = self.snap_and_clamp(world_pos);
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
        }
    }

    /// Loads a `.level.ron` file from disk into the editor.
    pub fn load_level_file(&mut self, path: &Path) {
        match LevelDefinition::load_from_path(path) {
            Ok(def) => {
                self.level = def;
                self.current_file = path.to_path_buf();
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.selection = Selection::None;
                self.active_wave = None;
                self.undo_drag_token = None;
                self.dirty = false;
                self.cam_world = Vec2::ZERO;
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
                self.cam_world = Vec2::ZERO;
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
        }],
        intel_enemies: "Custom Encounter".to_string(),
        intel_reward: "Playtest Arena".to_string(),
        dialogue: Vec::new(),
        reward: StageReward::default(),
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
}
