//! Vector-styled Berlin dark-cyber `egui 0.38` HUD, Title Intro, Victory overlay,
//! and Two-Layer Synth Workbench (Macro Mode + Eurorack Patch Bay).

use egui::{
    Align2, Area, Button, Color32, ComboBox, Context, CornerRadius, FontId, Frame, Id, Margin,
    Order, Pos2, Rect, RichText, ScrollArea, Slider, Stroke, StrokeKind, Ui, Vec2 as EguiVec2,
};
use engine_core::{bjorklund, mask_step, CompiledPatchStats, RenderSnapshot};
use game_data::{
    Act1ZoneId, ArpMode, EnemyKind, FxNode, GroovePreset, LfoTarget, MacroControls, PatchCartridge,
    SynthEngine, Waveform,
};
use synth_dsp::{AudioBackendMode, AudioTelemetry};

pub const BG_INK: Color32 = Color32::from_rgb(11, 13, 20); // #0B0D14
pub const BG_SLATE: Color32 = Color32::from_rgb(18, 22, 36); // #121624
pub const PANEL_BORDER: Color32 = Color32::from_rgb(42, 48, 64); // #2A3040
pub const NEON_CYAN: Color32 = Color32::from_rgb(0, 245, 212); // #00F5D4
pub const ACID_MAGENTA: Color32 = Color32::from_rgb(255, 42, 133); // #FF2A85
pub const SODIUM_AMBER: Color32 = Color32::from_rgb(255, 158, 44); // #FF9E2C
pub const TEXT_LIGHT: Color32 = Color32::from_rgb(228, 234, 244);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 150, 174);

/// User-initiated actions emitted by the `egui` overlay for `app.rs` to apply.
#[derive(Debug, Clone)]
pub enum UiAction {
    StartGame,
    ToggleWorkbench,
    SelectSlot(usize),
    SelectBank(usize),
    ApplyMacro(usize, MacroControls),
    ApplyPatch(usize, Box<PatchCartridge>),
    EquipInventoryPatch(usize, usize),
    FireSoundcheckSlot(usize),
    ImportBase64(usize, String),
    SwitchAudioBackend(AudioBackendMode),
    SetMasterVolume(f32),
    RescanMidi,
    ReturnToHub,
    RestartAct1,
    ToggleEurorackMode(bool),
}

/// Persistent UI state across frames.
#[derive(Debug, Clone)]
pub struct UiState {
    pub workbench_open: bool,
    pub selected_slot: usize,
    pub eurorack_mode: bool,
    pub audio_mode: AudioBackendMode,
    pub master_volume: f32,
    pub import_base64_input: String,
    pub status_message: Option<(String, bool)>,
    pub show_player_down_banner: bool,
    pub text_edit_focused: bool,
    theme_initialized: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self::new()
    }
}

impl UiState {
    pub fn new() -> Self {
        Self {
            workbench_open: false,
            selected_slot: 1, // Default to Lead/Arp for immediate melodic sculpting
            eurorack_mode: false,
            audio_mode: AudioBackendMode::SharedDefault,
            master_volume: 0.85,
            import_base64_input: String::new(),
            status_message: None,
            show_player_down_banner: false,
            text_edit_focused: false,
            theme_initialized: false,
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_ok: bool) {
        self.status_message = Some((msg.into(), is_ok));
    }

    fn ensure_theme(&mut self, ctx: &Context) {
        if self.theme_initialized {
            return;
        }
        self.theme_initialized = true;
        ctx.set_theme(egui::Theme::Dark);
        let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
        let sharp = CornerRadius::same(2);

        style.visuals.dark_mode = true;
        style.visuals.window_fill = Color32::from_rgba_unmultiplied(11, 13, 20, 236);
        style.visuals.panel_fill = Color32::from_rgba_unmultiplied(18, 22, 36, 230);
        style.visuals.faint_bg_color = BG_SLATE;
        style.visuals.extreme_bg_color = BG_INK;
        style.visuals.window_stroke = Stroke::new(1.5, NEON_CYAN);
        style.visuals.window_corner_radius = sharp;
        style.visuals.menu_corner_radius = sharp;
        style.visuals.slider_trailing_fill = true;

        style.visuals.widgets.noninteractive.bg_fill = BG_SLATE;
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_LIGHT);
        style.visuals.widgets.noninteractive.corner_radius = sharp;

        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 30, 46);
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, PANEL_BORDER);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_LIGHT);
        style.visuals.widgets.inactive.corner_radius = sharp;

        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(32, 42, 64);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.2, NEON_CYAN);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, NEON_CYAN);
        style.visuals.widgets.hovered.corner_radius = sharp;

        style.visuals.widgets.active.bg_fill = Color32::from_rgb(16, 56, 60);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.5, NEON_CYAN);
        style.visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        style.visuals.widgets.active.corner_radius = sharp;

        style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0, 245, 212, 55);
        style.visuals.selection.stroke = Stroke::new(1.0, NEON_CYAN);

        ctx.set_style_of(egui::Theme::Dark, style);
    }
}

/// Context passed into [`build_ui`] each frame without holding a mutable borrow on `GameWorld`.
pub struct UiFrameData<'a> {
    pub snapshot: &'a RenderSnapshot,
    pub telemetry: &'a AudioTelemetry,
    pub active_slots: &'a [PatchCartridge; 4],
    pub inventory: &'a [PatchCartridge],
    pub midi_port_name: Option<&'a str>,
    pub audio_backend_name: &'a str,
}

/// Builds the full KRAFTWERK HUD / Title / Victory / Workbench UI and returns queued actions.
pub fn build_ui(ctx: &Context, state: &mut UiState, data: &UiFrameData<'_>) -> Vec<UiAction> {
    state.ensure_theme(ctx);
    state.text_edit_focused = false;
    let mut actions = Vec::new();

    match data.snapshot.zone {
        Act1ZoneId::TitleIntro => {
            draw_title_intro(ctx, data, &mut actions);
            return actions;
        }
        Act1ZoneId::Act1Victory => {
            draw_victory_overlay(ctx, data, &mut actions);
            return actions;
        }
        _ => {}
    }

    // Combat & Hub HUD
    draw_top_left_zone_clock(ctx, data);
    draw_boss_bar(ctx, data);
    if !state.workbench_open {
        draw_bottom_left_vitals(ctx, data);
    }
    draw_bottom_center_rack(ctx, state, data, &mut actions);
    draw_bottom_right_telemetry_and_prompts(ctx, state, data, &mut actions);

    if state.show_player_down_banner {
        draw_player_down_banner(ctx, state, &mut actions);
    }

    if state.workbench_open {
        draw_synth_workbench(ctx, state, data, &mut actions);
    } else {
        // Prevent HUD buttons from retaining keyboard focus across frames during combat.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    actions
}

fn cyber_panel_frame(border: Color32) -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 224))
        .stroke(Stroke::new(1.5, border))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(12, 9))
}

