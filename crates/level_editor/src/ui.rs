//! Dark-Berlin IDE `egui 0.38` UI, interactive 2:1 Isometric & Top-Down CAD overlays,
//! and 3-tab Entity / Level / `enemies.ron` Inspector for `kraftwerk_editor`.

use egui::epaint::PathStroke;
use egui::{
    Align2, Button, Color32, ComboBox, Context, CornerRadius, DragValue, FontId, Frame, Key,
    Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui,
    Vec2 as EguiVec2, Window,
};
use game_data::{
    AoiPaletteId, BiomeKind, DrumInstrument, EnemyKind, EnemySpawnSpec, ObstacleKind,
    OwnedDialogueBeat, RailSurgeConfig, SupplyDropKind, WaveDefinition, WaveformKind,
};
use glam::Vec2;

use crate::state::{
    enemy_visual_meta, EditorState, EditorTool, EditorViewMode, InspectorTab, Selection,
    ALL_DARK_SCALES, COMBAT_ENEMY_KINDS, EDITOR_PIXELS_PER_UNIT,
};

pub const BG_INK: Color32 = Color32::from_rgb(11, 13, 20); // #0B0D14
pub const BG_SLATE: Color32 = Color32::from_rgb(18, 22, 36); // #121624
pub const BG_CANVAS_TOPDOWN: Color32 = Color32::from_rgb(13, 16, 27); // #0D101B
pub const PANEL_BORDER: Color32 = Color32::from_rgb(42, 48, 64); // #2A3040
pub const NEON_CYAN: Color32 = Color32::from_rgb(0, 245, 212); // #00F5D4
pub const ACID_MAGENTA: Color32 = Color32::from_rgb(255, 42, 133); // #FF2A85
pub const SODIUM_AMBER: Color32 = Color32::from_rgb(255, 158, 44); // #FF9E2C
pub const BATTERY_GREEN: Color32 = Color32::from_rgb(61, 245, 156); // #3DF59C
pub const TEXT_LIGHT: Color32 = Color32::from_rgb(228, 234, 244);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 150, 174);

/// Applies KRAFTWERK's dark-Berlin IDE visual theme once per frame/context.
pub fn apply_editor_theme(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals.dark_mode = true;
    style.visuals.window_fill = BG_SLATE;
    style.visuals.panel_fill = BG_INK;
    style.visuals.extreme_bg_color = Color32::from_rgb(8, 10, 16);
    style.visuals.faint_bg_color = Color32::from_rgb(24, 29, 46);
    style.visuals.window_stroke = Stroke::new(1.0, PANEL_BORDER);
    style.visuals.widgets.noninteractive.bg_fill = BG_SLATE;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_LIGHT);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(23, 28, 44);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_LIGHT);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(31, 39, 60);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, NEON_CYAN);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(16, 52, 58);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, NEON_CYAN);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0, 245, 212, 48);
    style.visuals.selection.stroke = Stroke::new(1.0, NEON_CYAN);
    style.spacing.item_spacing = EguiVec2::new(6.0, 5.0);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Builds the complete editor UI and returns the center viewport [`Rect`].
pub fn build_editor_ui(ui: &mut Ui, state: &mut EditorState) -> Rect {
    let ctx = ui.ctx().clone();
    apply_editor_theme(&ctx);
    handle_shortcuts(&ctx, state);

    draw_top_toolbar(ui, state);
    draw_left_panel(ui, state);
    draw_right_inspector(ui, state);
    let canvas_rect = draw_center_viewport(ui, state);
    draw_modals(&ctx, state);

    if !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input() {
        state.undo_drag_token = None;
    }

    canvas_rect
}

fn handle_shortcuts(ctx: &Context, state: &mut EditorState) {
    let wants_kbd = ctx.egui_wants_keyboard_input();
    ctx.input(|i| {
        if i.modifiers.ctrl && i.key_pressed(Key::S) {
            state.save_current_level();
        }
        if !wants_kbd {
            if i.modifiers.ctrl && i.key_pressed(Key::Z) {
                if i.modifiers.shift {
                    state.redo();
                } else {
                    state.undo();
                }
            }
            if i.modifiers.ctrl && i.key_pressed(Key::Y) {
                state.redo();
            }
            if i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace) {
                state.delete_selected();
            }
            if i.key_pressed(Key::V) {
                state.tool = EditorTool::Select;
            }
            if i.key_pressed(Key::G) {
                state.snap_grid = !state.snap_grid;
            }
            if i.key_pressed(Key::Tab) {
                state.view_mode = match state.view_mode {
                    EditorViewMode::Isometric2To1 => EditorViewMode::TopDownGrid,
                    EditorViewMode::TopDownGrid => EditorViewMode::Isometric2To1,
                };
            }
        }
    });
}

fn draw_top_toolbar(ui: &mut Ui, state: &mut EditorState) {
    egui::Panel::top("editor_toolbar")
        .exact_size(40.0)
        .frame(
            Frame::new()
                .fill(BG_INK)
                .inner_margin(Margin::symmetric(8, 6))
                .stroke(Stroke::new(1.0, PANEL_BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new("KRAFTWERK // ED")
                        .color(NEON_CYAN)
                        .strong()
                        .size(12.5),
                );
                ui.separator();

                if ui.button("NEW").on_hover_text("Create a new .level.ron map").clicked() {
                    state.new_map_open = true;
                }
                if ui.button("RELOAD").on_hover_text("Reload current .level.ron from disk").clicked() {
                    let path = state.current_file.clone();
                    state.load_level_file(&path);
                }

                let save_label = if state.dirty {
                    RichText::new("SAVE*").color(SODIUM_AMBER).strong()
                } else {
                    RichText::new("SAVE").color(TEXT_LIGHT)
                };
                if ui
                    .button(save_label)
                    .on_hover_text("Save current level [Ctrl+S]")
                    .clicked()
                {
                    state.save_current_level();
                }

                if ui.button("SAVE AS").on_hover_text("Save level under a new filename").clicked() {
                    state.save_as_name = state
                        .current_file
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("custom_stage.level.ron")
                        .to_string();
                    state.save_as_open = true;
                }

                ui.separator();
                if ui
                    .add_enabled(!state.undo_stack.is_empty(), Button::new("UNDO"))
                    .on_hover_text("Undo last edit [Ctrl+Z]")
                    .clicked()
                {
                    state.undo();
                }
                if ui
                    .add_enabled(!state.redo_stack.is_empty(), Button::new("REDO"))
                    .on_hover_text("Redo edit [Ctrl+Y / Ctrl+Shift+Z]")
                    .clicked()
                {
                    state.redo();
                }

                ui.separator();
                let iso_active = state.view_mode == EditorViewMode::Isometric2To1;
                if ui
                    .selectable_label(iso_active, "2:1 ISO")
                    .on_hover_text("Live 2:1 Isometric Berlin vector preview [Tab]")
                    .clicked()
                {
                    state.view_mode = EditorViewMode::Isometric2To1;
                }
                if ui
                    .selectable_label(!iso_active, "TOP-DOWN")
                    .on_hover_text("Crisp top-down CAD grid view [Tab]")
                    .clicked()
                {
                    state.view_mode = EditorViewMode::TopDownGrid;
                }

                ui.separator();
                ui.checkbox(&mut state.snap_grid, "Snap")
                    .on_hover_text("Toggle 0.5m grid snap [G]");
                ui.checkbox(&mut state.show_colliders, "Colliders")
                    .on_hover_text("Show collision radius overlays");
                ui.checkbox(&mut state.show_ranges, "Ranges")
                    .on_hover_text("Show pylon EMP & tether range rings");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let play_btn = Button::new(
                        RichText::new("[>] PLAYTEST MAP")
                            .color(BG_INK)
                            .strong()
                            .size(12.0),
                    )
                    .fill(BATTERY_GREEN)
                    .stroke(Stroke::new(1.0, NEON_CYAN));
                    if ui
                        .add(play_btn)
                        .on_hover_text("Save level (+ enemies.ron if dirty) and launch kraftwerk.exe")
                        .clicked()
                    {
                        state.launch_playtest();
                    }
                });
            });
        });
}

