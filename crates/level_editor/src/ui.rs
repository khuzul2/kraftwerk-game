//! Dark-Berlin IDE `egui 0.38` UI, interactive 2:1 Isometric & Top-Down CAD overlays,
//! and 3-tab Entity / Level / `enemies.ron` Inspector for `kraftwerk_editor`.

use egui::epaint::PathStroke;
use egui::{
    Align2, Button, Color32, ComboBox, Context, CornerRadius, DragValue, FontId, Frame, Key,
    Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui,
    Vec2 as EguiVec2, Window,
};
use game_data::{
    AoiPaletteId, BeatPlatformKind, BeatSubdiv, BiomeKind, DrumInstrument, EnemyBehaviorSpec,
    EnemyKind, EnemySpawnSpec, ObstacleKind, OwnedDialogueBeat, PadZoneKind, ParallaxTheme,
    PlatformKind, RailSurgeConfig, SpectrumBandTarget, StagePerspective, SupplyDropKind,
    WaveDefinition, WaveformKind, WorldRect,
};
use glam::Vec2;

use crate::state::{
    enemy_visual_meta, EditorState, EditorTool, EditorViewMode, InspectorTab, ResizeHandle,
    Selection, ALL_DARK_SCALES, COMBAT_ENEMY_KINDS, EDITOR_PIXELS_PER_UNIT,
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
            if i.key_pressed(Key::F) {
                state.fit_camera_to_level();
            }
            if i.key_pressed(Key::Tab) {
                state.view_mode = state.view_mode.toggled_for_perspective(state.level.perspective);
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
                if state.level.perspective == StagePerspective::SideScroll25D {
                    let ss_active = state.view_mode == EditorViewMode::SideScroll25D;
                    if ui
                        .selectable_label(ss_active, "2.5D")
                        .on_hover_text("Live 2.5D Side-Scrolling vector preview [Tab]")
                        .clicked()
                    {
                        state.view_mode = EditorViewMode::SideScroll25D;
                    }
                    if ui
                        .selectable_label(!ss_active, "CAD")
                        .on_hover_text("Crisp 2D Ortho CAD schematic (+Y up) [Tab]")
                        .clicked()
                    {
                        state.view_mode = EditorViewMode::OrthoSchematic;
                    }
                } else {
                    let iso_active = state.view_mode == EditorViewMode::Isometric2To1;
                    if ui
                        .selectable_label(iso_active, "ISO")
                        .on_hover_text("Live 2:1 Isometric Berlin vector preview [Tab]")
                        .clicked()
                    {
                        state.view_mode = EditorViewMode::Isometric2To1;
                    }
                    if ui
                        .selectable_label(!iso_active, "TOP")
                        .on_hover_text("Crisp top-down CAD grid view [Tab]")
                        .clicked()
                    {
                        state.view_mode = EditorViewMode::TopDownGrid;
                    }
                }

                ui.separator();
                if ui
                    .button("FIT")
                    .on_hover_text("Auto-fit camera to whole stage [F]")
                    .clicked()
                {
                    state.fit_camera_to_level();
                }
                ui.checkbox(&mut state.snap_grid, "Snap")
                    .on_hover_text("Toggle 0.5m grid snap [G]");
                ui.checkbox(&mut state.show_colliders, "Col")
                    .on_hover_text("Show collision overlays");
                ui.checkbox(&mut state.show_ranges, "Rng")
                    .on_hover_text("Show range rings & patrol/trigger bounds");

                // Live In-Editor Musical Scrubbing Bar (Channels 1..4 + Beat Step B1..B4)
                ui.separator();
                for (ch, lbl) in [(0usize, "1:LD"), (1, "2:BS"), (2, "3:PD"), (3, "4:BT")] {
                    let on = ((state.editor_channel_mask >> ch) & 1) != 0;
                    if ui
                        .selectable_label(
                            on,
                            RichText::new(lbl)
                                .size(10.5)
                                .color(if on { NEON_CYAN } else { TEXT_MUTED }),
                        )
                        .on_hover_text("Scrub Channel Active/Mute state in live preview")
                        .clicked()
                    {
                        state.editor_channel_mask ^= 1 << ch;
                    }
                }
                for step in 0..4u8 {
                    let sel = state.editor_beat_step == step;
                    if ui
                        .selectable_label(
                            sel,
                            RichText::new(format!("B{}", step + 1))
                                .size(10.5)
                                .color(if sel { SODIUM_AMBER } else { TEXT_MUTED }),
                        )
                        .on_hover_text("Scrub 4-beat step (preview KickPistons & Clank alternation)")
                        .clicked()
                    {
                        state.editor_beat_step = step;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let play_btn = Button::new(
                        RichText::new("[>] PLAYTEST")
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
                // 3b. 2.5D Side-Scroll Geometry & Musical Mechanics Tools
                section_header(ui, "2.5D GEOMETRY");
                ui.horizontal(|ui| {
                    let active = matches!(state.tool, EditorTool::DrawPlatform(_));
                    if ui
                        .selectable_label(
                            active,
                            RichText::new("Plat").color(if active { NEON_CYAN } else { TEXT_LIGHT }),
                        )
                        .on_hover_text("Click & drag to draw a 2.5D platform")
                        .clicked()
                    {
                        state.tool = EditorTool::DrawPlatform(state.selected_platform_kind);
                    }
                    ComboBox::from_id_salt("tool_plat_kind")
                        .width(136.0)
                        .selected_text(platform_kind_label(state.selected_platform_kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                PlatformKind::SolidBlock,
                                PlatformKind::OneWayLedge,
                                PlatformKind::MovingRail,
                                PlatformKind::BrittleGrate,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut state.selected_platform_kind,
                                        kind,
                                        platform_kind_label(kind),
                                    )
                                    .clicked()
                                {
                                    state.tool = EditorTool::DrawPlatform(kind);
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let active = matches!(state.tool, EditorTool::DrawBeatPlatform(_));
                    if ui
                        .selectable_label(
                            active,
                            RichText::new("Beat").color(if active { SODIUM_AMBER } else { TEXT_LIGHT }),
                        )
                        .on_hover_text("Click & drag to draw a Beat-synced platform")
                        .clicked()
                    {
                        state.tool =
                            EditorTool::DrawBeatPlatform(state.selected_beat_platform_kind);
                    }
                    ComboBox::from_id_salt("tool_beat_plat_kind")
                        .width(136.0)
                        .selected_text(beat_plat_kind_label(state.selected_beat_platform_kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                BeatPlatformKind::KickPiston,
                                BeatPlatformKind::Phasing,
                                BeatPlatformKind::ClankAlternatingA,
                                BeatPlatformKind::ClankAlternatingB,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut state.selected_beat_platform_kind,
                                        kind,
                                        beat_plat_kind_label(kind),
                                    )
                                    .clicked()
                                {
                                    state.tool = EditorTool::DrawBeatPlatform(kind);
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let active = matches!(state.tool, EditorTool::DrawPadZone(_));
                    if ui
                        .selectable_label(
                            active,
                            RichText::new("PadZ").color(if active { NEON_CYAN } else { TEXT_LIGHT }),
                        )
                        .on_hover_text("Click & drag to draw a Channel 3 Pad traversal zone")
                        .clicked()
                    {
                        state.tool = EditorTool::DrawPadZone(state.selected_pad_zone_kind);
                    }
                    ComboBox::from_id_salt("tool_pad_zone_kind")
                        .width(136.0)
                        .selected_text(pad_zone_kind_label(state.selected_pad_zone_kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                PadZoneKind::HarmonicBridge,
                                PadZoneKind::ThermalUpdraft,
                                PadZoneKind::SkyStep,
                                PadZoneKind::LowGravityAura,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut state.selected_pad_zone_kind,
                                        kind,
                                        pad_zone_kind_label(kind),
                                    )
                                    .clicked()
                                {
                                    state.tool = EditorTool::DrawPadZone(kind);
                                }
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    tool_btn(ui, state, EditorTool::DrawLadder, "Ladder", "Drag vertically to place a climbable ladder");
                    tool_btn(ui, state, EditorTool::DrawSpectrumGate, "SpecGate", "Drag box to place a 3-band Spectrum Gate");
                    tool_btn(ui, state, EditorTool::DrawVistaZone, "Vista", "Drag box to place a camera Vista Zoom zone");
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
        EditorViewMode::Isometric2To1 | EditorViewMode::SideScroll25D => Frame::NONE,
        EditorViewMode::TopDownGrid | EditorViewMode::OrthoSchematic => {
            Frame::new().fill(BG_CANVAS_TOPDOWN)
        }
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
                    state.zoom = (state.zoom * factor).clamp(0.18, 3.0);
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
                    if state.tool == EditorTool::Select {
                        if let Some(handle) = state.hit_test_resize_handle(pos, rect) {
                            state.active_resize_handle = Some(handle);
                            state.dragging = true;
                            state.drag_undo_pushed = false;
                        } else {
                            state.apply_click_place(world_pos);
                        }
                    } else {
                        state.apply_click_place(world_pos);
                    }
                }
            } else if resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let world_pos = state.canvas_to_world(pos, rect);
                    if state.tool.is_box_draw() && state.drag_box_start.is_some() {
                        state.update_drag_box(world_pos);
                    } else if state.tool == EditorTool::Select && state.dragging {
                        state.drag_selected_to(world_pos);
                    }
                }
            }

            if resp.drag_stopped_by(egui::PointerButton::Primary)
                || ui.input(|i| i.pointer.primary_released())
            {
                if state.drag_box_start.is_some() {
                    state.finish_drag_box();
                }
                state.dragging = false;
                state.drag_undo_pushed = false;
                state.active_resize_handle = None;
                state.drag_last_world = None;
            }

            if resp.clicked_by(egui::PointerButton::Secondary) {
                state.tool = EditorTool::Select;
                state.drag_box_start = None;
                state.drag_box_current = None;
                state.dragging = false;
                state.drag_undo_pushed = false;
                state.active_resize_handle = None;
                state.drag_last_world = None;
            }

            let painter = ui.painter_at(rect);

            match state.view_mode {
                EditorViewMode::TopDownGrid => draw_topdown_arena(&painter, state, rect),
                EditorViewMode::OrthoSchematic => draw_ortho_schematic_arena(&painter, state, rect),
                EditorViewMode::Isometric2To1 | EditorViewMode::SideScroll25D => {}
            }

            draw_shared_overlays(&painter, state, rect, resp.hover_pos());
        });

    canvas_rect
}

fn draw_ortho_schematic_arena(painter: &egui::Painter, state: &EditorState, rect: Rect) {
    let min_w = state.canvas_to_world(Pos2::new(rect.left(), rect.bottom()), rect);
    let max_w = state.canvas_to_world(Pos2::new(rect.right(), rect.top()), rect);
    let gx_min = min_w.x.floor() as i32 - 1;
    let gx_max = max_w.x.ceil() as i32 + 1;
    let gy_min = min_w.y.floor() as i32 - 1;
    let gy_max = max_w.y.ceil() as i32 + 1;

    for gx in gx_min..=gx_max {
        let a = state.world_to_canvas(Vec2::new(gx as f32, gy_min as f32), rect);
        let b = state.world_to_canvas(Vec2::new(gx as f32, gy_max as f32), rect);
        let col = if gx == 0 {
            Color32::from_rgba_unmultiplied(0, 245, 212, 60)
        } else if gx % 5 == 0 {
            Color32::from_rgb(30, 38, 60)
        } else {
            Color32::from_rgb(19, 24, 38)
        };
        painter.line_segment([a, b], Stroke::new(1.0, col));
    }
    for gy in gy_min..=gy_max {
        let a = state.world_to_canvas(Vec2::new(gx_min as f32, gy as f32), rect);
        let b = state.world_to_canvas(Vec2::new(gx_max as f32, gy as f32), rect);
        let col = if gy == 0 {
            Color32::from_rgba_unmultiplied(0, 245, 212, 60)
        } else if gy % 5 == 0 {
            Color32::from_rgb(30, 38, 60)
        } else {
            Color32::from_rgb(19, 24, 38)
        };
        painter.line_segment([a, b], Stroke::new(1.0, col));
    }

    // Camera Bounds CAD frame
    if let Some(cb) = state.level.camera_bounds {
        let r = world_rect_to_canvas(state, &cb, rect);
        painter.rect(
            r,
            CornerRadius::ZERO,
            Color32::TRANSPARENT,
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(146, 108, 255, 160)),
            StrokeKind::Inside,
        );
        let cam_lbl_x = (r.left() + 6.0).max(rect.left() + 6.0);
        let cam_lbl_y = (r.top() + 6.0).max(rect.top() + 6.0);
        draw_canvas_tag_pill(
            painter,
            Pos2::new(cam_lbl_x, cam_lbl_y),
            Align2::LEFT_TOP,
            &format!(
                "CAM [{:.0},{:.0}]..[{:.0},{:.0}]",
                cb.min[0], cb.min[1], cb.max[0], cb.max[1]
            ),
            FontId::monospace(8.5),
            Color32::from_rgb(146, 108, 255),
            Color32::from_rgba_unmultiplied(146, 108, 255, 130),
            215,
        );
    }

    // Vista Zones
    for (idx, vz) in state.level.vista_zones.iter().enumerate() {
        let r = world_rect_to_canvas(state, &vz.trigger_rect, rect);
        painter.rect(
            r,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(146, 108, 255, 22),
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(146, 108, 255, 160)),
            StrokeKind::Inside,
        );
        draw_canvas_tag_pill(
            painter,
            Pos2::new(r.left() + 4.0, r.top() + 4.0),
            Align2::LEFT_TOP,
            &format!("VISTA #{idx}"),
            FontId::monospace(8.0),
            Color32::from_rgb(176, 146, 255),
            Color32::from_rgba_unmultiplied(146, 108, 255, 130),
            215,
        );
    }

    // Pad Zones
    for pz in &state.level.pad_zones {
        let r = world_rect_to_canvas(state, &pz.rect, rect);
        let pad_on = (state.editor_channel_mask & 0b0100) != 0;
        let alpha = if pad_on { 65 } else { 24 };
        let col = match pz.kind {
            PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep => NEON_CYAN,
            PadZoneKind::ThermalUpdraft => Color32::from_rgb(102, 217, 255),
            PadZoneKind::LowGravityAura => Color32::from_rgb(146, 108, 255),
        };
        painter.rect(
            r,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha),
            Stroke::new(1.5, col),
            StrokeKind::Inside,
        );
        draw_canvas_tag_pill(
            painter,
            r.center(),
            Align2::CENTER_CENTER,
            pad_zone_short_label(pz.kind),
            FontId::monospace(8.0),
            col,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120),
            215,
        );
    }

    // Platforms
    for plat in &state.level.platforms {
        let r = world_rect_to_canvas(state, &plat.rect, rect);
        let (fill, stroke) = match plat.kind {
            PlatformKind::SolidBlock => (
                Color32::from_rgb(38, 46, 68),
                Color32::from_rgb(138, 150, 174),
            ),
            PlatformKind::OneWayLedge => (
                Color32::from_rgba_unmultiplied(0, 245, 212, 42),
                NEON_CYAN,
            ),
            PlatformKind::MovingRail => (
                Color32::from_rgba_unmultiplied(61, 245, 156, 48),
                BATTERY_GREEN,
            ),
            PlatformKind::BrittleGrate => (
                Color32::from_rgba_unmultiplied(255, 158, 44, 52),
                SODIUM_AMBER,
            ),
        };
        painter.rect(r, CornerRadius::ZERO, fill, Stroke::new(1.6, stroke), StrokeKind::Inside);
        if plat.kind == PlatformKind::MovingRail {
            let a = state.world_to_canvas(
                Vec2::new(plat.rect.center()[0], plat.rect.center()[1]),
                rect,
            );
            let b = state.world_to_canvas(
                Vec2::new(
                    plat.rect.center()[0] + plat.end_offset[0],
                    plat.rect.center()[1] + plat.end_offset[1],
                ),
                rect,
            );
            painter.line_segment([a, b], Stroke::new(1.6, BATTERY_GREEN));
            painter.circle_filled(b, 3.5, BATTERY_GREEN);
        }
        draw_canvas_tag_pill(
            painter,
            Pos2::new(r.center().x, r.top() + 3.0),
            Align2::CENTER_TOP,
            platform_short_label(plat.kind),
            FontId::monospace(8.0),
            stroke,
            Color32::from_rgba_unmultiplied(stroke.r(), stroke.g(), stroke.b(), 110),
            215,
        );
    }

    // Beat Platforms (responding live to Musical Scrubbing Bar!)
    let vis = state.build_sidescroll_visual_state();
    let beat_muted = (state.editor_channel_mask & 0b1000) == 0;
    for (idx, bp) in state.level.beat_platforms.iter().enumerate() {
        let active = vis.beat_platform_active.get(idx).copied().unwrap_or(true);
        let lift = vis.beat_platform_lifts.get(idx).copied().unwrap_or(0.0);
        let lifted_rect = WorldRect::new(
            [bp.rect.min[0], bp.rect.min[1] + lift],
            [bp.rect.max[0], bp.rect.max[1] + lift],
        );
        let r = world_rect_to_canvas(state, &lifted_rect, rect);
        let col = if beat_muted {
            SODIUM_AMBER
        } else if active {
            ACID_MAGENTA
        } else {
            TEXT_MUTED
        };
        painter.rect(
            r,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if active { 65 } else { 18 }),
            Stroke::new(1.8, col),
            StrokeKind::Inside,
        );
        let bp_lbl = if beat_muted {
            "[LOCKED]".to_string()
        } else {
            format!("{} {}", beat_plat_short_label(bp.kind), if active { "ON" } else { "OFF" })
        };
        draw_canvas_tag_pill(
            painter,
            Pos2::new(r.center().x, r.top() - 4.0),
            Align2::CENTER_BOTTOM,
            &bp_lbl,
            FontId::monospace(8.0),
            col,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120),
            215,
        );
    }

    // Ladders
    for lad in &state.level.ladders {
        let hw = (lad.width * 0.5).max(0.35);
        let l0 = state.world_to_canvas(Vec2::new(lad.x - hw, lad.y_min), rect);
        let l1 = state.world_to_canvas(Vec2::new(lad.x - hw, lad.y_max), rect);
        let r0 = state.world_to_canvas(Vec2::new(lad.x + hw, lad.y_min), rect);
        let r1 = state.world_to_canvas(Vec2::new(lad.x + hw, lad.y_max), rect);
        painter.line_segment([l0, l1], Stroke::new(2.0, NEON_CYAN));
        painter.line_segment([r0, r1], Stroke::new(2.0, NEON_CYAN));
        let mut y = lad.y_min + 0.35;
        while y < lad.y_max {
            let a = state.world_to_canvas(Vec2::new(lad.x - hw, y), rect);
            let b = state.world_to_canvas(Vec2::new(lad.x + hw, y), rect);
            painter.line_segment([a, b], Stroke::new(1.2, TEXT_LIGHT));
            y += 0.45;
        }
    }

    // Spectrum Gates
    for (idx, sg) in state.level.spectrum_gates.iter().enumerate() {
        let r = world_rect_to_canvas(state, &sg.rect, rect);
        let is_open = vis.gate_open.get(idx).copied().unwrap_or(false);
        let col = if is_open { BATTERY_GREEN } else { ACID_MAGENTA };
        painter.rect(
            r,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if is_open { 24 } else { 65 }),
            Stroke::new(2.0, col),
            StrokeKind::Inside,
        );
        let tag = if sg.label.is_empty() { "GATE" } else { &sg.label };
        draw_canvas_tag_pill(
            painter,
            Pos2::new(r.center().x, r.top() - 6.0),
            Align2::CENTER_BOTTOM,
            &format!("{tag} ({})", if is_open { "OPEN" } else { "SEALED" }),
            FontId::monospace(8.0),
            col,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120),
            215,
        );
    }

    // Pylons, Crates, Pickups & Enemies
    let scale = EDITOR_PIXELS_PER_UNIT * state.zoom;
    for pylon in &state.level.pylons {
        let c = state.world_to_canvas(Vec2::new(pylon.pos[0], pylon.pos[1]), rect);
        painter.circle(
            c,
            (0.55 * scale).max(7.0),
            Color32::from_rgba_unmultiplied(0, 245, 212, 70),
            Stroke::new(1.8, NEON_CYAN),
        );
        painter.text(c, Align2::CENTER_CENTER, "P", FontId::monospace(9.5), NEON_CYAN);
    }
    for cr in &state.level.crates {
        let c = state.world_to_canvas(Vec2::new(cr.pos[0], cr.pos[1]), rect);
        let half = (0.45 * scale).max(6.0);
        painter.rect(
            Rect::from_center_size(c, EguiVec2::splat(half * 2.0)),
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(255, 158, 44, 65),
            Stroke::new(1.5, SODIUM_AMBER),
            StrokeKind::Inside,
        );
    }
    for (w_idx, wave) in state.level.waves.iter().enumerate() {
        if state.active_wave.is_some_and(|f| f != w_idx) {
            continue;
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
        }
    }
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

    // 2b. Wave Trigger Bounds & Enemy Patrol Spans (2.5D)
    if state.show_ranges {
        for (w_idx, wave) in state.level.waves.iter().enumerate() {
            if state.active_wave.is_some_and(|f| f != w_idx) {
                continue;
            }
            if let Some(tb) = wave.trigger_bounds {
                let r = world_rect_to_canvas(state, &tb, rect);
                painter.rect(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(255, 158, 44, 14),
                    Stroke::new(1.3, SODIUM_AMBER),
                    StrokeKind::Inside,
                );
                painter.text(
                    Pos2::new(r.left() + 5.0, r.top() + 4.0),
                    Align2::LEFT_TOP,
                    format!("WAVE {} TRIGGER", w_idx + 1),
                    FontId::monospace(8.5),
                    SODIUM_AMBER,
                );
            }
            for spec in &wave.enemies {
                if let EnemyBehaviorSpec::Patrol { min_x, max_x } = spec.behavior {
                    let a = state.world_to_canvas(Vec2::new(min_x, spec.pos[1] + 0.15), rect);
                    let b = state.world_to_canvas(Vec2::new(max_x, spec.pos[1] + 0.15), rect);
                    painter.line_segment([a, b], Stroke::new(1.8, SODIUM_AMBER));
                    painter.circle_filled(a, 3.0, SODIUM_AMBER);
                    painter.circle_filled(b, 3.0, SODIUM_AMBER);
                }
            }
        }
    }

    // 6. Active Selection Ring / 8-Handle Resize Gizmos + Hover Highlight / Drag-Box Ghost
    if let Some(sel_rect) = state.selection_world_rect(state.selection) {
        let sr = world_rect_to_canvas(state, &sel_rect, rect);
        painter.rect(
            sr,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 245, 212, 24),
            Stroke::new(2.2, NEON_CYAN),
            StrokeKind::Outside,
        );
        if state.tool == EditorTool::Select {
            for handle in ResizeHandle::ALL {
                let hp = state.world_to_canvas(handle.world_pos(&sel_rect), rect);
                let hr = Rect::from_center_size(hp, EguiVec2::splat(8.0));
                painter.rect(
                    hr,
                    CornerRadius::same(1),
                    NEON_CYAN,
                    Stroke::new(1.2, BG_INK),
                    StrokeKind::Outside,
                );
            }
        }
    } else if let Selection::Ladder(i) = state.selection {
        if let Some(lad) = state.level.ladders.get(i) {
            let hw = (lad.width * 0.5).max(0.4);
            let lr = world_rect_to_canvas(
                state,
                &WorldRect::new([lad.x - hw, lad.y_min], [lad.x + hw, lad.y_max]),
                rect,
            );
            painter.rect(
                lr,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 245, 212, 28),
                Stroke::new(2.2, NEON_CYAN),
                StrokeKind::Outside,
            );
        }
    } else if let Some((sel_world, sel_r)) = selection_world_pos_and_radius(state, state.selection) {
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

    // Rubber-band box/ladder preview while dragging a creation tool
    if let (Some(start), Some(curr)) = (state.drag_box_start, state.drag_box_current) {
        if state.tool == EditorTool::DrawLadder {
            let y0 = start.y.min(curr.y);
            let y1 = start.y.max(curr.y).max(y0 + 0.5);
            let lr = world_rect_to_canvas(
                state,
                &WorldRect::new([start.x - 0.45, y0], [start.x + 0.45, y1]),
                rect,
            );
            painter.rect(
                lr,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 245, 212, 42),
                Stroke::new(2.0, NEON_CYAN),
                StrokeKind::Inside,
            );
        } else {
            let wr = WorldRect::new(
                [start.x.min(curr.x), start.y.min(curr.y)],
                [start.x.max(curr.x), start.y.max(curr.y)],
            );
            let sr = world_rect_to_canvas(state, &wr, rect);
            painter.rect(
                sr,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 245, 212, 36),
                Stroke::new(2.0, NEON_CYAN),
                StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(sr.center().x, sr.top() - 6.0),
                Align2::CENTER_BOTTOM,
                format!("{:.1}m x {:.1}m", wr.width(), wr.height()),
                FontId::monospace(9.5),
                NEON_CYAN,
            );
        }
    } else if let Some(hp) = hover_pos.filter(|p| rect.contains(*p)) {
        let world_hover = state.canvas_to_world(hp, rect);
        match state.tool {
            EditorTool::Select | EditorTool::Delete => {
                let hit = state.hit_test(world_hover);
                if hit != Selection::None && hit != state.selection {
                    let ring_col = if state.tool == EditorTool::Delete {
                        SODIUM_AMBER
                    } else {
                        Color32::WHITE
                    };
                    if let Some(hr) = state.selection_world_rect(hit) {
                        let sr = world_rect_to_canvas(state, &hr, rect);
                        painter.rect(
                            sr,
                            CornerRadius::ZERO,
                            Color32::TRANSPARENT,
                            Stroke::new(2.0, ring_col),
                            StrokeKind::Outside,
                        );
                    } else if let Some((hw, hr)) = selection_world_pos_and_radius(state, hit) {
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
            tool if tool.is_box_draw() => {
                let snapped = state.snap_and_clamp(world_hover);
                let gc = state.world_to_canvas(snapped, rect);
                painter.line_segment(
                    [Pos2::new(gc.x - 10.0, gc.y), Pos2::new(gc.x + 10.0, gc.y)],
                    Stroke::new(1.5, NEON_CYAN),
                );
                painter.line_segment(
                    [Pos2::new(gc.x, gc.y - 10.0), Pos2::new(gc.x, gc.y + 10.0)],
                    Stroke::new(1.5, NEON_CYAN),
                );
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
                    _ => unreachable!(),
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

    // Bottom-right status pill: <filename>* · [<parallax_theme or biome>] (+ optional status_toast)
    let file_name = state
        .current_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unsaved")
        .trim_end_matches(".level.ron");
    let dirty_mark = if state.dirty { "*" } else { "" };
    let biome_or_theme = if state.level.perspective == StagePerspective::SideScroll25D {
        parallax_theme_label(state.level.parallax_theme)
    } else {
        state.level.biome.name()
    };
    let status_str = if let Some((toast, _)) = &state.status_toast {
        format!("{file_name}{dirty_mark} · [{biome_or_theme}] | {toast}")
    } else {
        format!("{file_name}{dirty_mark} · [{biome_or_theme}]")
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
        EditorViewMode::TopDownGrid
        | EditorViewMode::SideScroll25D
        | EditorViewMode::OrthoSchematic => {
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
            if state.level.perspective == StagePerspective::SideScroll25D {
                ui.add_space(4.0);
                ui.label(format!("Platforms: {}", state.level.platforms.len()));
                ui.label(format!("Ladders: {}", state.level.ladders.len()));
                ui.label(format!("Beat Plats: {}", state.level.beat_platforms.len()));
                ui.label(format!("Pad Zones: {}", state.level.pad_zones.len()));
                ui.label(format!("Spec Gates: {}", state.level.spectrum_gates.len()));
            }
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

            ui.add_space(4.0);
            section_header(ui, "2.5D BEHAVIOR");
            let beh_lbl = match edited.behavior {
                EnemyBehaviorSpec::Stationary => "Stationary",
                EnemyBehaviorSpec::Patrol { .. } => "Patrol",
                EnemyBehaviorSpec::HoverSine { .. } => "HoverSine",
                EnemyBehaviorSpec::GuardLedge => "GuardLedge",
                EnemyBehaviorSpec::BossArena => "BossArena",
            };
            ui.horizontal(|ui| {
                ui.label("Behavior:");
                ComboBox::from_id_salt("sel_enemy_behavior")
                    .selected_text(beh_lbl)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(matches!(edited.behavior, EnemyBehaviorSpec::Stationary), "Stationary")
                            .clicked()
                        {
                            edited.behavior = EnemyBehaviorSpec::Stationary;
                            changed = true;
                        }
                        if ui
                            .selectable_label(matches!(edited.behavior, EnemyBehaviorSpec::Patrol { .. }), "Patrol")
                            .clicked()
                        {
                            edited.behavior = EnemyBehaviorSpec::Patrol {
                                min_x: edited.pos[0] - 3.0,
                                max_x: edited.pos[0] + 3.0,
                            };
                            changed = true;
                        }
                        if ui
                            .selectable_label(matches!(edited.behavior, EnemyBehaviorSpec::HoverSine { .. }), "HoverSine")
                            .clicked()
                        {
                            edited.behavior = EnemyBehaviorSpec::HoverSine {
                                amp_y: 0.8,
                                freq_hz: 1.2,
                            };
                            changed = true;
                        }
                        if ui
                            .selectable_label(matches!(edited.behavior, EnemyBehaviorSpec::GuardLedge), "GuardLedge")
                            .clicked()
                        {
                            edited.behavior = EnemyBehaviorSpec::GuardLedge;
                            changed = true;
                        }
                        if ui
                            .selectable_label(matches!(edited.behavior, EnemyBehaviorSpec::BossArena), "BossArena")
                            .clicked()
                        {
                            edited.behavior = EnemyBehaviorSpec::BossArena;
                            changed = true;
                        }
                    });
            });
            match &mut edited.behavior {
                EnemyBehaviorSpec::Patrol { min_x, max_x } => {
                    ui.horizontal(|ui| {
                        ui.label("Span X:");
                        let r0 = ui.add(DragValue::new(min_x).speed(0.25).range(-80.0..=80.0));
                        let r1 = ui.add(DragValue::new(max_x).speed(0.25).range(-80.0..=80.0));
                        if *min_x > *max_x {
                            *max_x = *min_x;
                        }
                        if r0.changed() {
                            record_undo_source(&mut undo_src, &r0);
                            changed = true;
                        }
                        if r1.changed() {
                            record_undo_source(&mut undo_src, &r1);
                            changed = true;
                        }
                    });
                }
                EnemyBehaviorSpec::HoverSine { amp_y, freq_hz } => {
                    ui.horizontal(|ui| {
                        ui.label("Amp Y / Hz:");
                        let r0 = ui.add(DragValue::new(amp_y).speed(0.1).range(0.0..=6.0));
                        let r1 = ui.add(DragValue::new(freq_hz).speed(0.1).range(0.1..=5.0));
                        if r0.changed() {
                            record_undo_source(&mut undo_src, &r0);
                            changed = true;
                        }
                        if r1.changed() {
                            record_undo_source(&mut undo_src, &r1);
                            changed = true;
                        }
                    });
                }
                _ => {}
            }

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
                moved.behavior = edited.behavior;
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
        Selection::Platform(i) => {
            if let Some(plat) = state.level.platforms.get(i).copied() {
                section_header(ui, &format!("PLATFORM #{i}"));
                let mut edited = plat;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                ui.horizontal(|ui| {
                    ui.label("Kind:");
                    ComboBox::from_id_salt("sel_plat_kind")
                        .selected_text(platform_kind_label(edited.kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                PlatformKind::SolidBlock,
                                PlatformKind::OneWayLedge,
                                PlatformKind::MovingRail,
                                PlatformKind::BrittleGrate,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.kind, kind, platform_kind_label(kind))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                if edit_world_rect_rows(ui, &mut edited.rect, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Depth Z:");
                    let r = ui.add(DragValue::new(&mut edited.depth_z).speed(0.1).range(0.0..=5.0));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if edited.kind == PlatformKind::MovingRail {
                    if edit_vec2_row(ui, "End Offset", &mut edited.end_offset, &mut undo_src) {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Cycle Bars:");
                        let r = ui.add(DragValue::new(&mut edited.cycle_bars).range(1..=16));
                        if r.changed() {
                            record_undo_source(&mut undo_src, &r);
                            changed = true;
                        }
                    });
                }
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.platforms[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::Ladder(i) => {
            if let Some(lad) = state.level.ladders.get(i).copied() {
                section_header(ui, &format!("LADDER #{i}"));
                let mut edited = lad;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                ui.horizontal(|ui| {
                    ui.label("X / Width:");
                    let rx = ui.add(DragValue::new(&mut edited.x).speed(0.25).range(-80.0..=80.0));
                    let rw = ui.add(DragValue::new(&mut edited.width).speed(0.05).range(0.3..=3.0));
                    if rx.changed() {
                        record_undo_source(&mut undo_src, &rx);
                        changed = true;
                    }
                    if rw.changed() {
                        record_undo_source(&mut undo_src, &rw);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Y Min / Max:");
                    let r0 = ui.add(DragValue::new(&mut edited.y_min).speed(0.25).range(-80.0..=80.0));
                    let r1 = ui.add(DragValue::new(&mut edited.y_max).speed(0.25).range(-80.0..=80.0));
                    if edited.y_min > edited.y_max - 0.5 {
                        edited.y_max = edited.y_min + 0.5;
                    }
                    if r0.changed() {
                        record_undo_source(&mut undo_src, &r0);
                        changed = true;
                    }
                    if r1.changed() {
                        record_undo_source(&mut undo_src, &r1);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.ladders[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::BeatPlatform(i) => {
            if let Some(bp) = state.level.beat_platforms.get(i).copied() {
                section_header(ui, &format!("BEAT PLATFORM #{i}"));
                let mut edited = bp;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                ui.horizontal(|ui| {
                    ui.label("Kind:");
                    ComboBox::from_id_salt("sel_bp_kind")
                        .selected_text(beat_plat_kind_label(edited.kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                BeatPlatformKind::Phasing,
                                BeatPlatformKind::KickPiston,
                                BeatPlatformKind::ClankAlternatingA,
                                BeatPlatformKind::ClankAlternatingB,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.kind, kind, beat_plat_kind_label(kind))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                if edit_world_rect_rows(ui, &mut edited.rect, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Beats:");
                    for b in 0..4u8 {
                        let mut on = ((edited.active_beats_mask >> b) & 1) != 0;
                        if ui.checkbox(&mut on, format!("B{}", b + 1)).changed() {
                            if on {
                                edited.active_beats_mask |= 1 << b;
                            } else if (edited.active_beats_mask & !(1 << b)) != 0 {
                                edited.active_beats_mask &= !(1 << b);
                            }
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Subdiv:");
                    ComboBox::from_id_salt("sel_bp_subdiv")
                        .selected_text(match edited.subdivision {
                            BeatSubdiv::Quarter => "Quarter",
                            BeatSubdiv::Eighth => "Eighth",
                        })
                        .show_ui(ui, |ui| {
                            if ui.selectable_value(&mut edited.subdivision, BeatSubdiv::Quarter, "Quarter").clicked() {
                                changed = true;
                            }
                            if ui.selectable_value(&mut edited.subdivision, BeatSubdiv::Eighth, "Eighth").clicked() {
                                changed = true;
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Piston Lift (m):");
                    let r = ui.add(DragValue::new(&mut edited.piston_lift).speed(0.1).range(0.0..=12.0));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if ui.checkbox(&mut edited.one_way, "One-Way Ledge").changed() {
                    changed = true;
                }
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.beat_platforms[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::PadZone(i) => {
            if let Some(pz) = state.level.pad_zones.get(i).copied() {
                section_header(ui, &format!("PAD ZONE #{i}"));
                let mut edited = pz;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                ui.horizontal(|ui| {
                    ui.label("Kind:");
                    ComboBox::from_id_salt("sel_pz_kind")
                        .selected_text(pad_zone_kind_label(edited.kind))
                        .show_ui(ui, |ui| {
                            for kind in [
                                PadZoneKind::HarmonicBridge,
                                PadZoneKind::ThermalUpdraft,
                                PadZoneKind::SkyStep,
                                PadZoneKind::LowGravityAura,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.kind, kind, pad_zone_kind_label(kind))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                if edit_world_rect_rows(ui, &mut edited.rect, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Lift Force:");
                    let r = ui.add(DragValue::new(&mut edited.lift_force).speed(0.5).range(-10.0..=50.0));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Min Cutoff Hz:");
                    let r = ui.add(DragValue::new(&mut edited.min_cutoff_hz).speed(50.0).range(0.0..=6000.0));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.pad_zones[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::SpectrumGate(i) => {
            if let Some(sg) = state.level.spectrum_gates.get(i).cloned() {
                section_header(ui, &format!("SPECTRUM GATE #{i}"));
                let mut edited = sg;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                if edit_world_rect_rows(ui, &mut edited.rect, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Target Band:");
                    ComboBox::from_id_salt("sel_sg_band")
                        .selected_text(spectrum_band_label(edited.target_band))
                        .show_ui(ui, |ui| {
                            for b in [
                                SpectrumBandTarget::Low,
                                SpectrumBandTarget::Mid,
                                SpectrumBandTarget::High,
                                SpectrumBandTarget::TotalEnergy,
                                SpectrumBandTarget::MasteredFlow,
                            ] {
                                if ui
                                    .selectable_value(&mut edited.target_band, b, spectrum_band_label(b))
                                    .clicked()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Min Thresh:");
                    let r = ui.add(Slider::new(&mut edited.min_threshold, 0.0..=1.2));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                let mut has_max = edited.max_threshold.is_some();
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut has_max, "Max Thresh:").changed() {
                        edited.max_threshold = if has_max {
                            Some((edited.min_threshold + 0.35).min(1.5))
                        } else {
                            None
                        };
                        changed = true;
                    }
                    if let Some(max_t) = &mut edited.max_threshold {
                        let r = ui.add(DragValue::new(max_t).speed(0.05).range(edited.min_threshold..=1.5));
                        if r.changed() {
                            record_undo_source(&mut undo_src, &r);
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Sustain (s):");
                    let r = ui.add(DragValue::new(&mut edited.sustain_secs).speed(0.05).range(0.0..=5.0));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if ui.checkbox(&mut edited.stay_open_once_breached, "Stay Open Once Breached").changed() {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Label:");
                    let r = ui.text_edit_singleline(&mut edited.label);
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.spectrum_gates[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::VistaZone(i) => {
            if let Some(vz) = state.level.vista_zones.get(i).copied() {
                section_header(ui, &format!("VISTA ZONE #{i}"));
                let mut edited = vz;
                let mut changed = false;
                let mut undo_src: Option<(egui::Id, bool)> = None;
                if edit_world_rect_rows(ui, &mut edited.trigger_rect, &mut undo_src) {
                    changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Zoom Scale:");
                    let r = ui.add(Slider::new(&mut edited.zoom_scale, 0.40..=1.40));
                    if r.changed() {
                        record_undo_source(&mut undo_src, &r);
                        changed = true;
                    }
                });
                if changed {
                    apply_coalesced_undo(state, undo_src);
                    state.level.vista_zones[i] = edited;
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("DELETE").color(ACID_MAGENTA)).clicked() {
                    state.delete_selected();
                }
            } else {
                state.selection = Selection::None;
            }
        }
        Selection::CameraBounds => {
            if let Some(mut cb) = state.level.camera_bounds {
                section_header(ui, "CAMERA BOUNDS");
                let mut undo_src: Option<(egui::Id, bool)> = None;
                if edit_world_rect_rows(ui, &mut cb, &mut undo_src) {
                    apply_coalesced_undo(state, undo_src);
                    state.level.camera_bounds = Some(cb);
                    state.dirty = true;
                }
                ui.add_space(6.0);
                if ui.button(RichText::new("CLEAR BOUNDS").color(ACID_MAGENTA)).clicked() {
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
                .range(6.0..=80.0),
        );
        if rx.changed() {
            record_undo_source(&mut undo_src, &rx);
            changed = true;
        }
        let ry = ui.add(
            DragValue::new(&mut lvl.arena_half_size[1])
                .speed(0.5)
                .range(5.0..=60.0),
        );
        if ry.changed() {
            record_undo_source(&mut undo_src, &ry);
            changed = true;
        }
    });

    ui.add_space(6.0);
    section_header(ui, "2.5D SIDE-SCROLLING");
    let prev_persp = lvl.perspective;
    ui.horizontal(|ui| {
        ui.label("Perspective:");
        ComboBox::from_id_salt("lvl_perspective")
            .selected_text(match lvl.perspective {
                StagePerspective::Isometric2To1 => "2:1 Isometric",
                StagePerspective::SideScroll25D => "2.5D Side-Scroll",
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(
                        &mut lvl.perspective,
                        StagePerspective::Isometric2To1,
                        "2:1 Isometric",
                    )
                    .clicked()
                {
                    changed = true;
                }
                if ui
                    .selectable_value(
                        &mut lvl.perspective,
                        StagePerspective::SideScroll25D,
                        "2.5D Side-Scroll",
                    )
                    .clicked()
                {
                    changed = true;
                }
            });
    });
    if lvl.perspective != prev_persp {
        state.view_mode = EditorViewMode::default_for_perspective(lvl.perspective);
    }
    ui.horizontal(|ui| {
        ui.label("Parallax:");
        ComboBox::from_id_salt("lvl_parallax_theme")
            .selected_text(parallax_theme_label(lvl.parallax_theme))
            .show_ui(ui, |ui| {
                for th in [
                    ParallaxTheme::NeukoellnRain,
                    ParallaxTheme::AltbauShaft,
                    ParallaxTheme::BoilerFoundry,
                    ParallaxTheme::UBahnTunnel,
                    ParallaxTheme::RelayTower,
                    ParallaxTheme::SubstationOverdrive,
                    ParallaxTheme::AnechoicVoid,
                    ParallaxTheme::KottiClub,
                ] {
                    if ui
                        .selectable_value(&mut lvl.parallax_theme, th, parallax_theme_label(th))
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label("Gravity:");
        let r = ui.add(DragValue::new(&mut lvl.gravity).speed(0.5).range(5.0..=80.0));
        if r.changed() {
            record_undo_source(&mut undo_src, &r);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Init Ch:");
        for (ch, lbl) in [(0u8, "1:LD"), (1, "2:BS"), (2, "3:PD"), (3, "4:BT")] {
            let mut on = ((lvl.initial_channel_mask >> ch) & 1) != 0;
            if ui.checkbox(&mut on, lbl).changed() {
                if on {
                    lvl.initial_channel_mask |= 1 << ch;
                } else {
                    lvl.initial_channel_mask &= !(1 << ch);
                }
                state.editor_channel_mask = lvl.initial_channel_mask;
                changed = true;
            }
        }
    });
    let mut has_bounds = lvl.camera_bounds.is_some();
    ui.horizontal(|ui| {
        if ui.checkbox(&mut has_bounds, "Camera Bounds").changed() {
            lvl.camera_bounds = if has_bounds {
                Some(WorldRect::new(
                    [-lvl.arena_half_size[0], -4.0],
                    [lvl.arena_half_size[0], 12.0],
                ))
            } else {
                None
            };
            changed = true;
        }
        if lvl.camera_bounds.is_some() && ui.small_button("Edit Box").clicked() {
            state.selection = Selection::CameraBounds;
            state.inspector_tab = InspectorTab::SelectedEntity;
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
                .range(-100.0..=100.0),
        );
        if rx.changed() {
            record_undo_source(undo_src, &rx);
            changed = true;
        }
        let ry = ui.add(
            DragValue::new(&mut pos[1])
                .prefix("Y:")
                .speed(0.25)
                .range(-100.0..=100.0),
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
        EditorTool::DrawPlatform(k) => platform_kind_label(k),
        EditorTool::DrawLadder => "DRAW LADDER",
        EditorTool::DrawBeatPlatform(k) => beat_plat_kind_label(k),
        EditorTool::DrawPadZone(k) => pad_zone_kind_label(k),
        EditorTool::DrawSpectrumGate => "DRAW SPECTRUM GATE",
        EditorTool::DrawVistaZone => "DRAW VISTA ZONE",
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

fn world_rect_to_canvas(state: &EditorState, wr: &WorldRect, canvas_rect: Rect) -> Rect {
    let tl = state.world_to_canvas(Vec2::new(wr.min[0], wr.max[1]), canvas_rect);
    let br = state.world_to_canvas(Vec2::new(wr.max[0], wr.min[1]), canvas_rect);
    Rect::from_two_pos(tl, br)
}

fn edit_world_rect_rows(
    ui: &mut Ui,
    rect: &mut WorldRect,
    undo_src: &mut Option<(egui::Id, bool)>,
) -> bool {
    let mut changed = false;
    if edit_vec2_row(ui, "Min (m)", &mut rect.min, undo_src) {
        if rect.min[0] > rect.max[0] - 0.5 {
            rect.max[0] = rect.min[0] + 0.5;
        }
        if rect.min[1] > rect.max[1] - 0.5 {
            rect.max[1] = rect.min[1] + 0.5;
        }
        changed = true;
    }
    if edit_vec2_row(ui, "Max (m)", &mut rect.max, undo_src) {
        if rect.max[0] < rect.min[0] + 0.5 {
            rect.min[0] = rect.max[0] - 0.5;
        }
        if rect.max[1] < rect.min[1] + 0.5 {
            rect.min[1] = rect.max[1] - 0.5;
        }
        changed = true;
    }
    changed
}

fn platform_kind_label(k: PlatformKind) -> &'static str {
    match k {
        PlatformKind::SolidBlock => "Solid Block",
        PlatformKind::OneWayLedge => "One-Way Ledge",
        PlatformKind::MovingRail => "Moving Rail",
        PlatformKind::BrittleGrate => "Brittle Grate",
    }
}

fn platform_short_label(k: PlatformKind) -> &'static str {
    match k {
        PlatformKind::SolidBlock => "Solid",
        PlatformKind::OneWayLedge => "1Way",
        PlatformKind::MovingRail => "Rail",
        PlatformKind::BrittleGrate => "Grate",
    }
}

fn beat_plat_kind_label(k: BeatPlatformKind) -> &'static str {
    match k {
        BeatPlatformKind::Phasing => "Phasing",
        BeatPlatformKind::KickPiston => "Kick Piston",
        BeatPlatformKind::ClankAlternatingA => "Clank Alt A",
        BeatPlatformKind::ClankAlternatingB => "Clank Alt B",
    }
}

fn beat_plat_short_label(k: BeatPlatformKind) -> &'static str {
    match k {
        BeatPlatformKind::Phasing => "Phase",
        BeatPlatformKind::KickPiston => "Piston",
        BeatPlatformKind::ClankAlternatingA => "Alt A",
        BeatPlatformKind::ClankAlternatingB => "Alt B",
    }
}

fn pad_zone_kind_label(k: PadZoneKind) -> &'static str {
    match k {
        PadZoneKind::HarmonicBridge => "Harmonic Bridge",
        PadZoneKind::ThermalUpdraft => "Thermal Updraft",
        PadZoneKind::SkyStep => "Sky Step",
        PadZoneKind::LowGravityAura => "Low-Grav Aura",
    }
}

fn pad_zone_short_label(k: PadZoneKind) -> &'static str {
    match k {
        PadZoneKind::HarmonicBridge => "Bridge",
        PadZoneKind::ThermalUpdraft => "Updraft",
        PadZoneKind::SkyStep => "SkyStep",
        PadZoneKind::LowGravityAura => "LowGrav",
    }
}

fn spectrum_band_label(b: SpectrumBandTarget) -> &'static str {
    match b {
        SpectrumBandTarget::Low => "Low",
        SpectrumBandTarget::Mid => "Mid",
        SpectrumBandTarget::High => "High",
        SpectrumBandTarget::TotalEnergy => "Total Energy",
        SpectrumBandTarget::MasteredFlow => "Mastered Flow",
    }
}

fn parallax_theme_label(t: ParallaxTheme) -> &'static str {
    match t {
        ParallaxTheme::NeukoellnRain => "Neukölln Rain",
        ParallaxTheme::AltbauShaft => "Altbau Shaft",
        ParallaxTheme::BoilerFoundry => "Boiler Foundry",
        ParallaxTheme::UBahnTunnel => "U-Bahn Tunnel",
        ParallaxTheme::RelayTower => "Relay Tower",
        ParallaxTheme::SubstationOverdrive => "Substation Overdrive",
        ParallaxTheme::AnechoicVoid => "Anechoic Void",
        ParallaxTheme::KottiClub => "Kotti Club",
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
        Selection::Platform(_)
        | Selection::Ladder(_)
        | Selection::BeatPlatform(_)
        | Selection::PadZone(_)
        | Selection::SpectrumGate(_)
        | Selection::VistaZone(_)
        | Selection::CameraBounds => None,
    }
}