fn draw_title_intro(ctx: &Context, data: &UiFrameData<'_>, actions: &mut Vec<UiAction>) {
    Area::new(Id::unique("title_intro_overlay"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 232))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.set_max_width(640.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("ACT I // NEUKÖLLN SIGNAL")
                                .font(FontId::monospace(12.0))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new("K R A F T W E R K")
                                .font(FontId::monospace(36.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.label(
                            RichText::new("2.5D PROCEDURAL VECTOR SYNTH ACTION-RPG")
                                .font(FontId::monospace(12.0))
                                .color(ACID_MAGENTA),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                "Aoi Takahashi arrives from Tokyo at Berlin Hauptbahnhof with a battered backpack modular synth, an eviction warning on the door, and a 50 Hz mains grid tearing through Neukölln.\nYour synthesizer patches ARE your weapons.",
                            )
                            .size(13.5)
                            .color(TEXT_LIGHT),
                        );
                        ui.add_space(14.0);
                    });

                    Frame::new()
                        .fill(BG_SLATE)
                        .stroke(Stroke::new(1.0, PANEL_BORDER))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("COMBAT & SYNTH CONTROLS")
                                    .font(FontId::monospace(11.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            ui.add_space(4.0);
                            egui::Grid::new("title_controls_grid")
                                .num_columns(2)
                                .spacing([18.0, 4.0])
                                .show(ui, |ui| {
                                    let rows = [
                                        ("WASD / Arrows", "Move (2:1 Isometric Screen-Aligned)"),
                                        ("Mouse Aim", "Ground-Plane Synth Targeting"),
                                        ("LMB / J / 2", "Slot 2 — LEAD / ARP (Waveform Slash)"),
                                        ("RMB / K / 1", "Slot 1 — SUB / BASS (Poise & Gate Slam)"),
                                        ("Q / 3", "Slot 3 — PAD / TEXTURE (Slow Field Dome)"),
                                        ("E / Shift / 4", "Slot 4 — PERC PARRY (Deflect + Vent Heat)"),
                                        ("Space  |  R", "Tempo-Synced Dash  |  Half-Time Drop (100%)"),
                                        ("B  |  Tab  |  F", "Synth Workbench  |  Cycle Bank  |  Interact"),
                                        ("[ / ] or Wheel", "Live Cutoff Sweep  |  - / = Overdrive Sweep"),
                                    ];
                                    for (k, v) in rows {
                                        ui.label(
                                            RichText::new(k)
                                                .font(FontId::monospace(11.5))
                                                .strong()
                                                .color(SODIUM_AMBER),
                                        );
                                        ui.label(RichText::new(v).size(12.0).color(TEXT_LIGHT));
                                        ui.end_row();
                                    }
                                });
                        });

                    ui.add_space(14.0);
                    ui.vertical_centered(|ui| {
                        let btn = Button::new(
                            RichText::new("  [ ENTER NEUKÖLLN WG ]  ")
                                .font(FontId::monospace(16.0))
                                .strong()
                                .color(BG_INK),
                        )
                        .fill(NEON_CYAN)
                        .min_size(EguiVec2::new(280.0, 40.0));
                        if ui.add(btn).clicked() {
                            actions.push(UiAction::StartGame);
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Press [F] / [ENTER] / Click to enter  •  Audio: {}",
                                data.audio_backend_name
                            ))
                            .font(FontId::monospace(10.5))
                            .color(TEXT_MUTED),
                        );
                    });
                });
        });
}

fn draw_victory_overlay(ctx: &Context, data: &UiFrameData<'_>, actions: &mut Vec<UiAction>) {
    Area::new(Id::unique("victory_overlay"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 236))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(30, 24))
                .show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("SUBSTATION 09 STABILIZED")
                                .font(FontId::monospace(12.0))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new("ACT I COMPLETE")
                                .font(FontId::monospace(32.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(data.snapshot.narrative_text)
                                .size(14.0)
                                .color(TEXT_LIGHT),
                        );
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!(
                                "ACTIVE BANK {}  •  {:.0} BPM {}  •  SOUNDCHECK HITS: {}",
                                data.snapshot.player.active_bank + 1,
                                data.snapshot.clock.bpm,
                                data.snapshot.zone.audio_profile().scale.name().to_uppercase(),
                                data.snapshot.soundcheck.total_hits
                            ))
                            .font(FontId::monospace(11.5))
                            .color(ACID_MAGENTA),
                        );
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            let hub_btn = Button::new(
                                RichText::new(" [ RETURN TO NEUKÖLLN WG HUB ] ")
                                    .font(FontId::monospace(13.0))
                                    .strong()
                                    .color(BG_INK),
                            )
                            .fill(NEON_CYAN)
                            .min_size(EguiVec2::new(250.0, 36.0));
                            if ui.add(hub_btn).clicked() {
                                actions.push(UiAction::ReturnToHub);
                            }

                            let replay_btn = Button::new(
                                RichText::new(" [ REPLAY ACT I ] ")
                                    .font(FontId::monospace(13.0))
                                    .strong()
                                    .color(TEXT_LIGHT),
                            )
                            .fill(BG_SLATE)
                            .stroke(Stroke::new(1.5, ACID_MAGENTA))
                            .min_size(EguiVec2::new(170.0, 36.0));
                            if ui.add(replay_btn).clicked() {
                                actions.push(UiAction::RestartAct1);
                            }
                        });
                    });
                });
        });
}