fn draw_left_panel(ui: &mut Ui, state: &mut EditorState) {
    egui::Panel::left("editor_left_panel")
        .exact_size(230.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(BG_INK)
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, PANEL_BORDER)),
        )
        .show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // 1. Map Browser
                section_header(ui, "MAPS (assets/levels)");
                Frame::new()
                    .fill(BG_SLATE)
                    .stroke(Stroke::new(1.0, PANEL_BORDER))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .id_salt("map_browser_scroll")
                            .max_height(88.0)
                            .show(ui, |ui| {
                                let files = state.available_files.clone();
                                for path in files {
                                    let label = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("level.ron")
                                        .trim_end_matches(".level.ron");
                                    let selected = path == state.current_file;
                                    let resp = ui.selectable_label(
                                        selected,
                                        RichText::new(label).size(11.5).color(if selected {
                                            NEON_CYAN
                                        } else {
                                            TEXT_LIGHT
                                        }),
                                    );
                                    if resp.clicked() && !selected {
                                        state.load_level_file(&path);
                                    }
                                }
                            });
                    });

                ui.add_space(6.0);
                // 2. Wave Bar
                section_header(ui, "WAVES");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(state.active_wave.is_none(), "ALL")
                        .clicked()
                    {
                        state.active_wave = None;
                    }
                    let wave_count = state.level.waves.len();
                    for i in 0..wave_count {
                        let lbl = format!("W{}", i + 1);
                        if ui
                            .selectable_label(state.active_wave == Some(i), lbl)
                            .clicked()
                        {
                            state.active_wave = Some(i);
                        }
                    }
                    if ui.small_button("+").on_hover_text("Add wave").clicked() {
                        state.push_undo();
                        state.level.waves.push(WaveDefinition::default());
                        state.active_wave = Some(state.level.waves.len() - 1);
                        state.dirty = true;
                    }
                    if ui
                        .add_enabled(wave_count > 1, Button::new("-").small())
                        .on_hover_text("Remove last/active wave")
                        .clicked()
                    {
                        state.push_undo();
                        let rm = state.active_wave.unwrap_or(wave_count - 1).min(wave_count - 1);
                        state.level.waves.remove(rm);
                        if let Some(aw) = state.active_wave {
                            if aw >= state.level.waves.len() {
                                state.active_wave = Some(state.level.waves.len() - 1);
                            }
                        }
                        state.selection = Selection::None;
                        state.dirty = true;
                    }
                });

                ui.add_space(5.0);
                // 3. Placement Tools
                section_header(ui, "TOOLS");
                ui.horizontal_wrapped(|ui| {
                    tool_btn(ui, state, EditorTool::Select, "Select", "Select & drag entities [V] (RMB quick-click returns here)");
                    tool_btn(ui, state, EditorTool::PlaceEntry, "Entry", "Place player entry spawn point");
                    tool_btn(ui, state, EditorTool::PlaceExit, "Exit", "Place stage exit portal");
                    tool_btn(ui, state, EditorTool::PlacePylon, "Pylon", "Place EMP Voltage Pylon (4.5m blast)");
                    tool_btn(ui, state, EditorTool::PlacePickup, "Pickup", "Place Cartridge pickup");
                    tool_btn(ui, state, EditorTool::Delete, "Delete", "Click entity to delete [Del]");
                });

                ui.add_space(4.0);
                // Cover Obstacle selector + brush
                ui.horizontal(|ui| {
                    let cover_tool = EditorTool::PlaceObstacle(state.selected_obstacle_kind);
                    let active = matches!(state.tool, EditorTool::PlaceObstacle(_));
                    if ui
                        .selectable_label(
                            active,
                            RichText::new("Cover").color(if active { NEON_CYAN } else { TEXT_LIGHT }),
                        )
                        .clicked()
                    {
                        state.tool = cover_tool;
                    }
                    ComboBox::from_id_salt("tool_obstacle_kind")
                        .width(136.0)
                        .selected_text(obstacle_label(state.selected_obstacle_kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                ObstacleKind::ConcretePillar,
                                ObstacleKind::SpaetiBollard,
                                ObstacleKind::UBahnBeam,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut state.selected_obstacle_kind,
                                        kind,
                                        obstacle_label(kind),
                                    )
                                    .clicked()
                                {
                                    state.tool = EditorTool::PlaceObstacle(kind);
                                }
                            }
                        });
                });

                // Supply Crate selector + brush
                ui.horizontal(|ui| {
                    let active = matches!(state.tool, EditorTool::PlaceCrate(_));
                    if ui
                        .selectable_label(
                            active,
                            RichText::new("Crate").color(if active { SODIUM_AMBER } else { TEXT_LIGHT }),
                        )
                        .clicked()
                    {
                        state.tool = EditorTool::PlaceCrate(state.selected_crate_drop);
                    }
                    ComboBox::from_id_salt("tool_crate_drop")
                        .width(136.0)
                        .selected_text(crate_drop_short(state.selected_crate_drop))
                        .show_ui(ui, |ui| {
                            for drop in [
                                SupplyDropKind::SignalShards(15),
                                SupplyDropKind::BatteryHp(28.0),
                                SupplyDropKind::CryoHeatVent,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut state.selected_crate_drop,
                                        drop,
                                        crate_drop_short(drop),
                                    )
                                    .clicked()
                                {
                                    state.tool = EditorTool::PlaceCrate(drop);
                                }
                            }
                        });
                });

                ui.add_space(5.0);
                // 4. Enemy Brush List (10 Combat/Boss + Soundcheck Dummy) — Compact 2-Column Chip Grid
                section_header(ui, "ENEMY BRUSHES");
                let all_kinds: Vec<EnemyKind> = COMBAT_ENEMY_KINDS
                    .iter()
                    .copied()
                    .chain(std::iter::once(EnemyKind::SoundcheckDummy))
                    .collect();
                egui::Grid::new("enemy_brush_grid")
                    .num_columns(2)
                    .spacing([4.0, 4.0])
                    .show(ui, |ui| {
                        for (idx, &kind) in all_kinds.iter().enumerate() {
                            let (full_label, rgb) = enemy_visual_meta(kind);
                            let short_label = enemy_short_chip_name(kind);
                            let base = state.enemies.get(kind);
                            let active = state.tool == EditorTool::PlaceEnemy(kind);
                            let badge_col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);

                            let (chip_rect, chip_resp) = ui.allocate_exact_size(
                                EguiVec2::new(105.0, 28.0),
                                Sense::click(),
                            );
                            let painter = ui.painter();
                            let bg = if active {
                                Color32::from_rgb(20, 44, 52)
                            } else if chip_resp.hovered() {
                                Color32::from_rgb(28, 35, 54)
                            } else {
                                BG_SLATE
                            };
                            let border = if active {
                                NEON_CYAN
                            } else if chip_resp.hovered() {
                                badge_col
                            } else {
                                PANEL_BORDER
                            };
                            painter.rect(
                                chip_rect,
                                CornerRadius::same(3),
                                bg,
                                Stroke::new(if active { 1.4 } else { 1.0 }, border),
                                StrokeKind::Inside,
                            );
                            painter.circle_filled(
                                Pos2::new(chip_rect.left() + 8.5, chip_rect.top() + 9.0),
                                3.8,
                                badge_col,
                            );
                            painter.text(
                                Pos2::new(chip_rect.left() + 16.0, chip_rect.top() + 9.0),
                                Align2::LEFT_CENTER,
                                short_label,
                                FontId::monospace(9.5),
                                if active { NEON_CYAN } else { TEXT_LIGHT },
                            );
                            painter.text(
                                Pos2::new(chip_rect.left() + 16.0, chip_rect.bottom() - 7.0),
                                Align2::LEFT_CENTER,
                                format!("HP {:.0}", base.max_hp),
                                FontId::monospace(8.0),
                                TEXT_MUTED,
                            );
                            if chip_resp
                                .on_hover_text(format!(
                                    "{full_label} — HP {:.0} | Shield {:.0} | Gate {:.0}",
                                    base.max_hp, base.max_shield, base.gate_threshold
                                ))
                                .clicked()
                            {
                                state.tool = EditorTool::PlaceEnemy(kind);
                            }
                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });
}

fn draw_center_viewport(ui: &mut Ui, state: &mut EditorState) -> Rect {
    let panel_frame = match state.view_mode {
        EditorViewMode::Isometric2To1 => Frame::NONE,
        EditorViewMode::TopDownGrid => Frame::new().fill(BG_CANVAS_TOPDOWN),
    };

    let mut canvas_rect = Rect::NOTHING;
    egui::CentralPanel::default()
        .frame(panel_frame)
        .show(ui, |ui| {
            let avail = ui.available_size();
            let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
            canvas_rect = rect;

            // Mouse zoom & pan & placement
            if resp.hovered() {
                let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 0.1 {
                    let factor = (1.0 + scroll_y * 0.0018).clamp(0.75, 1.35);
                    state.zoom = (state.zoom * factor).clamp(0.35, 3.0);
                }
            }

            if resp.dragged_by(egui::PointerButton::Middle)
                || resp.dragged_by(egui::PointerButton::Secondary)
            {
                let d = resp.drag_delta();
                state.pan_by_screen_delta(Vec2::new(d.x, d.y));
            }

            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            if primary_pressed && resp.hovered() {
                if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                    let world_pos = state.canvas_to_world(pos, rect);
                    state.apply_click_place(world_pos);
                }
            } else if resp.dragged_by(egui::PointerButton::Primary) {
                if state.tool == EditorTool::Select && state.dragging {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let world_pos = state.canvas_to_world(pos, rect);
                        state.drag_selected_to(world_pos);
                    }
                }
            } else if resp.drag_stopped_by(egui::PointerButton::Primary)
                || ui.input(|i| i.pointer.primary_released())
            {
                state.dragging = false;
                state.drag_undo_pushed = false;
            }

            if resp.clicked_by(egui::PointerButton::Secondary) {
                state.tool = EditorTool::Select;
            }

            let painter = ui.painter_at(rect);

            if state.view_mode == EditorViewMode::TopDownGrid {
                draw_topdown_arena(&painter, state, rect);
            }

            draw_shared_overlays(&painter, state, rect, resp.hover_pos());
        });

    canvas_rect
}