fn draw_top_left_zone_clock(ctx: &Context, data: &UiFrameData<'_>) {
    let snap = data.snapshot;
    let profile = snap.zone.audio_profile();

    Area::new(Id::unique("hud_top_left"))
        .fade_in(false)
        .anchor(Align2::LEFT_TOP, EguiVec2::new(14.0, 12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(snap.zone.display_name())
                            .font(FontId::monospace(14.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    if snap.total_waves > 0 {
                        ui.label(
                            RichText::new(format!("WAVE {}/{}", snap.wave_index, snap.total_waves))
                                .font(FontId::monospace(12.0))
                                .strong()
                                .color(SODIUM_AMBER),
                        );
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{:.0} BPM  |  {}",
                            snap.clock.bpm,
                            profile.scale.name().to_uppercase()
                        ))
                        .font(FontId::monospace(11.5))
                        .color(TEXT_LIGHT),
                    );
                    ui.add_space(8.0);
                    // 4 glowing beat LEDs
                    let (rect, _) =
                        ui.allocate_exact_size(EguiVec2::new(62.0, 14.0), egui::Sense::hover());
                    let painter = ui.painter();
                    for b in 0..4u8 {
                        let cx = rect.left() + 8.0 + (b as f32) * 15.0;
                        let cy = rect.center().y;
                        let active = snap.clock.beat_in_bar == b;
                        let radius = if active {
                            4.5 + snap.clock.beat_pulse * 2.0
                        } else {
                            3.5
                        };
                        let col = if active {
                            if b == 0 {
                                ACID_MAGENTA
                            } else {
                                NEON_CYAN
                            }
                        } else {
                            Color32::from_rgb(44, 52, 72)
                        };
                        painter.circle_filled(Pos2::new(cx, cy), radius, col);
                    }
                });

                if snap.clock.is_half_time {
                    ui.label(
                        RichText::new(format!(
                            "HALF-TIME DROP OVERLOAD: {:.1}s",
                            snap.clock.half_time_remaining
                        ))
                        .font(FontId::monospace(11.5))
                        .strong()
                        .color(ACID_MAGENTA),
                    );
                }
            });
        });
}

fn draw_boss_bar(ctx: &Context, data: &UiFrameData<'_>) {
    let Some(boss) = data
        .snapshot
        .enemies
        .iter()
        .find(|e| e.kind == EnemyKind::EvictionTransformerBoss)
    else {
        return;
    };

    let phase_label = match boss.boss_phase {
        1 => "PHASE I",
        2 => "PHASE II",
        _ => "PHASE III — OVERDRIVE",
    };

    Area::new(Id::unique("hud_boss_bar"))
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, EguiVec2::new(0.0, 12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(ACID_MAGENTA).show(ui, |ui| {
                ui.set_width(420.0);
                ui.set_max_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("THE EVICTION TRANSFORMER — {phase_label}"))
                            .font(FontId::monospace(12.0))
                            .strong()
                            .color(ACID_MAGENTA),
                    );
                    ui.separator();
                    let status = if boss.staggered {
                        "STAGGERED!"
                    } else {
                        "50 HZ LOCK"
                    };
                    ui.label(
                        RichText::new(status)
                            .font(FontId::monospace(11.0))
                            .color(if boss.staggered {
                                NEON_CYAN
                            } else {
                                SODIUM_AMBER
                            }),
                    );
                });

                let hp_frac = (boss.hp / boss.max_hp.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    410.0,
                    12.0,
                    hp_frac,
                    ACID_MAGENTA,
                    &format!("HP {:.0}/{:.0}", boss.hp, boss.max_hp),
                );
                if boss.max_shield > 0.0 {
                    let sh_frac = (boss.shield / boss.max_shield.max(1.0)).clamp(0.0, 1.0);
                    draw_meter_bar(
                        ui,
                        410.0,
                        8.0,
                        sh_frac,
                        SODIUM_AMBER,
                        &format!("SHIELD {:.0}", boss.shield),
                    );
                }
            });
        });
}

fn draw_bottom_left_vitals(ctx: &Context, data: &UiFrameData<'_>) {
    let p = &data.snapshot.player;
    Area::new(Id::unique("hud_bottom_left"))
        .fade_in(false)
        .anchor(Align2::LEFT_BOTTOM, EguiVec2::new(14.0, -14.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(232.0);

                // HP
                let hp_frac = (p.hp / p.max_hp.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    224.0,
                    13.0,
                    hp_frac,
                    NEON_CYAN,
                    &format!("SIGNAL HP  {:.0}/{:.0}", p.hp, p.max_hp),
                );
                ui.add_space(4.0);

                // Voice Heat
                let heat_frac = (p.voice_heat / 100.0).clamp(0.0, 1.0);
                let heat_col = if p.overheated || heat_frac > 0.85 {
                    ACID_MAGENTA
                } else {
                    SODIUM_AMBER
                };
                draw_meter_bar(
                    ui,
                    224.0,
                    11.0,
                    heat_frac,
                    heat_col,
                    &format!("VOICE HEAT  {:.0}%", p.voice_heat),
                );
                if p.overheated || p.voice_heat >= 85.0 {
                    ui.label(
                        RichText::new("OVERHEAT! PRESS [E] PARRY TO VENT")
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(ACID_MAGENTA),
                    );
                }
                ui.add_space(4.0);

                // Polyphony Budget
                let poly_frac = (p.polyphony_used / p.polyphony_budget.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    224.0,
                    9.0,
                    poly_frac,
                    Color32::from_rgb(112, 165, 255),
                    &format!("POLYPHONY  {:.1}/{:.0}", p.polyphony_used, p.polyphony_budget),
                );
                ui.add_space(4.0);

                // Crowd Resonance
                let res_frac = (p.crowd_resonance / 100.0).clamp(0.0, 1.0);
                let res_col = if p.crowd_resonance >= 100.0 {
                    NEON_CYAN
                } else {
                    ACID_MAGENTA
                };
                draw_meter_bar(
                    ui,
                    224.0,
                    11.0,
                    res_frac,
                    res_col,
                    &format!("RESONANCE  {:.0}%", p.crowd_resonance),
                );
                if p.crowd_resonance >= 100.0 {
                    ui.label(
                        RichText::new("PRESS [R] FOR HALF-TIME DROP!")
                            .font(FontId::monospace(11.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                }
                if p.harmonic_lock_active {
                    ui.label(
                        RichText::new("HARMONIC LOCK +40%")
                            .font(FontId::monospace(11.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                }
            });
        });
}

fn draw_bottom_center_rack(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let tel = data.telemetry;

    Area::new(Id::unique("hud_bottom_center"))
        .fade_in(false)
        .anchor(Align2::CENTER_BOTTOM, EguiVec2::new(0.0, -14.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(564.0);
                ui.set_max_width(564.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("PORTABLE RACK // BANK {}/3  [TAB]", snap.player.active_bank + 1))
                            .font(FontId::monospace(10.5))
                            .color(SODIUM_AMBER),
                    );
                    ui.separator();
                    let wb_lbl = if state.workbench_open {
                        "[B] CLOSE WORKBENCH"
                    } else {
                        "[B] SYNTH WORKBENCH"
                    };
                    if ui
                        .small_button(RichText::new(wb_lbl).font(FontId::monospace(10.5)).color(NEON_CYAN))
                        .clicked()
                    {
                        actions.push(UiAction::ToggleWorkbench);
                    }
                });

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let key_tags = ["RMB/1", "LMB/2", "Q/3", "E/4"];
                    let slot_short = ["1 SUB", "2 LEAD", "3 PAD", "4 PERC"];
                    for i in 0..4 {
                        let hud_slot = &snap.rack_slots[i];
                        let patch = &data.active_slots[i];
                        let stroke_c = rgba_to_color32(hud_slot.stroke_rgba);
                        let is_selected = state.workbench_open && state.selected_slot == i;
                        let border = if is_selected { NEON_CYAN } else { stroke_c };

                        let resp = Frame::new()
                            .fill(BG_SLATE)
                            .stroke(Stroke::new(if is_selected { 2.0 } else { 1.0 }, border))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(120.0);
                                    ui.set_max_width(120.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(slot_short[i])
                                                .font(FontId::monospace(10.5))
                                                .strong()
                                                .color(stroke_c),
                                        );
                                        ui.label(
                                            RichText::new(key_tags[i])
                                                .font(FontId::monospace(9.0))
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&hud_slot.patch_name)
                                                .font(FontId::monospace(9.0))
                                                .color(TEXT_LIGHT),
                                        )
                                        .truncate(),
                                    );
                                    let euc = &patch.sequencer.euclidean;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("E({},{})", euc.pulses, euc.steps))
                                                .font(FontId::monospace(9.5))
                                                .color(SODIUM_AMBER),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "S{}/{}",
                                                hud_slot.current_step + 1,
                                                hud_slot.total_steps
                                            ))
                                            .font(FontId::monospace(9.0))
                                            .color(TEXT_MUTED),
                                        );
                                    });
                                    // Live per-slot audio VU bar
                                    let vu = tel.slot_envelopes[i].clamp(0.0, 1.0);
                                    draw_meter_bar(ui, 118.0, 4.0, vu, stroke_c, "");
                                });
                            })
                            .response;

                        if resp.interact(egui::Sense::click()).clicked() {
                            actions.push(UiAction::SelectSlot(i));
                        }
                    }
                });
            });
        });
}

fn draw_bottom_right_telemetry_and_prompts(
    ctx: &Context,
    _state: &UiState,
    data: &UiFrameData<'_>,
    _actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let tel = data.telemetry;

    Area::new(Id::unique("hud_bottom_right"))
        .fade_in(false)
        .anchor(Align2::RIGHT_BOTTOM, EguiVec2::new(-14.0, -14.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(256.0);
                ui.set_max_width(256.0);

                // Miniature live oscilloscope + 16-band FFT
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SIGNAL SCOPE")
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("RMS {:.2}", tel.rms_level))
                            .font(FontId::monospace(10.0))
                            .color(TEXT_MUTED),
                    );
                });

                let (scope_rect, _) =
                    ui.allocate_exact_size(EguiVec2::new(240.0, 40.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(scope_rect, CornerRadius::same(2), BG_INK);
                painter.rect_stroke(
                    scope_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0, PANEL_BORDER),
                    StrokeKind::Inside,
                );
                let wf = &tel.waveform;
                let n = wf.len();
                if n >= 2 {
                    let mut pts = Vec::with_capacity(n);
                    let mid_y = scope_rect.center().y;
                    let amp = scope_rect.height() * 0.42;
                    for (i, &s) in wf.iter().enumerate() {
                        let t = i as f32 / (n - 1) as f32;
                        let x = scope_rect.left() + t * scope_rect.width();
                        let y = mid_y - s.clamp(-1.0, 1.0) * amp;
                        pts.push(Pos2::new(x, y));
                    }
                    painter.line(pts, egui::epaint::PathStroke::new(1.5, NEON_CYAN));
                }

                ui.add_space(4.0);
                // 16-band FFT bar meter
                let (fft_rect, _) =
                    ui.allocate_exact_size(EguiVec2::new(240.0, 24.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(fft_rect, CornerRadius::same(2), BG_INK);
                let bins_per_band = (tel.fft_bins.len() / 16).max(1);
                let bar_w = fft_rect.width() / 16.0;
                for band in 0..16 {
                    let start = band * bins_per_band;
                    let end = (start + bins_per_band).min(tel.fft_bins.len());
                    let mag = tel.fft_bins[start..end]
                        .iter()
                        .copied()
                        .fold(0.0_f32, f32::max)
                        .clamp(0.0, 1.0);
                    let h = (mag * (fft_rect.height() - 4.0)).max(2.0);
                    let r = Rect::from_min_max(
                        Pos2::new(fft_rect.left() + band as f32 * bar_w + 1.5, fft_rect.bottom() - h - 2.0),
                        Pos2::new(fft_rect.left() + (band + 1) as f32 * bar_w - 1.5, fft_rect.bottom() - 2.0),
                    );
                    let col = if band < 4 {
                        ACID_MAGENTA
                    } else if band < 10 {
                        NEON_CYAN
                    } else {
                        SODIUM_AMBER
                    };
                    painter.rect_filled(r, CornerRadius::ZERO, col);
                }

                ui.add_space(5.0);
                // Contextual prompts
                let mut prompt: Option<(&str, Color32)> = None;
                if let Some(wb_pos) = snap.workbench_pos {
                    if snap.player.pos.distance(wb_pos) <= 2.2 {
                        prompt = Some(("[B] / [F] OPEN SYNTH WORKBENCH", NEON_CYAN));
                    }
                }
                if prompt.is_none() {
                    if let Some(notice_pos) = snap.eviction_notice_pos {
                        if snap.player.pos.distance(notice_pos) <= 2.2 {
                            prompt = Some(("[F] READ HERR VOGEL EVICTION NOTICE", SODIUM_AMBER));
                        }
                    }
                }
                if prompt.is_none() && snap.portal_open {
                    if let Some(portal_pos) = snap.portal_pos {
                        let dist = snap.player.pos.distance(portal_pos);
                        if dist <= 2.5 {
                            prompt = Some(("STEP INTO PORTAL -> NEXT DISTRICT", NEON_CYAN));
                        } else {
                            prompt = Some(("PORTAL OPEN — FOLLOW CYAN BEACON", NEON_CYAN));
                        }
                    }
                }
                if let Some((msg, col)) = prompt {
                    ui.label(
                        RichText::new(msg)
                            .font(FontId::monospace(11.0))
                            .strong()
                            .color(col),
                    );
                }

                // Narrative / dialogue banner
                if !snap.narrative_text.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new(snap.narrative_speaker)
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(SODIUM_AMBER),
                    );
                    ui.label(RichText::new(snap.narrative_text).size(11.5).color(TEXT_LIGHT));
                }
            });
        });
}