fn draw_topdown_arena(painter: &egui::Painter, state: &EditorState, rect: Rect) {
    let hx = state.level.arena_half_size[0];
    let hy = state.level.arena_half_size[1];

    // Grid lines
    let min_x = (-hx - 4.0).floor() as i32;
    let max_x = (hx + 4.0).ceil() as i32;
    let min_y = (-hy - 4.0).floor() as i32;
    let max_y = (hy + 4.0).ceil() as i32;

    for gx in min_x..=max_x {
        let a = state.world_to_canvas(Vec2::new(gx as f32, -hy - 4.0), rect);
        let b = state.world_to_canvas(Vec2::new(gx as f32, hy + 4.0), rect);
        let col = if gx == 0 {
            Color32::from_rgba_unmultiplied(0, 245, 212, 48)
        } else if gx % 2 == 0 {
            Color32::from_rgb(28, 35, 56)
        } else {
            Color32::from_rgb(19, 23, 37)
        };
        painter.line_segment([a, b], Stroke::new(1.0, col));
    }
    for gy in min_y..=max_y {
        let a = state.world_to_canvas(Vec2::new(-hx - 4.0, gy as f32), rect);
        let b = state.world_to_canvas(Vec2::new(hx + 4.0, gy as f32), rect);
        let col = if gy == 0 {
            Color32::from_rgba_unmultiplied(0, 245, 212, 48)
        } else if gy % 2 == 0 {
            Color32::from_rgb(28, 35, 56)
        } else {
            Color32::from_rgb(19, 23, 37)
        };
        painter.line_segment([a, b], Stroke::new(1.0, col));
    }

    // Arena boundary box
    let tl = state.world_to_canvas(Vec2::new(-hx, -hy), rect);
    let br = state.world_to_canvas(Vec2::new(hx, hy), rect);
    let arena_rect = Rect::from_min_max(tl, br);
    painter.rect(
        arena_rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(24, 30, 48, 90),
        Stroke::new(2.0, biome_accent_color(state.level.biome)),
        StrokeKind::Outside,
    );

    // Third-rail surge lane
    if let Some(rs) = state.level.rail_surge {
        let r_tl = state.world_to_canvas(Vec2::new(-hx, rs.y_min), rect);
        let r_br = state.world_to_canvas(Vec2::new(hx, rs.y_max), rect);
        painter.rect(
            Rect::from_min_max(r_tl, r_br),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(255, 42, 133, 38),
            Stroke::new(1.5, ACID_MAGENTA),
            StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(r_tl.x + 8.0, (r_tl.y + r_br.y) * 0.5),
            Align2::LEFT_CENTER,
            format!("3RD RAIL SURGE ({} BARS)", rs.period_bars),
            FontId::monospace(10.5),
            ACID_MAGENTA,
        );
    }

    let scale = EDITOR_PIXELS_PER_UNIT * state.zoom;

    // Obstacles
    for obs in &state.level.obstacles {
        let c = state.world_to_canvas(Vec2::new(obs.pos[0], obs.pos[1]), rect);
        let r_px = (obs.radius * scale).max(6.0);
        let (fill, stroke) = match obs.kind {
            ObstacleKind::ConcretePillar => (
                Color32::from_rgb(56, 65, 88),
                Color32::from_rgb(138, 150, 174),
            ),
            ObstacleKind::SpaetiBollard => (Color32::from_rgb(64, 52, 42), SODIUM_AMBER),
            ObstacleKind::UBahnBeam => (Color32::from_rgb(38, 62, 74), NEON_CYAN),
        };
        painter.circle(c, r_px, fill, Stroke::new(1.8, stroke));
    }

    // Pylons ('P' + inner ring)
    for pylon in &state.level.pylons {
        let c = state.world_to_canvas(Vec2::new(pylon.pos[0], pylon.pos[1]), rect);
        let r_px = (0.55 * scale).max(7.0);
        let pts = vec![
            Pos2::new(c.x, c.y - r_px),
            Pos2::new(c.x + r_px, c.y),
            Pos2::new(c.x, c.y + r_px),
            Pos2::new(c.x - r_px, c.y),
        ];
        painter.add(egui::Shape::convex_polygon(
            pts,
            Color32::from_rgba_unmultiplied(0, 245, 212, 70),
            Stroke::new(1.8, NEON_CYAN),
        ));
        painter.circle_stroke(c, (r_px * 0.56).max(3.5), Stroke::new(1.0, NEON_CYAN));
        painter.text(c, Align2::CENTER_CENTER, "P", FontId::monospace(9.5), NEON_CYAN);
    }

    // Crates ('X' CAD glyph)
    for c_item in &state.level.crates {
        let c = state.world_to_canvas(Vec2::new(c_item.pos[0], c_item.pos[1]), rect);
        let half = (0.48 * scale).max(6.0);
        let cr = Rect::from_center_size(c, EguiVec2::splat(half * 2.0));
        painter.rect(
            cr,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(255, 158, 44, 65),
            Stroke::new(1.6, SODIUM_AMBER),
            StrokeKind::Inside,
        );
        let inset = (half * 0.55).max(3.0);
        painter.line_segment(
            [Pos2::new(c.x - inset, c.y - inset), Pos2::new(c.x + inset, c.y + inset)],
            Stroke::new(1.3, SODIUM_AMBER),
        );
        painter.line_segment(
            [Pos2::new(c.x - inset, c.y + inset), Pos2::new(c.x + inset, c.y - inset)],
            Stroke::new(1.3, SODIUM_AMBER),
        );
    }

    // Pickups ('+' CAD glyph)
    for p in &state.level.pickups {
        let c = state.world_to_canvas(Vec2::new(p.pos[0], p.pos[1]), rect);
        painter.circle(
            c,
            (0.38 * scale).max(5.0),
            Color32::from_rgba_unmultiplied(61, 245, 156, 90),
            Stroke::new(1.6, BATTERY_GREEN),
        );
        painter.text(
            c,
            Align2::CENTER_CENTER,
            "+",
            FontId::monospace(10.5),
            BATTERY_GREEN,
        );
    }

    // Enemies
    for (w_idx, wave) in state.level.waves.iter().enumerate() {
        if let Some(filter) = state.active_wave {
            if w_idx != filter {
                continue;
            }
        }
        for spec in &wave.enemies {
            let c = state.world_to_canvas(Vec2::new(spec.pos[0], spec.pos[1]), rect);
            let base = state.enemies.get(spec.kind);
            let r_px = (base.radius * scale).max(7.0);
            let (_, rgb) = enemy_visual_meta(spec.kind);
            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            painter.circle(
                c,
                r_px,
                Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 70),
                Stroke::new(2.0, col),
            );
            match spec.kind {
                EnemyKind::CapacitorTower => {
                    painter.text(c, Align2::CENTER_CENTER, "CAP", FontId::monospace(8.5), col);
                }
                EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss => {
                    painter.text(c, Align2::CENTER_CENTER, "BOSS", FontId::monospace(9.0), col);
                }
                _ => {}
            }
        }
    }
}