fn draw_player_down_banner(ctx: &Context, state: &mut UiState, _actions: &mut Vec<UiAction>) {
    Area::new(Id::unique("player_down_banner"))
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, EguiVec2::new(0.0, 62.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            cyber_panel_frame(ACID_MAGENTA).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SIGNAL CLIPPED — RECOVERED IN NEUKÖLLN STUDIO HUB. RE-TUNE YOUR RACK!")
                            .font(FontId::monospace(12.0))
                            .strong()
                            .color(ACID_MAGENTA),
                    );
                    if ui.small_button("DISMISS").clicked() {
                        state.show_player_down_banner = false;
                    }
                });
            });
        });
}

fn draw_synth_workbench(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let slot = state.selected_slot.min(3);
    let screen_h = ctx.content_rect().height().max(480.0);

    Area::new(Id::unique("synth_workbench_panel"))
        .fade_in(false)
        .anchor(Align2::LEFT_TOP, EguiVec2::new(14.0, 76.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                ui.set_width(458.0);
                ui.set_max_width(458.0);
                ui.set_max_height((screen_h - 210.0).max(320.0));

                // Workbench Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SYNTH WORKBENCH // SPLIT VIEW")
                            .font(FontId::monospace(13.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.separator();
                    if ui
                        .button(RichText::new("X CLOSE [ESC]").font(FontId::monospace(11.0)).color(ACID_MAGENTA))
                        .clicked()
                    {
                        actions.push(UiAction::ToggleWorkbench);
                    }
                });

                // Compact player vitals strip inside Workbench so bottom-left HUD can stay hidden
                let p = &data.snapshot.player;
                ui.label(
                    RichText::new(format!(
                        "HP {:.0}/{:.0}  |  HEAT {:.0}%  |  POLY {:.1}/{:.0}  |  RES {:.0}%",
                        p.hp, p.max_hp, p.voice_heat, p.polyphony_used, p.polyphony_budget, p.crowd_resonance
                    ))
                    .font(FontId::monospace(10.0))
                    .color(TEXT_MUTED),
                );

                // Slot + Bank Selectors
                ui.horizontal(|ui| {
                    let slot_labels = ["1 SUB", "2 LEAD", "3 PAD", "4 PERC"];
                    for (i, lbl) in slot_labels.iter().enumerate() {
                        let selected = slot == i;
                        let btn = Button::new(
                            RichText::new(*lbl)
                                .font(FontId::monospace(11.0))
                                .strong()
                                .color(if selected { BG_INK } else { TEXT_LIGHT }),
                        )
                        .fill(if selected { NEON_CYAN } else { BG_SLATE });
                        if ui.add(btn).clicked() {
                            actions.push(UiAction::SelectSlot(i));
                        }
                    }

                    ui.add_space(10.0);
                    for b in 0..3 {
                        let active = data.snapshot.player.active_bank == b;
                        let btn = Button::new(
                            RichText::new(format!("B{}", b + 1))
                                .font(FontId::monospace(11.0))
                                .color(if active { BG_INK } else { SODIUM_AMBER }),
                        )
                        .fill(if active { SODIUM_AMBER } else { BG_SLATE });
                        if ui.add(btn).clicked() {
                            actions.push(UiAction::SelectBank(b));
                        }
                    }
                });

                ui.add_space(4.0);
                // Mode Tabs: Macro vs Eurorack
                ui.horizontal(|ui| {
                    let macro_btn = Button::new(
                        RichText::new("MACRO MODE")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(if !state.eurorack_mode { BG_INK } else { TEXT_LIGHT }),
                    )
                    .fill(if !state.eurorack_mode { NEON_CYAN } else { BG_SLATE });
                    if ui.add(macro_btn).clicked() {
                        actions.push(UiAction::ToggleEurorackMode(false));
                    }

                    let euro_btn = Button::new(
                        RichText::new("EURORACK PATCH BAY")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(if state.eurorack_mode { BG_INK } else { TEXT_LIGHT }),
                    )
                    .fill(if state.eurorack_mode { ACID_MAGENTA } else { BG_SLATE });
                    if ui.add(euro_btn).clicked() {
                        actions.push(UiAction::ToggleEurorackMode(true));
                    }
                });

                ui.separator();

                ScrollArea::vertical()
                    .id_salt("workbench_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let active_patch = &data.active_slots[slot];
                        let has_soundcheck_dummy = data
                            .snapshot
                            .enemies
                            .iter()
                            .any(|e| e.kind == EnemyKind::SoundcheckDummy);

                        // Soundcheck Telemetry & Test Fire (Hub only)
                        if has_soundcheck_dummy {
                            Frame::new()
                                .fill(BG_SLATE)
                                .stroke(Stroke::new(1.0, PANEL_BORDER))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    let sc = &data.snapshot.soundcheck;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("SOUNDCHECK TELEMETRY")
                                                .font(FontId::monospace(10.5))
                                                .strong()
                                                .color(SODIUM_AMBER),
                                        );
                                        ui.separator();
                                        let test_btn = Button::new(
                                            RichText::new("[FIRE TEST PULSE (T)]")
                                                .font(FontId::monospace(10.5))
                                                .strong()
                                                .color(BG_INK),
                                        )
                                        .fill(SODIUM_AMBER);
                                        if ui.add(test_btn).clicked() {
                                            actions.push(UiAction::FireSoundcheckSlot(slot));
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "Live DPS: {:.1}  |  Last Hit: {:.1}  |  Poise: {:.1}  |  Gate Pwr: {:.1}",
                                            sc.live_dps,
                                            sc.last_hit_damage,
                                            sc.last_poise_damage,
                                            sc.last_threshold_power
                                        ))
                                        .font(FontId::monospace(10.5))
                                        .color(TEXT_LIGHT),
                                    );
                                });

                            ui.add_space(6.0);
                        }

                        // Cartridge Inventory Picker
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("CARTRIDGE:")
                                    .font(FontId::monospace(10.5))
                                    .color(TEXT_MUTED),
                            );
                            ComboBox::from_id_salt("cartridge_picker")
                                .selected_text(
                                    RichText::new(&active_patch.patch_name)
                                        .font(FontId::monospace(11.0))
                                        .color(NEON_CYAN),
                                )
                                .width(275.0)
                                .show_ui(ui, |ui| {
                                    for (inv_idx, cart) in data.inventory.iter().enumerate() {
                                        let label = format!(
                                            "{} [{}]",
                                            cart.patch_name,
                                            cart.slot_type.label()
                                        );
                                        if ui
                                            .selectable_label(
                                                cart.patch_name == active_patch.patch_name,
                                                RichText::new(label).font(FontId::monospace(10.5)),
                                            )
                                            .clicked()
                                        {
                                            actions.push(UiAction::EquipInventoryPatch(slot, inv_idx));
                                        }
                                    }
                                });
                        });
                        ui.label(
                            RichText::new(&active_patch.description)
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );

                        ui.add_space(6.0);

                        if !state.eurorack_mode {
                            draw_macro_mode_tab(ui, slot, active_patch, actions);
                        } else {
                            draw_eurorack_tab(ctx, ui, state, slot, active_patch, data.snapshot, actions);
                        }

                        ui.add_space(8.0);
                        ui.separator();

                        // Audio Backend, Master Volume & Hardware MIDI Status
                        ui.label(
                            RichText::new("AUDIO & HARDWARE MIDI")
                                .font(FontId::monospace(10.5))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.horizontal(|ui| {
                            let shared_on = state.audio_mode == AudioBackendMode::SharedDefault;
                            if ui
                                .selectable_label(shared_on, "Shared Audio")
                                .clicked()
                                && !shared_on
                            {
                                actions.push(UiAction::SwitchAudioBackend(
                                    AudioBackendMode::SharedDefault,
                                ));
                            }
                            if ui
                                .selectable_label(!shared_on, "Low-Latency (128)")
                                .clicked()
                                && shared_on
                            {
                                actions.push(UiAction::SwitchAudioBackend(
                                    AudioBackendMode::ExclusiveLowLatency,
                                ));
                            }
                        });
                        ui.label(
                            RichText::new(format!("Device: {}", data.audio_backend_name))
                                .font(FontId::monospace(10.0))
                                .color(TEXT_MUTED),
                        );
                        let mut vol = state.master_volume;
                        if ui
                            .add(Slider::new(&mut vol, 0.0..=1.2).text("Master Vol"))
                            .changed()
                        {
                            state.master_volume = vol;
                            actions.push(UiAction::SetMasterVolume(vol));
                        }
                        ui.horizontal(|ui| {
                            let midi_txt = data.midi_port_name.unwrap_or("No MIDI Device Connected");
                            ui.label(
                                RichText::new(format!("MIDI: {midi_txt}"))
                                    .font(FontId::monospace(10.5))
                                    .color(if data.midi_port_name.is_some() {
                                        NEON_CYAN
                                    } else {
                                        TEXT_MUTED
                                    }),
                            );
                            if ui.small_button("Rescan MIDI").clicked() {
                                actions.push(UiAction::RescanMidi);
                            }
                        });
                    });
            });
        });
}

fn draw_macro_mode_tab(
    ui: &mut Ui,
    slot: usize,
    patch: &PatchCartridge,
    actions: &mut Vec<UiAction>,
) {
    let mut macros = MacroControls::from_patch(patch);
    let mut changed = false;

    Frame::new()
        .fill(BG_SLATE)
        .stroke(Stroke::new(1.0, NEON_CYAN))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("MACRO SCULPTING KNOBS")
                    .font(FontId::monospace(11.0))
                    .strong()
                    .color(NEON_CYAN),
            );
            changed |= ui
                .add(
                    Slider::new(&mut macros.edge, 0.0..=1.0)
                        .text("EDGE (Resonance Q + Overdrive -> Crit / Heat)"),
                )
                .changed();
            changed |= ui
                .add(
                    Slider::new(&mut macros.reach, 0.0..=1.0)
                        .text("REACH (Cutoff Hz -> Range / Speed vs Width)"),
                )
                .changed();
            changed |= ui
                .add(
                    Slider::new(&mut macros.tail, 0.0..=1.0)
                        .text("TAIL (Decay + Delay -> Echoes / Polyphony)"),
                )
                .changed();

            ui.add_space(6.0);
            ui.label(
                RichText::new("GROOVE PRESETS")
                    .font(FontId::monospace(10.5))
                    .color(SODIUM_AMBER),
            );
            ui.horizontal_wrapped(|ui| {
                let presets = [
                    (GroovePreset::Tight, "Tight"),
                    (GroovePreset::Acid303, "Acid 303"),
                    (GroovePreset::EuclideanSwarm, "Euclidean Swarm"),
                    (GroovePreset::HypnoticTuring, "Hypnotic Turing"),
                ];
                for (preset, name) in presets {
                    let active = macros.groove == preset;
                    let btn = Button::new(
                        RichText::new(name)
                            .font(FontId::monospace(10.5))
                            .color(if active { BG_INK } else { TEXT_LIGHT }),
                    )
                    .fill(if active { SODIUM_AMBER } else { BG_INK });
                    if ui.add(btn).clicked() {
                        macros.groove = preset;
                        changed = true;
                    }
                }
            });
        });

    if changed {
        actions.push(UiAction::ApplyMacro(slot, macros));
    }

    ui.add_space(6.0);
    draw_compiled_stats_readout(ui, patch);
}