fn draw_shared_overlays(
    painter: &egui::Painter,
    state: &EditorState,
    rect: Rect,
    hover_pos: Option<Pos2>,
) {
    let scale = EDITOR_PIXELS_PER_UNIT * state.zoom;

    // 1. Range rings (Pylon 4.5m EMP, Phase Linker 9.5m tethers, Boss Capacitor tethers)
    if state.show_ranges {
        for pylon in &state.level.pylons {
            let wpos = Vec2::new(pylon.pos[0], pylon.pos[1]);
            draw_world_circle_overlay(
                painter,
                state,
                rect,
                wpos,
                4.5,
                Stroke::new(1.3, Color32::from_rgba_unmultiplied(0, 245, 212, 130)),
            );
        }

        // Boss + Capacitor Tower tether preview lines
        let visible_enemies: Vec<(usize, usize, &EnemySpawnSpec)> = state
            .level
            .waves
            .iter()
            .enumerate()
            .filter(|(w, _)| state.active_wave.is_none_or(|f| f == *w))
            .flat_map(|(w, wave)| {
                wave.enemies
                    .iter()
                    .enumerate()
                    .map(move |(i, e)| (w, i, e))
            })
            .collect();

        if let Some((_, _, boss)) = visible_enemies
            .iter()
            .find(|(_, _, e)| e.kind == EnemyKind::EvictionTransformerBoss)
        {
            let boss_c = state.world_to_canvas(Vec2::new(boss.pos[0], boss.pos[1]), rect);
            for (_, _, cap) in visible_enemies
                .iter()
                .filter(|(_, _, e)| e.kind == EnemyKind::CapacitorTower)
            {
                let cap_c = state.world_to_canvas(Vec2::new(cap.pos[0], cap.pos[1]), rect);
                painter.line_segment(
                    [cap_c, boss_c],
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 245, 212, 165)),
                );
            }
        }

        for (_, _, linker) in visible_enemies
            .iter()
            .filter(|(_, _, e)| e.kind == EnemyKind::PhaseLinker)
        {
            let wpos = Vec2::new(linker.pos[0], linker.pos[1]);
            draw_world_circle_overlay(
                painter,
                state,
                rect,
                wpos,
                9.5,
                Stroke::new(1.1, Color32::from_rgba_unmultiplied(146, 108, 255, 110)),
            );
        }
    }

    // 2. Collider circles
    if state.show_colliders {
        for obs in &state.level.obstacles {
            draw_world_circle_overlay(
                painter,
                state,
                rect,
                Vec2::new(obs.pos[0], obs.pos[1]),
                obs.radius,
                Stroke::new(1.3, Color32::from_rgba_unmultiplied(180, 195, 220, 150)),
            );
        }
        for (w_idx, wave) in state.level.waves.iter().enumerate() {
            if state.active_wave.is_some_and(|f| f != w_idx) {
                continue;
            }
            for spec in &wave.enemies {
                let r = state.enemies.get(spec.kind).radius;
                let (_, rgb) = enemy_visual_meta(spec.kind);
                draw_world_circle_overlay(
                    painter,
                    state,
                    rect,
                    Vec2::new(spec.pos[0], spec.pos[1]),
                    r,
                    Stroke::new(1.3, Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 160)),
                );
            }
        }
    }

    // 3. Entry badge + arrow (label placed BELOW green ring so it never collides with Aoi in 2:1 Iso)
    let entry_c =
        state.world_to_canvas(Vec2::new(state.level.entry_point[0], state.level.entry_point[1]), rect);
    painter.circle(
        entry_c,
        9.0,
        Color32::from_rgba_unmultiplied(61, 245, 156, 65),
        Stroke::new(2.0, BATTERY_GREEN),
    );
    let arrow_tip = state.world_to_canvas(
        Vec2::new(state.level.entry_point[0] + 0.9, state.level.entry_point[1]),
        rect,
    );
    painter.line_segment([entry_c, arrow_tip], Stroke::new(2.0, BATTERY_GREEN));
    draw_canvas_tag_pill(
        painter,
        Pos2::new(entry_c.x, entry_c.y + 15.0),
        Align2::CENTER_TOP,
        "ENTRY",
        FontId::monospace(10.0),
        BATTERY_GREEN,
        Color32::from_rgba_unmultiplied(61, 245, 156, 130),
        215,
    );

    // 4. Exit Portal badge
    if let Some(exit) = state.level.exit_point {
        let exit_c = state.world_to_canvas(Vec2::new(exit[0], exit[1]), rect);
        painter.circle(
            exit_c,
            10.0,
            Color32::from_rgba_unmultiplied(0, 245, 212, 55),
            Stroke::new(2.0, NEON_CYAN),
        );
        draw_canvas_tag_pill(
            painter,
            Pos2::new(exit_c.x, exit_c.y - 16.0),
            Align2::CENTER_BOTTOM,
            "EXIT PORTAL",
            FontId::monospace(10.0),
            NEON_CYAN,
            Color32::from_rgba_unmultiplied(0, 245, 212, 130),
            215,
        );
    }

    // 5. Enemy wave & HP tags (pill-backed; staggered & dimmed for non-W1 in ALL mode)
    let all_waves_mode = state.active_wave.is_none();
    for (w_idx, wave) in state.level.waves.iter().enumerate() {
        if state.active_wave.is_some_and(|f| f != w_idx) {
            continue;
        }
        let dim = all_waves_mode && w_idx > 0;
        let stagger_y = if all_waves_mode { (w_idx as f32) * 14.0 } else { 0.0 };
        for spec in &wave.enemies {
            let c = state.world_to_canvas(Vec2::new(spec.pos[0], spec.pos[1]), rect);
            let base = state.enemies.get(spec.kind);
            let hp = spec.hp_override.unwrap_or(base.max_hp);
            let (_, rgb) = enemy_visual_meta(spec.kind);
            let tag_alpha = if dim { 170 } else { 255 };
            let pill_alpha = if dim { 180 } else { 215 };
            let tag_col = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], tag_alpha);
            let border_col = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], if dim { 75 } else { 130 });
            let label = if let Some(custom) = &spec.custom_tag {
                format!("W{} · {:.0}HP [{}]", w_idx + 1, hp, custom)
            } else {
                format!("W{} · {:.0}HP", w_idx + 1, hp)
            };
            let label_pos = Pos2::new(
                c.x,
                c.y + (base.radius * scale * 0.45).max(12.0) + 4.0 + stagger_y,
            );
            draw_canvas_tag_pill(
                painter,
                label_pos,
                Align2::CENTER_TOP,
                &label,
                FontId::monospace(9.5),
                tag_col,
                border_col,
                pill_alpha,
            );
        }
    }

    // 6. Active Selection Ring + Hover Highlight / Placement Ghost
    if let Some((sel_world, sel_r)) = selection_world_pos_and_radius(state, state.selection) {
        draw_world_circle_overlay(
            painter,
            state,
            rect,
            sel_world,
            (sel_r + 0.28).max(0.75),
            Stroke::new(2.6, NEON_CYAN),
        );
        let sc = state.world_to_canvas(sel_world, rect);
        painter.circle_stroke(sc, 18.0, Stroke::new(1.5, ACID_MAGENTA));
    }

    if let Some(hp) = hover_pos.filter(|p| rect.contains(*p)) {
        let world_hover = state.canvas_to_world(hp, rect);
        match state.tool {
            EditorTool::Select | EditorTool::Delete => {
                let hit = state.hit_test(world_hover);
                if hit != Selection::None && hit != state.selection {
                    if let Some((hw, hr)) = selection_world_pos_and_radius(state, hit) {
                        let ring_col = if state.tool == EditorTool::Delete {
                            SODIUM_AMBER
                        } else {
                            Color32::WHITE
                        };
                        draw_world_circle_overlay(
                            painter,
                            state,
                            rect,
                            hw,
                            (hr + 0.24).max(0.68),
                            Stroke::new(2.0, ring_col),
                        );
                    }
                }
            }
            tool => {
                let snapped = state.snap_and_clamp(world_hover);
                let (ghost_r, ghost_col, enemy_wave_tag) = match tool {
                    EditorTool::PlaceEntry => (0.55, BATTERY_GREEN, None),
                    EditorTool::PlaceExit => (0.75, NEON_CYAN, None),
                    EditorTool::PlaceEnemy(k) => {
                        let r = state.enemies.get(k).radius;
                        let (_, rgb) = enemy_visual_meta(k);
                        let w_idx = state
                            .active_wave
                            .unwrap_or(0)
                            .min(state.level.waves.len().saturating_sub(1));
                        (r, Color32::from_rgb(rgb[0], rgb[1], rgb[2]), Some(w_idx))
                    }
                    EditorTool::PlaceObstacle(k) => {
                        let r = match k {
                            ObstacleKind::SpaetiBollard => 0.75,
                            ObstacleKind::ConcretePillar | ObstacleKind::UBahnBeam => 0.9,
                        };
                        (r, TEXT_LIGHT, None)
                    }
                    EditorTool::PlacePylon => (0.6, NEON_CYAN, None),
                    EditorTool::PlaceCrate(_) => (0.58, SODIUM_AMBER, None),
                    EditorTool::PlacePickup => (0.5, BATTERY_GREEN, None),
                    EditorTool::Select | EditorTool::Delete => unreachable!(),
                };
                draw_world_circle_overlay(
                    painter,
                    state,
                    rect,
                    snapped,
                    ghost_r,
                    Stroke::new(
                        1.8,
                        Color32::from_rgba_unmultiplied(
                            ghost_col.r(),
                            ghost_col.g(),
                            ghost_col.b(),
                            175,
                        ),
                    ),
                );
                let gc = state.world_to_canvas(snapped, rect);
                painter.circle_filled(
                    gc,
                    5.0,
                    Color32::from_rgba_unmultiplied(
                        ghost_col.r(),
                        ghost_col.g(),
                        ghost_col.b(),
                        95,
                    ),
                );
                if let Some(w_idx) = enemy_wave_tag {
                    draw_canvas_tag_pill(
                        painter,
                        Pos2::new(gc.x, gc.y - 14.0),
                        Align2::CENTER_BOTTOM,
                        &format!("W{}", w_idx + 1),
                        FontId::monospace(9.5),
                        ghost_col,
                        Color32::from_rgba_unmultiplied(
                            ghost_col.r(),
                            ghost_col.g(),
                            ghost_col.b(),
                            140,
                        ),
                        195,
                    );
                }
            }
        }
    }

    // 7. Bottom-left coordinate & tool HUD pill + Bottom-right file/biome/toast status pill
    let cursor_str = if let Some(hp) = hover_pos.filter(|p| rect.contains(*p)) {
        let w = state.canvas_to_world(hp, rect);
        let s = state.snap_and_clamp(w);
        format!("({:.2}, {:.2}) [snap {:.1}, {:.1}]", w.x, w.y, s.x, s.y)
    } else {
        "Cursor outside".to_string()
    };
    let hud_text = format!(
        "{} | {:.2}x | {cursor_str}",
        tool_short_name(state.tool),
        state.zoom
    );
    let left_galley =
        painter.layout_no_wrap(hud_text, FontId::monospace(10.5), TEXT_LIGHT);
    let left_w = (left_galley.size().x + 16.0).min(rect.width() * 0.62);
    let pill_pos = Pos2::new(rect.left() + 10.0, rect.bottom() - 28.0);
    let pill_rect = Rect::from_min_size(pill_pos, EguiVec2::new(left_w, 22.0));
    painter.rect(
        pill_rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(11, 13, 20, 215),
        Stroke::new(1.0, PANEL_BORDER),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(
            pill_rect.left() + 8.0,
            pill_rect.center().y - left_galley.size().y * 0.5,
        ),
        left_galley,
        TEXT_LIGHT,
    );

    // Bottom-right status pill: <filename>* · [<biome>] (+ optional status_toast)
    let file_name = state
        .current_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unsaved")
        .trim_end_matches(".level.ron");
    let dirty_mark = if state.dirty { "*" } else { "" };
    let biome_str = state.level.biome.name();
    let status_str = if let Some((toast, _)) = &state.status_toast {
        format!("{file_name}{dirty_mark} · [{biome_str}] | {toast}")
    } else {
        format!("{file_name}{dirty_mark} · [{biome_str}]")
    };
    let status_col = if state.status_toast.is_some() {
        BATTERY_GREEN
    } else if state.dirty {
        SODIUM_AMBER
    } else {
        NEON_CYAN
    };
    let right_galley =
        painter.layout_no_wrap(status_str, FontId::monospace(10.5), status_col);
    let max_right_w = (rect.right() - pill_rect.right() - 20.0).max(120.0);
    let right_w = (right_galley.size().x + 16.0).min(max_right_w);
    let right_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 10.0 - right_w, rect.bottom() - 28.0),
        EguiVec2::new(right_w, 22.0),
    );
    painter.rect(
        right_rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(11, 13, 20, 215),
        Stroke::new(
            1.0,
            if state.dirty {
                Color32::from_rgba_unmultiplied(SODIUM_AMBER.r(), SODIUM_AMBER.g(), SODIUM_AMBER.b(), 140)
            } else {
                PANEL_BORDER
            },
        ),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(
            right_rect.left() + 8.0,
            right_rect.center().y - right_galley.size().y * 0.5,
        ),
        right_galley,
        status_col,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_canvas_tag_pill(
    painter: &egui::Painter,
    anchor: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    text_col: Color32,
    border_col: Color32,
    bg_alpha: u8,
) {
    let galley = painter.layout_no_wrap(text.to_string(), font, text_col);
    let size = galley.size();
    let x = match align.x() {
        egui::Align::Min => anchor.x,
        egui::Align::Center => anchor.x - size.x * 0.5,
        egui::Align::Max => anchor.x - size.x,
    };
    let y = match align.y() {
        egui::Align::Min => anchor.y,
        egui::Align::Center => anchor.y - size.y * 0.5,
        egui::Align::Max => anchor.y - size.y,
    };
    let text_pos = Pos2::new(x, y);
    let pill_rect = Rect::from_min_size(text_pos, size).expand2(EguiVec2::new(5.0, 1.8));
    painter.rect(
        pill_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(11, 13, 20, bg_alpha),
        Stroke::new(0.8, border_col),
        StrokeKind::Inside,
    );
    painter.galley(text_pos, galley, text_col);
}

fn draw_world_circle_overlay(
    painter: &egui::Painter,
    state: &EditorState,
    rect: Rect,
    center: Vec2,
    radius: f32,
    stroke: Stroke,
) {
    match state.view_mode {
        EditorViewMode::TopDownGrid => {
            let c = state.world_to_canvas(center, rect);
            let r_px = radius * EDITOR_PIXELS_PER_UNIT * state.zoom;
            painter.circle_stroke(c, r_px, stroke);
        }
        EditorViewMode::Isometric2To1 => {
            const SEGMENTS: usize = 32;
            let mut pts = Vec::with_capacity(SEGMENTS + 1);
            for i in 0..=SEGMENTS {
                let a = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
                let w = center + Vec2::new(a.cos() * radius, a.sin() * radius);
                pts.push(state.world_to_canvas(w, rect));
            }
            painter.add(egui::Shape::line(pts, PathStroke::new(stroke.width, stroke.color)));
        }
    }
}

fn draw_right_inspector(ui: &mut Ui, state: &mut EditorState) {
    egui::Panel::right("editor_inspector")
        .exact_size(300.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(BG_INK)
                .inner_margin(Margin::same(8))
                .stroke(Stroke::new(1.0, PANEL_BORDER)),
        )
        .show(ui, |ui| {
            // 3 Inspector Tabs
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        state.inspector_tab == InspectorTab::SelectedEntity,
                        "SELECTED",
                    )
                    .clicked()
                {
                    state.inspector_tab = InspectorTab::SelectedEntity;
                }
                if ui
                    .selectable_label(state.inspector_tab == InspectorTab::LevelConfig, "LEVEL")
                    .clicked()
                {
                    state.inspector_tab = InspectorTab::LevelConfig;
                }
                let enemies_lbl = if state.enemies_dirty {
                    "ENEMIES.RON*"
                } else {
                    "ENEMIES.RON"
                };
                if ui
                    .selectable_label(state.inspector_tab == InspectorTab::EnemyDefaults, enemies_lbl)
                    .clicked()
                {
                    state.inspector_tab = InspectorTab::EnemyDefaults;
                }
            });
            ui.separator();

            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                match state.inspector_tab {
                    InspectorTab::SelectedEntity => draw_selected_inspector(ui, state),
                    InspectorTab::LevelConfig => draw_level_config_inspector(ui, state),
                    InspectorTab::EnemyDefaults => draw_enemy_defaults_inspector(ui, state),
                }
            });
        });
}