fn draw_eurorack_tab(
    ctx: &Context,
    ui: &mut Ui,
    state: &mut UiState,
    slot: usize,
    patch: &PatchCartridge,
    snapshot: &RenderSnapshot,
    actions: &mut Vec<UiAction>,
) {
    let mut edited = patch.clone();
    let mut changed = false;

    let SynthEngine::Subtractive {
        osc1,
        osc2,
        filter,
        envelope,
        lfo,
        fx_chain,
    } = &mut edited.engine;

    // Oscillators
    ui.label(
        RichText::new("OSCILLATORS")
            .font(FontId::monospace(10.5))
            .strong()
            .color(NEON_CYAN),
    );
    changed |= draw_osc_controls(ui, "OSC 1", osc1);
    changed |= draw_osc_controls(ui, "OSC 2", osc2);

    ui.add_space(4.0);
    ui.label(
        RichText::new("4-POLE LADDER FILTER & ADSR")
            .font(FontId::monospace(10.5))
            .strong()
            .color(NEON_CYAN),
    );
    changed |= ui
        .add(
            Slider::new(&mut filter.cutoff_hz, 80.0..=6000.0)
                .logarithmic(true)
                .text("Cutoff Hz"),
        )
        .changed();
    changed |= ui
        .add(Slider::new(&mut filter.resonance_q, 0.0..=0.92).text("Resonance Q"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut envelope.attack_ms, 0.5..=320.0).text("Attack ms (Gate Power)"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut envelope.decay_ms, 20.0..=800.0).text("Decay ms"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut envelope.sustain_level, 0.0..=1.0).text("Sustain"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut envelope.release_ms, 10.0..=600.0).text("Release ms"))
        .changed();

    ui.add_space(4.0);
    ui.label(
        RichText::new("LFO MODULATION")
            .font(FontId::monospace(10.5))
            .strong()
            .color(NEON_CYAN),
    );
    changed |= ui
        .add(Slider::new(&mut lfo.rate_hz, 0.1..=25.0).text("LFO Rate Hz"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut lfo.depth, 0.0..=1.0).text("LFO Depth"))
        .changed();
    ui.horizontal(|ui| {
        ui.label("LFO Target:");
        let targets = [
            (LfoTarget::FilterCutoff, "Cutoff"),
            (LfoTarget::PulseWidth, "PWM"),
            (LfoTarget::PitchCents, "Pitch"),
            (LfoTarget::Amp, "Amp"),
        ];
        for (tgt, name) in targets {
            if ui.selectable_label(lfo.target == tgt, name).clicked() {
                lfo.target = tgt;
                changed = true;
            }
        }
    });

    ui.add_space(4.0);
    ui.label(
        RichText::new("EUCLIDEAN & TURING SEQUENCER")
            .font(FontId::monospace(10.5))
            .strong()
            .color(SODIUM_AMBER),
    );
    let seq = &mut edited.sequencer;
    let mut steps_u8 = seq.euclidean.steps.clamp(1, 16);
    if ui
        .add(Slider::new(&mut steps_u8, 1..=16).text("Steps"))
        .changed()
    {
        seq.euclidean.steps = steps_u8;
        seq.euclidean.pulses = seq.euclidean.pulses.min(steps_u8);
        changed = true;
    }
    let mut pulses_u8 = seq.euclidean.pulses.clamp(1, seq.euclidean.steps.max(1));
    if ui
        .add(Slider::new(&mut pulses_u8, 1..=seq.euclidean.steps.max(1)).text("Pulses"))
        .changed()
    {
        seq.euclidean.pulses = pulses_u8;
        changed = true;
    }
    changed |= ui
        .add(Slider::new(&mut seq.euclidean.rotation, 0..=15).text("Rotation"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut seq.turing_mutate, 0.0..=1.0).text("Turing Mutation"))
        .changed();
    ui.horizontal_wrapped(|ui| {
        ui.label("Arp:");
        let modes = [
            (ArpMode::Up, "Up"),
            (ArpMode::Down, "Down"),
            (ArpMode::UpDown, "UpDn"),
            (ArpMode::OctaveBounce, "Oct"),
            (ArpMode::PedalRoot, "Pedal"),
        ];
        for (mode, lbl) in modes {
            if ui.selectable_label(seq.arp_mode == mode, lbl).clicked() {
                seq.arp_mode = mode;
                changed = true;
            }
        }
    });

    // 16-step Euclidean / Accent / Slide LED grids
    let euc_mask = bjorklund(
        seq.euclidean.pulses,
        seq.euclidean.steps,
        seq.euclidean.rotation,
    );
    let cur_step = snapshot.rack_slots[slot].current_step;

    ui.label(
        RichText::new("16-STEP PATTERN (EUC / ACCENT / SLIDE)")
            .font(FontId::monospace(9.5))
            .color(TEXT_MUTED),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.label(RichText::new("EU").font(FontId::monospace(9.0)).color(NEON_CYAN));
        for step in 0..16u8 {
            let active = step < seq.euclidean.steps && mask_step(euc_mask, step);
            let is_playhead = step == cur_step;
            let col = if is_playhead {
                Color32::WHITE
            } else if active {
                NEON_CYAN
            } else {
                BG_SLATE
            };
            let btn = Button::new("")
                .fill(col)
                .min_size(EguiVec2::new(20.0, 12.0));
            ui.add_enabled(false, btn);
        }
    });
    changed |= draw_step_mask_row(ui, "AC", &mut seq.accent_mask, cur_step, ACID_MAGENTA);
    changed |= draw_step_mask_row(ui, "SL", &mut seq.slide_mask, cur_step, SODIUM_AMBER);

    ui.add_space(4.0);
    ui.label(
        RichText::new("FX CHAIN (CLIPPER / CRUSHER / PING-PONG DELAY)")
            .font(FontId::monospace(10.5))
            .strong()
            .color(ACID_MAGENTA),
    );
    let mut drive_db = fx_chain
        .iter()
        .find_map(|n| match n {
            FxNode::DiodeClipper { drive_db } => Some(*drive_db),
            _ => None,
        })
        .unwrap_or(0.0);
    if ui
        .add(Slider::new(&mut drive_db, 0.0..=30.0).text("Diode Drive dB"))
        .changed()
    {
        set_or_insert_clipper(fx_chain, drive_db);
        changed = true;
    }

    let (mut crush_bits, mut crush_div) = fx_chain
        .iter()
        .find_map(|n| match n {
            FxNode::Bitcrusher { bits, rate_div } => Some((*bits, *rate_div)),
            _ => None,
        })
        .unwrap_or((16.0, 1.0));
    let mut crush_changed = false;
    crush_changed |= ui
        .add(Slider::new(&mut crush_bits, 2.0..=16.0).text("Bitcrush Bits"))
        .changed();
    crush_changed |= ui
        .add(Slider::new(&mut crush_div, 1.0..=24.0).text("Sample Rate Div"))
        .changed();
    if crush_changed {
        set_or_insert_crusher(fx_chain, crush_bits, crush_div);
        changed = true;
    }

    let (mut d_time, mut d_fb, mut d_mix) = fx_chain
        .iter()
        .find_map(|n| match n {
            FxNode::StereoPingPongDelay {
                time_ms,
                feedback,
                mix,
            } => Some((*time_ms, *feedback, *mix)),
            _ => None,
        })
        .unwrap_or((234.0, 0.35, 0.0));
    let mut delay_changed = false;
    delay_changed |= ui
        .add(Slider::new(&mut d_time, 30.0..=750.0).text("Delay Time ms"))
        .changed();
    delay_changed |= ui
        .add(Slider::new(&mut d_fb, 0.0..=0.85).text("Delay Feedback"))
        .changed();
    delay_changed |= ui
        .add(Slider::new(&mut d_mix, 0.0..=0.75).text("Delay Mix"))
        .changed();
    if delay_changed {
        set_or_insert_delay(fx_chain, d_time, d_fb, d_mix);
        changed = true;
    }

    if changed {
        actions.push(UiAction::ApplyPatch(slot, Box::new(edited)));
    }

    ui.add_space(6.0);
    draw_compiled_stats_readout(ui, patch);

    ui.add_space(6.0);
    // Base64 Share & Import
    ui.label(
        RichText::new("CARTRIDGE SHARE (.PATCH.RON BASE64)")
            .font(FontId::monospace(10.5))
            .strong()
            .color(NEON_CYAN),
    );
    ui.horizontal(|ui| {
        if ui.button("COPY BASE64").clicked() {
            match patch.to_base64_string() {
                Ok(b64) => {
                    ctx.copy_text(b64);
                    state.set_status("Copied Base64 patch cartridge to clipboard.", true);
                }
                Err(err) => state.set_status(err, false),
            }
        }
        if ui.button("IMPORT BASE64").clicked() && !state.import_base64_input.trim().is_empty() {
            actions.push(UiAction::ImportBase64(
                slot,
                state.import_base64_input.clone(),
            ));
        }
    });
    let te_resp = ui.text_edit_singleline(&mut state.import_base64_input);
    state.text_edit_focused = te_resp.has_focus();
    if let Some((msg, ok)) = &state.status_message {
        ui.label(
            RichText::new(msg)
                .font(FontId::monospace(10.0))
                .color(if *ok { NEON_CYAN } else { ACID_MAGENTA }),
        );
    }
}

fn draw_osc_controls(ui: &mut Ui, label: &str, osc: &mut game_data::OscConfig) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(FontId::monospace(10.5)).color(SODIUM_AMBER));
        let wave_tag = match osc.waveform {
            Waveform::Sine => "Sine",
            Waveform::Sawtooth => "Saw",
            Waveform::Square { .. } => "Square",
            Waveform::Noise => "Noise",
        };
        ComboBox::from_id_salt(format!("wave_{label}"))
            .selected_text(wave_tag)
            .width(82.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(matches!(osc.waveform, Waveform::Sine), "Sine").clicked() {
                    osc.waveform = Waveform::Sine;
                    changed = true;
                }
                if ui.selectable_label(matches!(osc.waveform, Waveform::Sawtooth), "Sawtooth").clicked() {
                    osc.waveform = Waveform::Sawtooth;
                    changed = true;
                }
                if ui.selectable_label(matches!(osc.waveform, Waveform::Square { .. }), "Square").clicked() {
                    osc.waveform = Waveform::Square { pulse_width: 0.5 };
                    changed = true;
                }
                if ui.selectable_label(matches!(osc.waveform, Waveform::Noise), "Noise").clicked() {
                    osc.waveform = Waveform::Noise;
                    changed = true;
                }
            });
        changed |= ui
            .add(Slider::new(&mut osc.mix, 0.0..=1.5).text("Mix"))
            .changed();
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(Slider::new(&mut osc.detune_cents, -50.0..=50.0).text("Detune"))
            .changed();
        if let Waveform::Square { pulse_width } = &mut osc.waveform {
            changed |= ui
                .add(Slider::new(pulse_width, 0.1..=0.9).text("PW"))
                .changed();
        }
    });
    changed
}

fn draw_step_mask_row(
    ui: &mut Ui,
    tag: &str,
    mask: &mut u16,
    cur_step: u8,
    active_col: Color32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.label(RichText::new(tag).font(FontId::monospace(9.0)).color(active_col));
        for step in 0..16u8 {
            let bit = 15 - step;
            let on = ((*mask >> bit) & 1) != 0;
            let fill = if on {
                active_col
            } else {
                Color32::from_rgb(28, 34, 50)
            };
            let stroke = if step == cur_step {
                Stroke::new(1.5, Color32::WHITE)
            } else {
                Stroke::new(0.8, PANEL_BORDER)
            };
            let btn = Button::new("")
                .fill(fill)
                .stroke(stroke)
                .min_size(EguiVec2::new(20.0, 14.0));
            if ui.add(btn).clicked() {
                *mask ^= 1u16 << bit;
                changed = true;
            }
        }
    });
    changed
}

fn draw_compiled_stats_readout(ui: &mut Ui, patch: &PatchCartridge) {
    let stats = CompiledPatchStats::compile(patch);
    Frame::new()
        .fill(BG_INK)
        .stroke(Stroke::new(1.0, PANEL_BORDER))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.label(
                RichText::new("COMPILED COMBAT PHYSICS")
                    .font(FontId::monospace(10.0))
                    .strong()
                    .color(SODIUM_AMBER),
            );
            ui.label(
                RichText::new(format!(
                    "DMG {:.1}  |  RANGE {:.1}m  |  WIDTH {:.2}m  |  POISE {:.1}\nHEAT/SHOT {:.1}  |  POLY {:.1}  |  SHIELD x{:.2}  |  GATE PWR {:.1}",
                    stats.base_damage,
                    stats.range,
                    stats.width,
                    stats.poise_damage,
                    stats.voice_heat_per_shot,
                    stats.polyphony_cost,
                    stats.shield_break_mult,
                    stats.threshold_power
                ))
                .font(FontId::monospace(10.0))
                .color(TEXT_LIGHT),
            );
        });
}

fn set_or_insert_clipper(fx: &mut Vec<FxNode>, drive_db: f32) {
    for node in fx.iter_mut() {
        if let FxNode::DiodeClipper { drive_db: d } = node {
            *d = drive_db;
            return;
        }
    }
    fx.push(FxNode::DiodeClipper { drive_db });
}

fn set_or_insert_crusher(fx: &mut Vec<FxNode>, bits: f32, rate_div: f32) {
    for node in fx.iter_mut() {
        if let FxNode::Bitcrusher {
            bits: b,
            rate_div: r,
        } = node
        {
            *b = bits;
            *r = rate_div;
            return;
        }
    }
    fx.push(FxNode::Bitcrusher { bits, rate_div });
}

fn set_or_insert_delay(fx: &mut Vec<FxNode>, time_ms: f32, feedback: f32, mix: f32) {
    for node in fx.iter_mut() {
        if let FxNode::StereoPingPongDelay {
            time_ms: t,
            feedback: f,
            mix: m,
        } = node
        {
            *t = time_ms;
            *f = feedback;
            *m = mix;
            return;
        }
    }
    fx.push(FxNode::StereoPingPongDelay {
        time_ms,
        feedback,
        mix,
    });
}

fn draw_meter_bar(
    ui: &mut Ui,
    width: f32,
    height: f32,
    frac: f32,
    color: Color32,
    label: &str,
) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(1), BG_INK);
    let fill_w = (rect.width() * frac.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + fill_w, rect.max.y));
        painter.rect_filled(fill_rect, CornerRadius::same(1), color);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(1),
        Stroke::new(1.0, PANEL_BORDER),
        StrokeKind::Inside,
    );
    if !label.is_empty() {
        painter.text(
            Pos2::new(rect.left() + 5.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::monospace((height - 2.0).clamp(8.5, 11.0)),
            Color32::WHITE,
        );
    }
}

#[inline]
fn rgba_to_color32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}