fn draw_selected_inspector(ui: &mut Ui, state: &mut EditorState) {
    match state.selection {
        Selection::None => {
            section_header(ui, "NO SELECTION");
            ui.label(
                RichText::new("Click any Entry, Exit, Enemy, Cover, Pylon, Crate, or Pickup in the viewport to edit its properties.")
                    .color(TEXT_MUTED)
                    .size(11.5),
            );
            ui.add_space(10.0);
            section_header(ui, "STAGE TELEMETRY");
            let total_enemies: usize = state.level.waves.iter().map(|w| w.enemies.len()).sum();
            ui.label(format!("Waves: {}", state.level.waves.len()));
            ui.label(format!("Total Enemies: {total_enemies}"));
            ui.label(format!("Obstacles: {}", state.level.obstacles.len()));
            ui.label(format!("Voltage Pylons: {}", state.level.pylons.len()));
            ui.label(format!("Supply Crates: {}", state.level.crates.len()));
            ui.label(format!("Pickups: {}", state.level.pickups.len()));
        }
        Selection::Entry => {
            section_header(ui, "PLAYER ENTRY POINT");
            let mut pos = state.level.entry_point;
            let mut undo_src = None;
            if edit_vec2_row(ui, "Pos (m)", &mut pos, &mut undo_src) {
                apply_coalesced_undo(state, undo_src);
                state.level.entry_point = pos;
                state.dirty = true;
            }
        }
        Selection::Exit => {
            section_header(ui, "EXIT PORTAL");
            if let Some(mut pos) = state.level.exit_point {
                let mut undo_src = None;
                if edit_vec2_row(ui, "Pos (m)", &mut pos, &mut undo_src) {
                    apply_coalesced_undo(state, undo_src);
                    state.level.exit_point = Some(pos);
                    state.dirty = true;
                }
            }
            ui.add_space(6.0);
            if ui.button("REMOVE EXIT PORTAL").clicked() {
                state.delete_selected();
            }
        }
        Selection::Enemy { wave, index } => {
            let valid = state
                .level
                .waves
                .get(wave)
                .is_some_and(|w| index < w.enemies.len());
            if !valid {
                state.selection = Selection::None;
                return;
            }
            let spec_snapshot = state.level.waves[wave].enemies[index].clone();
            let base = state.enemies.get(spec_snapshot.kind);
            let (title, rgb) = enemy_visual_meta(spec_snapshot.kind);
            section_header(ui, &format!("ENEMY · {}", title.to_uppercase()));
            ui.label(
                RichText::new(format!("Wave {} · Index #{}", wave + 1, index + 1))
                    .color(Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
                    .size(11.5),
            );

            let mut edited = spec_snapshot.clone();
            let mut changed = false;
            let mut undo_src: Option<(egui::Id, bool)> = None;
            let mut move_to_wave = wave;

            ui.horizontal(|ui| {
                ui.label("Kind:");
                ComboBox::from_id_salt("sel_enemy_kind")
                    .selected_text(enemy_visual_meta(edited.kind).0)
                    .show_ui(ui, |ui| {
                        for &k in COMBAT_ENEMY_KINDS
                            .iter()
                            .chain(std::iter::once(&EnemyKind::SoundcheckDummy))
                        {
                            if ui
                                .selectable_value(&mut edited.kind, k, enemy_visual_meta(k).0)
                                .clicked()
                            {
                                changed = true;
                            }
                        }
                    });
            });

            if edit_vec2_row(ui, "Pos (m)", &mut edited.pos, &mut undo_src) {
                changed = true;
            }

            let wave_count = state.level.waves.len();
            ui.horizontal(|ui| {
                ui.label("Wave:");
                ComboBox::from_id_salt("sel_enemy_wave")
                    .selected_text(format!("Wave {}", move_to_wave + 1))
                    .show_ui(ui, |ui| {
                        for w in 0..wave_count {
                            ui.selectable_value(&mut move_to_wave, w, format!("Wave {}", w + 1));
                        }
                    });
            });

            ui.add_space(6.0);
            section_header(ui, "PER-INSTANCE OVERRIDES");
            if override_f32_row(
                ui,
                "Max HP",
                &mut edited.hp_override,
                base.max_hp,
                1.0..=5000.0,
                &mut undo_src,
            ) {
                changed = true;
            }
            if override_f32_row(
                ui,
                "Shield",
                &mut edited.shield_override,
                base.max_shield,
                0.0..=2000.0,
                &mut undo_src,
            ) {
                changed = true;
            }
            if override_f32_row(
                ui,
                "Poise",
                &mut edited.poise_override,
                base.max_poise,
                1.0..=2000.0,
                &mut undo_src,
            ) {
                changed = true;
            }
            if override_f32_row(
                ui,
                "Gate Threshold",
                &mut edited.gate_threshold_override,
                base.gate_threshold,
                0.0..=500.0,
                &mut undo_src,
            ) {
                changed = true;
            }

            ui.horizontal(|ui| {
                ui.label("Damage ×:");
                let resp =
                    ui.add(DragValue::new(&mut edited.damage_mult).speed(0.05).range(0.1..=10.0));
                if resp.changed() {
                    record_undo_source(&mut undo_src, &resp);
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Speed ×:");
                let resp =
                    ui.add(DragValue::new(&mut edited.speed_mult).speed(0.05).range(0.1..=5.0));
                if resp.changed() {
                    record_undo_source(&mut undo_src, &resp);
                    changed = true;
                }
            });

            let mut tag_str = edited.custom_tag.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("Custom Label:");
                let resp = ui.text_edit_singleline(&mut tag_str);
                if resp.changed() {
                    record_undo_source(&mut undo_src, &resp);
                    edited.custom_tag = if tag_str.trim().is_empty() {
                        None
                    } else {
                        Some(tag_str)
                    };
                    changed = true;
                }
            });

            if move_to_wave != wave {
                state.push_undo();
                state.undo_drag_token = None;
                let mut moved = state.level.waves[wave].enemies.remove(index);
                moved.kind = edited.kind;
                moved.pos = edited.pos;
                moved.hp_override = edited.hp_override;
                moved.shield_override = edited.shield_override;
                moved.poise_override = edited.poise_override;
                moved.gate_threshold_override = edited.gate_threshold_override;
                moved.damage_mult = edited.damage_mult;
                moved.speed_mult = edited.speed_mult;
                moved.custom_tag = edited.custom_tag;
                state.level.waves[move_to_wave].enemies.push(moved);
                let new_idx = state.level.waves[move_to_wave].enemies.len() - 1;
                state.selection = Selection::Enemy {
                    wave: move_to_wave,
                    index: new_idx,
                };
                state.dirty = true;
            } else if changed {
                apply_coalesced_undo(state, undo_src);
                state.level.waves[wave].enemies[index] = edited;
                state.dirty = true;
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("DUPLICATE").clicked() {
                    state.push_undo();
                    let mut dup = state.level.waves[wave].enemies[index].clone();
                    dup.pos[0] += 0.8;
                    dup.pos[1] += 0.8;
                    state.level.waves[wave].enemies.push(dup);
                    let new_idx = state.level.waves[wave].enemies.len() - 1;
                    state.selection = Selection::Enemy {
                        wave,
                        index: new_idx,
                    };
                    state.dirty = true;
                }
                if ui
                    .button(RichText::new("DELETE").color(ACID_MAGENTA))
                    .clicked()
                {
                    state.delete_selected();
                }
            });
        }
        Selection::Obstacle(i) => {
            if let Some(obs) = state.level.obstacles.get(i).copied() {
                section_header(ui, "COVER OBSTACLE");
                let mut edited = obs;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                ui.horizontal(|ui| {
                    ui.label("Kind:");
                    ComboBox::from_id_salt("sel_obs_kind")
                        .selected_text(obstacle_label(edited.kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                ObstacleKind::ConcretePillar,
                                ObstacleKind::SpaetiBollard,
                                ObstacleKind::UBahnBeam,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.kind, kind, obstacle_label(kind))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                if edit_vec2_row(ui, "Pos (m)", &mut edited.pos, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Radius (m):");
                    let resp =
                        ui.add(DragValue::new(&mut edited.radius).speed(0.05).range(0.3..=3.5));
                    if resp.changed() {
                        record_undo_source(&mut undo_src, &resp);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.obstacles[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui
                    .button(RichText::new("DELETE").color(ACID_MAGENTA))
                    .clicked()
                {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::Pylon(i) => {
            if let Some(pylon) = state.level.pylons.get(i).copied() {
                section_header(ui, "EMP VOLTAGE PYLON");
                let mut pos = pylon.pos;
                let mut undo_src = None;
                if edit_vec2_row(ui, "Pos (m)", &mut pos, &mut undo_src) {
                    apply_coalesced_undo(state, undo_src);
                    state.level.pylons[i].pos = pos;
                    state.dirty = true;
                }
                ui.label(
                    RichText::new("EMP Blast Radius: 4.5m (Sub/Accent trigger)")
                        .color(TEXT_MUTED)
                        .size(11.0),
                );
                ui.add_space(6.0);
                if ui
                    .button(RichText::new("DELETE").color(ACID_MAGENTA))
                    .clicked()
                {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::Crate(i) => {
            if let Some(cr) = state.level.crates.get(i).copied() {
                section_header(ui, "SUPPLY CRATE");
                let mut edited = cr;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                if edit_vec2_row(ui, "Pos (m)", &mut edited.pos, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("HP:");
                    let resp = ui.add(DragValue::new(&mut edited.hp).speed(1.0).range(1.0..=500.0));
                    if resp.changed() {
                        record_undo_source(&mut undo_src, &resp);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Drop:");
                    ComboBox::from_id_salt("sel_crate_drop")
                        .selected_text(crate_drop_short(edited.drop))
                        .show_ui(ui, |ui| {
                            for d in [
                                SupplyDropKind::SignalShards(15),
                                SupplyDropKind::BatteryHp(28.0),
                                SupplyDropKind::CryoHeatVent,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.drop, d, crate_drop_short(d))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                match &mut edited.drop {
                    SupplyDropKind::SignalShards(amt) => {
                        ui.horizontal(|ui| {
                            ui.label("Shards:");
                            let resp = ui.add(DragValue::new(amt).range(1..=500));
                            if resp.changed() {
                                record_undo_source(&mut undo_src, &resp);
                                changed = true;
                            }
                        });
                    }
                    SupplyDropKind::BatteryHp(heal) => {
                        ui.horizontal(|ui| {
                            ui.label("Heal HP:");
                            let resp = ui.add(DragValue::new(heal).range(1.0..=100.0));
                            if resp.changed() {
                                record_undo_source(&mut undo_src, &resp);
                                changed = true;
                            }
                        });
                    }
                    SupplyDropKind::CryoHeatVent => {}
                }
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.crates[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui
                    .button(RichText::new("DELETE").color(ACID_MAGENTA))
                    .clicked()
                {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::Pickup(i) => {
            if let Some(p) = state.level.pickups.get(i).cloned() {
                section_header(ui, "CARTRIDGE PICKUP");
                let mut edited = p;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                if edit_vec2_row(ui, "Pos (m)", &mut edited.pos, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Cartridge #:");
                    let resp = ui.add(DragValue::new(&mut edited.cartridge_index).range(0..=32));
                    if resp.changed() {
                        record_undo_source(&mut undo_src, &resp);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Label:");
                    let resp = ui.text_edit_singleline(&mut edited.label);
                    if resp.changed() {
                        record_undo_source(&mut undo_src, &resp);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.pickups[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui
                    .button(RichText::new("DELETE").color(ACID_MAGENTA))
                    .clicked()
                {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
    }
}

fn draw_level_config_inspector(ui: &mut Ui, state: &mut EditorState) {
    let mut lvl = state.level.clone();
    let mut changed = false;
    let mut undo_src: Option<(egui::Id, bool)> = None;

    section_header(ui, "IDENTITY & BIOME");
    ui.horizontal(|ui| {
        ui.label("Name:");
        let resp = ui.text_edit_singleline(&mut lvl.display_name);
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Subtitle:");
        let resp = ui.text_edit_singleline(&mut lvl.subtitle);
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Biome:");
        ComboBox::from_id_salt("lvl_biome")
            .selected_text(lvl.biome.name())
            .show_ui(ui, |ui| {
                for b in BiomeKind::ALL {
                    if ui.selectable_value(&mut lvl.biome, b, b.name()).clicked() {
                        changed = true;
                    }
                }
            });
    });

    ui.horizontal(|ui| {
        ui.label("Arena Half W×H:");
        let rx = ui.add(
            DragValue::new(&mut lvl.arena_half_size[0])
                .speed(0.5)
                .range(6.0..=28.0),
        );
        if rx.changed() {
            record_undo_source(&mut undo_src, &rx);
            changed = true;
        }
        let ry = ui.add(
            DragValue::new(&mut lvl.arena_half_size[1])
                .speed(0.5)
                .range(5.0..=22.0),
        );
        if ry.changed() {
            record_undo_source(&mut undo_src, &ry);
            changed = true;
        }
    });

    ui.add_space(6.0);
    section_header(ui, "AUDIO & ATMOSPHERE");
    ui.horizontal(|ui| {
        ui.label("Scale:");
        ComboBox::from_id_salt("lvl_scale")
            .selected_text(lvl.scale.name())
            .show_ui(ui, |ui| {
                for s in ALL_DARK_SCALES {
                    if ui.selectable_value(&mut lvl.scale, s, s.name()).clicked() {
                        changed = true;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("BPM:");
        let resp = ui.add(Slider::new(&mut lvl.bpm, 80.0..=180.0).step_by(1.0));
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Root MIDI:");
        let resp = ui.add(DragValue::new(&mut lvl.root_midi).range(24..=84));
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Rain Level:");
        let resp = ui.add(Slider::new(&mut lvl.rain_level, 0.0..=1.0));
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });

    ui.add_space(6.0);
    section_header(ui, "THIRD-RAIL SURGE");
    let mut has_surge = lvl.rail_surge.is_some();
    if ui.checkbox(&mut has_surge, "Enable Third-Rail Surge").changed() {
        lvl.rail_surge = if has_surge {
            Some(RailSurgeConfig {
                y_min: -1.8,
                y_max: 1.8,
                period_bars: 4,
            })
        } else {
            None
        };
        changed = true;
    }
    if let Some(rs) = &mut lvl.rail_surge {
        ui.horizontal(|ui| {
            ui.label("Y Min / Max:");
            let rmin = ui.add(DragValue::new(&mut rs.y_min).speed(0.2).range(-12.0..=12.0));
            if rmin.changed() {
                if rs.y_min > rs.y_max {
                    rs.y_max = rs.y_min;
                }
                record_undo_source(&mut undo_src, &rmin);
                changed = true;
            }
            let rmax = ui.add(DragValue::new(&mut rs.y_max).speed(0.2).range(-12.0..=12.0));
            if rmax.changed() {
                if rs.y_max < rs.y_min {
                    rs.y_min = rs.y_max;
                }
                record_undo_source(&mut undo_src, &rmax);
                changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Period Bars:");
            let resp = ui.add(DragValue::new(&mut rs.period_bars).range(1..=16));
            if resp.changed() {
                record_undo_source(&mut undo_src, &resp);
                changed = true;
            }
        });
    }

    ui.add_space(6.0);
    section_header(ui, "STAGE REWARD");
    ui.horizontal(|ui| {
        ui.label("Shards:");
        let resp = ui.add(DragValue::new(&mut lvl.reward.shards).range(0..=5000));
        if resp.changed() {
            record_undo_source(&mut undo_src, &resp);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Unlock Osc:");
        let sel_text = lvl
            .reward
            .unlock_osc
            .map(|o| o.name())
            .unwrap_or("None");
        ComboBox::from_id_salt("lvl_reward_osc")
            .selected_text(sel_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut lvl.reward.unlock_osc, None, "None")
                    .clicked()
                {
                    changed = true;
                }
                for o in WaveformKind::ALL {
                    if ui
                        .selectable_value(&mut lvl.reward.unlock_osc, Some(o), o.name())
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Unlock Drum:");
        let sel_text = lvl
            .reward
            .unlock_drum
            .map(|d| d.name())
            .unwrap_or("None");
        ComboBox::from_id_salt("lvl_reward_drum")
            .selected_text(sel_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut lvl.reward.unlock_drum, None, "None")
                    .clicked()
                {
                    changed = true;
                }
                for d in DrumInstrument::ALL {
                    if ui
                        .selectable_value(&mut lvl.reward.unlock_drum, Some(d), d.name())
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Unlock Palette:");
        let sel_text = lvl
            .reward
            .unlock_palette
            .map(|p| p.name())
            .unwrap_or("None");
        ComboBox::from_id_salt("lvl_reward_pal")
            .selected_text(sel_text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut lvl.reward.unlock_palette, None, "None")
                    .clicked()
                {
                    changed = true;
                }
                for p in AoiPaletteId::ALL {
                    if ui
                        .selectable_value(&mut lvl.reward.unlock_palette, Some(p), p.name())
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
    });
    if ui
        .checkbox(&mut lvl.reward.unlocks_b_side, "Unlocks B-Side")
        .changed()
    {
        changed = true;
    }

    ui.add_space(6.0);
    section_header(ui, "INTEL & DIALOGUE");
    ui.label("Intel Enemies:");
    let r_ie = ui.text_edit_singleline(&mut lvl.intel_enemies);
    if r_ie.changed() {
        record_undo_source(&mut undo_src, &r_ie);
        changed = true;
    }
    ui.label("Intel Reward:");
    let r_ir = ui.text_edit_singleline(&mut lvl.intel_reward);
    if r_ir.changed() {
        record_undo_source(&mut undo_src, &r_ir);
        changed = true;
    }

    let mut remove_beat: Option<usize> = None;
    for (idx, beat) in lvl.dialogue.iter_mut().enumerate() {
        Frame::new()
            .fill(BG_SLATE)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::same(5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Speaker:").size(11.0));
                    let r_sp = ui.text_edit_singleline(&mut beat.speaker);
                    if r_sp.changed() {
                        record_undo_source(&mut undo_src, &r_sp);
                        changed = true;
                    }
                    if ui.small_button("×").clicked() {
                        remove_beat = Some(idx);
                    }
                });
                let r_tx = ui.text_edit_multiline(&mut beat.text);
                if r_tx.changed() {
                    record_undo_source(&mut undo_src, &r_tx);
                    changed = true;
                }
            });
    }
    if let Some(rm) = remove_beat {
        lvl.dialogue.remove(rm);
        undo_src = None;
        changed = true;
    }
    if ui.button("+ Add Dialogue Beat").clicked() {
        lvl.dialogue.push(OwnedDialogueBeat {
            speaker: "AOI".to_string(),
            text: "New beat.".to_string(),
        });
        undo_src = None;
        changed = true;
    }

    if changed {
        apply_coalesced_undo(state, undo_src);
        state.level = lvl;
        state.dirty = true;
    }
}

fn draw_enemy_defaults_inspector(ui: &mut Ui, state: &mut EditorState) {
    section_header(ui, "GLOBAL ARCHETYPE DEFAULTS");
    ui.horizontal(|ui| {
        let save_btn = Button::new(
            RichText::new("SAVE enemies.ron")
                .color(BG_INK)
                .strong()
                .size(12.0),
        )
        .fill(if state.enemies_dirty {
            SODIUM_AMBER
        } else {
            NEON_CYAN
        });
        if ui.add(save_btn).clicked() {
            state.save_enemy_catalog();
        }
    });
    ui.add_space(6.0);

    for &kind in COMBAT_ENEMY_KINDS
        .iter()
        .chain(std::iter::once(&EnemyKind::SoundcheckDummy))
    {
        let (title, rgb) = enemy_visual_meta(kind);
        let stats = state.enemies.get_mut(kind);
        egui::CollapsingHeader::new(
            RichText::new(title).color(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
        )
        .id_salt(("enemy_cat", kind))
        .default_open(kind == EnemyKind::NoiseGateTurret)
        .show(ui, |ui| {
            let mut dirty = false;
            dirty |= stat_f32(ui, "Max HP", &mut stats.max_hp, 1.0, 1.0..=5000.0);
            dirty |= stat_f32(ui, "Shield", &mut stats.max_shield, 1.0, 0.0..=2000.0);
            dirty |= stat_f32(ui, "Gate", &mut stats.gate_threshold, 1.0, 0.0..=500.0);
            dirty |= stat_f32(ui, "Poise", &mut stats.max_poise, 1.0, 1.0..=2000.0);
            dirty |= stat_f32(ui, "Radius", &mut stats.radius, 0.05, 0.2..=3.0);
            dirty |= stat_f32(ui, "Speed", &mut stats.move_speed, 0.1, 0.0..=15.0);
            dirty |= stat_f32(ui, "Damage", &mut stats.attack_damage, 0.5, 0.0..=200.0);
            ui.horizontal(|ui| {
                ui.label("Cooldown (ticks):");
                if ui
                    .add(DragValue::new(&mut stats.attack_cooldown_ticks).range(1..=9999))
                    .changed()
                {
                    dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Shards:");
                if ui
                    .add(DragValue::new(&mut stats.shard_drop).range(0..=500))
                    .changed()
                {
                    dirty = true;
                }
            });
            if dirty {
                state.enemies_dirty = true;
            }
        });
    }
}

fn draw_modals(ctx: &Context, state: &mut EditorState) {
    if state.new_map_open {
        let mut open = state.new_map_open;
        Window::new("Create New Level (.level.ron)")
            .collapsible(false)
            .resizable(false)
            .order(Order::Foreground)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Filename (saved under assets/levels/):");
                ui.text_edit_singleline(&mut state.new_map_name);
                ui.horizontal(|ui| {
                    if ui.button("CREATE").clicked() {
                        let name = state.new_map_name.clone();
                        if state.create_new_level(&name) {
                            state.new_map_open = false;
                        }
                    }
                    if ui.button("CANCEL").clicked() {
                        state.new_map_open = false;
                    }
                });
            });
        if !open {
            state.new_map_open = false;
        }
    }

    if state.save_as_open {
        let mut open = state.save_as_open;
        Window::new("Save Level As")
            .collapsible(false)
            .resizable(false)
            .order(Order::Foreground)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("Target filename (under assets/levels/):");
                ui.text_edit_singleline(&mut state.save_as_name);
                ui.horizontal(|ui| {
                    if ui.button("SAVE").clicked() {
                        let name = state.save_as_name.clone();
                        if state.save_level_as(&name) {
                            state.save_as_open = false;
                        }
                    }
                    if ui.button("CANCEL").clicked() {
                        state.save_as_open = false;
                    }
                });
            });
        if !open {
            state.save_as_open = false;
        }
    }
}

fn section_header(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .color(NEON_CYAN)
            .strong()
            .size(11.5),
    );
    ui.add_space(2.0);
}

fn record_undo_source(dst: &mut Option<(egui::Id, bool)>, resp: &egui::Response) {
    let continuous = resp.dragged() || resp.has_focus();
    *dst = Some((resp.id, continuous));
}

fn apply_coalesced_undo(state: &mut EditorState, src: Option<(egui::Id, bool)>) {
    match src {
        Some((id, true)) => {
            if state.undo_drag_token != Some(id) {
                state.push_undo();
                state.undo_drag_token = Some(id);
            }
        }
        Some((_, false)) | None => {
            state.push_undo();
            state.undo_drag_token = None;
        }
    }
}

fn tool_btn(
    ui: &mut Ui,
    state: &mut EditorState,
    tool: EditorTool,
    label: &str,
    tooltip: &str,
) {
    let active = state.tool == tool;
    if ui
        .selectable_label(
            active,
            RichText::new(label).color(if active { NEON_CYAN } else { TEXT_LIGHT }),
        )
        .on_hover_text(tooltip)
        .clicked()
    {
        state.tool = tool;
    }
}

fn edit_vec2_row(
    ui: &mut Ui,
    label: &str,
    pos: &mut [f32; 2],
    undo_src: &mut Option<(egui::Id, bool)>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let rx = ui.add(
            DragValue::new(&mut pos[0])
                .prefix("X:")
                .speed(0.25)
                .range(-30.0..=30.0),
        );
        if rx.changed() {
            record_undo_source(undo_src, &rx);
            changed = true;
        }
        let ry = ui.add(
            DragValue::new(&mut pos[1])
                .prefix("Y:")
                .speed(0.25)
                .range(-30.0..=30.0),
        );
        if ry.changed() {
            record_undo_source(undo_src, &ry);
            changed = true;
        }
    });
    changed
}

fn override_f32_row(
    ui: &mut Ui,
    label: &str,
    slot: &mut Option<f32>,
    base_val: f32,
    range: std::ops::RangeInclusive<f32>,
    undo_src: &mut Option<(egui::Id, bool)>,
) -> bool {
    let mut changed = false;
    let mut enabled = slot.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut enabled, label).changed() {
            *slot = if enabled { Some(base_val) } else { None };
            *undo_src = None;
            changed = true;
        }
        if let Some(val) = slot {
            let resp = ui.add(DragValue::new(val).speed(1.0).range(range));
            if resp.changed() {
                record_undo_source(undo_src, &resp);
                changed = true;
            }
        } else {
            ui.label(
                RichText::new(format!("(base: {base_val:.0})"))
                    .color(TEXT_MUTED)
                    .size(11.0),
            );
        }
    });
    changed
}

fn stat_f32(
    ui: &mut Ui,
    label: &str,
    val: &mut f32,
    speed: f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(format!("{label}:"));
        if ui
            .add(DragValue::new(val).speed(speed).range(range))
            .changed()
        {
            changed = true;
        }
    });
    changed
}

fn obstacle_label(kind: ObstacleKind) -> &'static str {
    match kind {
        ObstacleKind::ConcretePillar => "Concrete Pillar",
        ObstacleKind::SpaetiBollard => "Späti Bollard",
        ObstacleKind::UBahnBeam => "U-Bahn Beam",
    }
}

fn crate_drop_short(drop: SupplyDropKind) -> &'static str {
    match drop {
        SupplyDropKind::SignalShards(_) => "Signal Shards",
        SupplyDropKind::BatteryHp(_) => "Battery HP",
        SupplyDropKind::CryoHeatVent => "Cryo Heat Vent",
    }
}

fn biome_accent_color(biome: BiomeKind) -> Color32 {
    match biome {
        BiomeKind::BoilerCourtyard => SODIUM_AMBER,
        BiomeKind::UBahnTunnel => Color32::from_rgb(230, 190, 58),
        BiomeKind::Switchyard | BiomeKind::SubstationBoss | BiomeKind::KottiClub => ACID_MAGENTA,
        _ => NEON_CYAN,
    }
}

fn tool_short_name(tool: EditorTool) -> &'static str {
    match tool {
        EditorTool::Select => "SELECT / DRAG",
        EditorTool::PlaceEntry => "PLACE ENTRY",
        EditorTool::PlaceExit => "PLACE EXIT",
        EditorTool::PlaceEnemy(k) => enemy_visual_meta(k).0,
        EditorTool::PlaceObstacle(k) => obstacle_label(k),
        EditorTool::PlacePylon => "PLACE PYLON",
        EditorTool::PlaceCrate(_) => "PLACE CRATE",
        EditorTool::PlacePickup => "PLACE PICKUP",
        EditorTool::Delete => "DELETE TOOL",
    }
}

fn enemy_short_chip_name(kind: EnemyKind) -> &'static str {
    match kind {
        EnemyKind::SoundcheckDummy => "Soundcheck",
        EnemyKind::GroundHum => "Ground Hum",
        EnemyKind::StaticGlitch => "Static Glitch",
        EnemyKind::NoiseGateTurret => "Noise-Gate",
        EnemyKind::SubGolemBouncer => "Sub-Golem",
        EnemyKind::HiPassDrone => "Hi-Pass Drone",
        EnemyKind::FeedbackSwarmer => "Swarmer",
        EnemyKind::PhaseLinker => "Phase Linker",
        EnemyKind::RadiatorWardenMidBoss => "Rad. Warden",
        EnemyKind::EvictionTransformerBoss => "Transformer",
        EnemyKind::CapacitorTower => "Capacitor",
    }
}

fn selection_world_pos_and_radius(state: &EditorState, sel: Selection) -> Option<(Vec2, f32)> {
    match sel {
        Selection::None => None,
        Selection::Entry => Some((
            Vec2::new(state.level.entry_point[0], state.level.entry_point[1]),
            0.55,
        )),
        Selection::Exit => state
            .level
            .exit_point
            .map(|p| (Vec2::new(p[0], p[1]), 0.75)),
        Selection::Enemy { wave, index } => state
            .level
            .waves
            .get(wave)
            .and_then(|w| w.enemies.get(index))
            .map(|e| (Vec2::new(e.pos[0], e.pos[1]), state.enemies.get(e.kind).radius)),
        Selection::Obstacle(i) => state
            .level
            .obstacles
            .get(i)
            .map(|o| (Vec2::new(o.pos[0], o.pos[1]), o.radius)),
        Selection::Pylon(i) => state
            .level
            .pylons
            .get(i)
            .map(|p| (Vec2::new(p.pos[0], p.pos[1]), 0.6)),
        Selection::Crate(i) => state
            .level
            .crates
            .get(i)
            .map(|c| (Vec2::new(c.pos[0], c.pos[1]), 0.58)),
        Selection::Pickup(i) => state
            .level
            .pickups
            .get(i)
            .map(|p| (Vec2::new(p.pos[0], p.pos[1]), 0.5)),
    }
}
