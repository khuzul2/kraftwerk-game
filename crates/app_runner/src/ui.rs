//! Vector-styled Berlin dark-cyber `egui 0.38` Full Game Shell, Studio Console,
//! Hardware Rotary Knobs, 4-Bar Drum Machine, Dark-Scale Piano Roll, Settings Modal,
//! Pause Menu, and S/A/B/C Rank Cards.

use egui::epaint::PathStroke;
use egui::{
    Align2, Area, Button, Color32, ComboBox, Context, CornerRadius, FontId, Frame, Id, Key,
    Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui,
    Vec2 as EguiVec2,
};
use engine_core::{CompiledPatchStats, RenderSnapshot, UpgradeKind};
use game_data::{
    Act1ZoneId, AoiExpression, AoiPaletteId, BeatGrooveTier, BeatPattern, Difficulty,
    DrumInstrument, EnemyKind, GameSettings, LfoTarget, PatchCartridge, PlayerUpgrades,
    RainDensity, SaveProfile, SoundcheckMode, StageRank, SynthEngine, VisualPalette, Waveform,
    WaveformKind,
};
use synth_dsp::{AudioBackendMode, AudioTelemetry};

use crate::drum_ui::{draw_drum_machine_panel, DrumUiState};
use crate::knob::{draw_adsr_curve, draw_filter_curve, rotary_knob};
use crate::piano_roll::draw_piano_roll_panel;

pub const BG_INK: Color32 = Color32::from_rgb(11, 13, 20); // #0B0D14
pub const BG_SLATE: Color32 = Color32::from_rgb(18, 22, 36); // #121624
pub const PANEL_BORDER: Color32 = Color32::from_rgb(42, 48, 64); // #2A3040
pub const NEON_CYAN: Color32 = Color32::from_rgb(0, 245, 212); // #00F5D4
pub const ACID_MAGENTA: Color32 = Color32::from_rgb(255, 42, 133); // #FF2A85
pub const SODIUM_AMBER: Color32 = Color32::from_rgb(255, 158, 44); // #FF9E2C
pub const TEXT_LIGHT: Color32 = Color32::from_rgb(228, 234, 244);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 150, 174);

/// Top-level game shell screen state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    MainMenu,
    InGame,
    Paused,
    StageClear,
}

/// Settings modal tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Audio,
    Video,
    Gameplay,
    ControlsMidi,
}

/// Neukölln WG Studio Console tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    DrumMachine,
    SynthAndRoll,
    StageAndUpgrades,
}

/// User-initiated actions emitted by the `egui` overlay for `app.rs` to apply.
#[derive(Debug, Clone)]
pub enum UiAction {
    ContinueCampaign,
    NewGame,
    LaunchStage(Act1ZoneId),
    ReturnToStudio,
    ReturnToMainMenu,
    ResumeGame,
    RestartCurrentStage,
    ShowAct1Victory,
    QuitApp,
    ToggleStudioConsole,
    SelectSlot(usize),
    SelectBank(usize),
    ApplyPatch(usize, Box<PatchCartridge>),
    SetBeatPattern(BeatPattern),
    SetStudioPreview(bool, usize),
    SetStudioAuditionStage(Act1ZoneId),
    FireSoundcheckSlot(usize),
    SetSoundcheckMode(SoundcheckMode),
    SetPalette(AoiPaletteId),
    BuyUpgrade(UpgradeKind),
    ImportBase64(usize, String),
    ApplySettings(GameSettings),
    SwitchAudioBackend(AudioBackendMode),
    RescanMidi,
    CloseSettings,
}

/// Persistent UI state across frames.
#[derive(Debug, Clone)]
pub struct UiState {
    pub app_screen: AppScreen,
    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub studio_tab: StudioTab,
    pub stage_select_open: bool,
    pub workbench_open: bool,
    pub selected_slot: usize,
    pub selected_upcoming_stage: Act1ZoneId,
    pub drum_ui: DrumUiState,
    pub settings: GameSettings,
    pub save_profile: SaveProfile,
    pub has_existing_save: bool,
    pub confirm_new_game: bool,
    pub audio_mode: AudioBackendMode,
    pub import_base64_input: String,
    pub status_message: Option<(String, bool)>,
    pub show_player_down_banner: bool,
    pub text_edit_focused: bool,
    pub frame_time_ms: f32,
    pub fps: f32,
    pub anim_time_secs: f64,
    pub last_tap_offset_ms: Option<f32>,
    theme_initialized: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self::new(GameSettings::default(), SaveProfile::default(), false)
    }
}

impl UiState {
    pub fn new(settings: GameSettings, save_profile: SaveProfile, has_existing_save: bool) -> Self {
        let next_stage_num = save_profile.highest_unlocked_stage.clamp(1, 8);
        let upcoming = Act1ZoneId::ALL_STAGES
            .get((next_stage_num as usize).saturating_sub(1))
            .copied()
            .unwrap_or(Act1ZoneId::Stage1SpaetiRain);
        let audio_mode = if settings.low_latency_audio {
            AudioBackendMode::ExclusiveLowLatency
        } else {
            AudioBackendMode::SharedDefault
        };
        Self {
            app_screen: AppScreen::MainMenu,
            settings_open: false,
            settings_tab: SettingsTab::Audio,
            studio_tab: StudioTab::DrumMachine,
            stage_select_open: false,
            workbench_open: false,
            selected_slot: 1,
            selected_upcoming_stage: upcoming,
            drum_ui: DrumUiState::default(),
            settings,
            save_profile,
            has_existing_save,
            confirm_new_game: false,
            audio_mode,
            import_base64_input: String::new(),
            status_message: None,
            show_player_down_banner: false,
            text_edit_focused: false,
            frame_time_ms: 8.33,
            fps: 120.0,
            anim_time_secs: 0.0,
            last_tap_offset_ms: None,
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
        style.visuals.window_fill = Color32::from_rgba_unmultiplied(11, 13, 20, 240);
        style.visuals.panel_fill = Color32::from_rgba_unmultiplied(18, 22, 36, 234);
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
    pub midi_port_name: Option<&'a str>,
    pub audio_backend_name: &'a str,
}

/// Builds the full KRAFTWERK game shell, HUD, Studio Console, Settings Modal, Pause Menu, and Rank Cards.
pub fn build_ui(ctx: &Context, state: &mut UiState, data: &UiFrameData<'_>) -> Vec<UiAction> {
    state.ensure_theme(ctx);
    state.text_edit_focused = false;
    let mut actions = Vec::new();

    match state.app_screen {
        AppScreen::MainMenu => {
            draw_main_menu(ctx, state, data, &mut actions);
            if state.settings_open {
                draw_settings_modal(ctx, state, data, &mut actions);
            }
            return actions;
        }
        AppScreen::StageClear => {
            draw_stage_clear_screen(ctx, state, data, &mut actions);
            return actions;
        }
        AppScreen::Paused | AppScreen::InGame => {}
    }

    if data.snapshot.zone == Act1ZoneId::Act1Victory {
        draw_act1_victory_screen(ctx, data, &mut actions);
        return actions;
    }

    // Combat & Studio HUD
    draw_top_left_zone_clock(ctx, state, data);
    draw_boss_bar(ctx, data);
    if !state.workbench_open {
        draw_bottom_left_vitals(ctx, data);
    }
    if !(state.workbench_open && data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio) {
        draw_bottom_center_rack(ctx, state, data, &mut actions);
    }
    draw_bottom_right_telemetry_and_prompts(ctx, state, data, &mut actions);

    if state.show_player_down_banner && data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio {
        draw_player_down_banner(ctx, state);
    }

    // Studio Console ONLY opens in NeukoellnWgStudio (Stage Lock-In enforced!)
    if state.workbench_open && data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio {
        draw_studio_console(ctx, state, data, &mut actions);
    }

    // Prevent HUD/Studio buttons from stealing keyboard focus (e.g. Space Dash) unless text edit is active.
    if state.app_screen == AppScreen::InGame && !state.settings_open && !state.text_edit_focused {
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    if state.app_screen == AppScreen::Paused {
        draw_pause_menu(ctx, state, data, &mut actions);
    }

    if state.settings_open {
        draw_settings_modal(ctx, state, data, &mut actions);
    }

    actions
}

fn cyber_panel_frame(border: Color32) -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 228))
        .stroke(Stroke::new(1.5, border))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(12, 9))
}

fn draw_main_menu(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let screen_rect = ctx.content_rect();
    // Subtle translucent vignette over the live rainy Berlin background
    Area::new(Id::unique("main_menu_vignette"))
        .fade_in(false)
        .fixed_pos(Pos2::ZERO)
        .order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(
                screen_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(8, 10, 18, 128),
            );
        });

    Area::new(Id::unique("main_menu_panel"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Middle)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 238))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    let width = if state.stage_select_open { 720.0 } else { 520.0 };
                    ui.set_width(width);
                    ui.set_max_width(width);

                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("ACT I // NEUKÖLLN SIGNAL")
                                .font(FontId::monospace(12.0))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new("K R A F T W E R K")
                                .font(FontId::monospace(38.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.label(
                            RichText::new("2.5D PROCEDURAL VECTOR SYNTH ACTION-RPG")
                                .font(FontId::monospace(11.5))
                                .color(ACID_MAGENTA),
                        );
                        ui.add_space(8.0);

                        // Live animated oscilloscope pulse bar
                        draw_menu_oscilloscope_bar(ui, width - 24.0, 32.0, data.telemetry, state.anim_time_secs);
                        ui.add_space(12.0);

                        let has_save_to_overwrite = state.has_existing_save
                            || state.save_profile.highest_unlocked_stage > 1
                            || !state.save_profile.cleared_stages.is_empty();
                        if has_save_to_overwrite {
                            let cont_lbl = format!(
                                "  CONTINUE (STAGE {} · {} SHARDS)  ",
                                state.save_profile.highest_unlocked_stage,
                                state.save_profile.signal_shards
                            );
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(cont_lbl)
                                            .font(FontId::monospace(14.5))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(NEON_CYAN)
                                    .min_size(EguiVec2::new(320.0, 36.0)),
                                )
                                .clicked()
                            {
                                state.confirm_new_game = false;
                                actions.push(UiAction::ContinueCampaign);
                            }
                            ui.add_space(6.0);
                        }

                        let (new_lbl, new_fill, new_stroke, new_txt_col) = if state.confirm_new_game {
                            (
                                "CONFIRM NEW GAME? (OVERWRITES SAVE)",
                                ACID_MAGENTA,
                                ACID_MAGENTA,
                                Color32::WHITE,
                            )
                        } else if has_save_to_overwrite {
                            ("  NEW GAME  ", BG_SLATE, NEON_CYAN, TEXT_LIGHT)
                        } else {
                            ("  NEW GAME  ", NEON_CYAN, NEON_CYAN, BG_INK)
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(new_lbl)
                                        .font(FontId::monospace(if state.confirm_new_game { 11.5 } else { 13.5 }))
                                        .strong()
                                        .color(new_txt_col),
                                )
                                .fill(new_fill)
                                .stroke(Stroke::new(1.2, new_stroke))
                                .min_size(EguiVec2::new(320.0, 34.0)),
                            )
                            .clicked()
                        {
                            if has_save_to_overwrite && !state.confirm_new_game {
                                state.confirm_new_game = true;
                            } else {
                                state.confirm_new_game = false;
                                actions.push(UiAction::NewGame);
                            }
                        }
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.add_space((width - 328.0) * 0.5);
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(if state.stage_select_open {
                                            "▲ HIDE STAGE SELECT"
                                        } else {
                                            "▼ STAGE SELECT"
                                        })
                                        .font(FontId::monospace(12.0))
                                        .color(SODIUM_AMBER),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(158.0, 30.0)),
                                )
                                .clicked()
                            {
                                state.confirm_new_game = false;
                                state.stage_select_open = !state.stage_select_open;
                            }

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("SETTINGS")
                                            .font(FontId::monospace(12.0))
                                            .color(TEXT_LIGHT),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(158.0, 30.0)),
                                )
                                .clicked()
                            {
                                state.confirm_new_game = false;
                                state.settings_open = true;
                            }
                        });

                        ui.add_space(6.0);
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("QUIT")
                                        .font(FontId::monospace(11.5))
                                        .color(TEXT_MUTED),
                                )
                                .fill(BG_INK)
                                .stroke(Stroke::new(1.0, PANEL_BORDER))
                                .min_size(EguiVec2::new(140.0, 26.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::QuitApp);
                        }
                    });

                    if state.stage_select_open {
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        draw_stage_select_grid(ui, &state.save_profile, actions);
                    }

                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Audio: {}  •  MIDI: {}",
                                data.audio_backend_name,
                                data.midi_port_name.unwrap_or("None")
                            ))
                            .font(FontId::monospace(9.5))
                            .color(TEXT_MUTED),
                        );
                    });
                });
        });
}

fn draw_menu_oscilloscope_bar(
    ui: &mut Ui,
    width: f32,
    height: f32,
    tel: &AudioTelemetry,
    time_secs: f64,
) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), BG_INK);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, PANEL_BORDER),
        StrokeKind::Inside,
    );

    let wf = &tel.waveform;
    let mid_y = rect.center().y;
    let amp = rect.height() * 0.40;
    let has_live_audio = wf.iter().any(|s| s.abs() > 0.004);
    let n = 72usize;
    let mut pts = Vec::with_capacity(n);

    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let x = rect.left() + 4.0 + t * (rect.width() - 8.0);
        let s = if has_live_audio && !wf.is_empty() {
            let idx = ((t * (wf.len() - 1) as f32) as usize).min(wf.len() - 1);
            wf[idx]
        } else {
            // Clean analytical Berlin 124 BPM sub-pulse carrier when idle
            let phase = (t * 6.0 + time_secs as f32 * 2.1) * std::f32::consts::TAU;
            let env = 0.35 + 0.65 * ((time_secs as f32 * 2.066 * std::f32::consts::TAU).sin() * 0.5 + 0.5);
            (phase.sin() * 0.55 + (phase * 2.0).sin() * 0.25) * env * 0.65
        };
        pts.push(Pos2::new(x, mid_y - s.clamp(-1.0, 1.0) * amp));
    }

    painter.line(
        pts.clone(),
        PathStroke::new(4.0, Color32::from_rgba_unmultiplied(0, 245, 212, 48)),
    );
    painter.line(pts, PathStroke::new(1.8, NEON_CYAN));
}

fn draw_stage_select_grid(ui: &mut Ui, save: &SaveProfile, actions: &mut Vec<UiAction>) {
    ui.label(
        RichText::new("ACT I STAGE SELECT (NEUKÖLLN → SUBSTATION 09)")
            .font(FontId::monospace(10.5))
            .strong()
            .color(SODIUM_AMBER),
    );
    ui.add_space(4.0);

    egui::Grid::new("stage_select_grid")
        .num_columns(3)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            for (idx, zone) in Act1ZoneId::ALL_STAGES.iter().enumerate() {
                let stage_num = zone.stage_number().unwrap_or(1);
                let unlocked = stage_num <= save.highest_unlocked_stage;
                let rank_opt = save
                    .best_ranks
                    .iter()
                    .find(|(k, _)| *k == stage_num)
                    .map(|(_, r)| r.rank);
                let prof = zone.audio_profile();

                draw_stage_tile(ui, *zone, unlocked, rank_opt, prof.bpm, prof.scale.name(), actions);
                if (idx + 1) % 3 == 0 {
                    ui.end_row();
                }
            }

            // B-Side tile
            let b_rank = save
                .best_ranks
                .iter()
                .find(|(k, _)| *k == 9)
                .map(|(_, r)| r.rank);
            let b_prof = Act1ZoneId::BSideKottiUnderground.audio_profile();
            draw_stage_tile(
                ui,
                Act1ZoneId::BSideKottiUnderground,
                save.b_side_unlocked,
                b_rank,
                b_prof.bpm,
                b_prof.scale.name(),
                actions,
            );
            ui.end_row();
        });
}

fn draw_stage_tile(
    ui: &mut Ui,
    zone: Act1ZoneId,
    unlocked: bool,
    rank: Option<StageRank>,
    bpm: f32,
    scale_name: &str,
    actions: &mut Vec<UiAction>,
) {
    let border = if unlocked { NEON_CYAN } else { PANEL_BORDER };
    Frame::new()
        .fill(if unlocked { BG_SLATE } else { BG_INK })
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(204.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(zone.display_name())
                        .font(FontId::monospace(9.5))
                        .strong()
                        .color(if unlocked { NEON_CYAN } else { TEXT_MUTED }),
                );
                if let Some(r) = rank {
                    ui.label(
                        RichText::new(format!("[{}]", r.label()))
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(rank_color(r)),
                    );
                }
            });
            ui.label(
                RichText::new(format!("{:.0} BPM · {}", bpm, scale_name))
                    .font(FontId::monospace(9.0))
                    .color(TEXT_MUTED),
            );
            let btn_lbl = if unlocked { "LAUNCH" } else { "LOCKED" };
            let btn = Button::new(
                RichText::new(btn_lbl)
                    .font(FontId::monospace(9.5))
                    .strong()
                    .color(if unlocked { BG_INK } else { TEXT_MUTED }),
            )
            .fill(if unlocked { SODIUM_AMBER } else { BG_INK })
            .min_size(EguiVec2::new(82.0, 20.0));
            if ui.add_enabled(unlocked, btn).clicked() {
                actions.push(UiAction::LaunchStage(zone));
            }
        });
}

fn draw_pause_menu(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let screen_rect = ctx.content_rect();
    Area::new(Id::unique("pause_backdrop"))
        .fade_in(false)
        .fixed_pos(Pos2::ZERO)
        .order(Order::Middle)
        .show(ctx, |ui| {
            ui.painter().rect_filled(
                screen_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(6, 8, 14, 175),
            );
        });

    Area::new(Id::unique("pause_menu_modal"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 245))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(26, 20))
                .show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("SIGNAL PAUSED // CLUB MUFFLE ACTIVE")
                                .font(FontId::monospace(10.0))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new("PAUSED")
                                .font(FontId::monospace(26.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.label(
                            RichText::new(data.snapshot.zone.display_name())
                                .font(FontId::monospace(11.0))
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(12.0);

                        if ui
                            .add(
                                Button::new(
                                    RichText::new("RESUME [ESC]")
                                        .font(FontId::monospace(13.0))
                                        .strong()
                                        .color(BG_INK),
                                )
                                .fill(NEON_CYAN)
                                .min_size(EguiVec2::new(260.0, 34.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ResumeGame);
                        }
                        ui.add_space(6.0);

                        if data.snapshot.zone.is_combat_stage() {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("RESTART STAGE")
                                            .font(FontId::monospace(12.0))
                                            .color(SODIUM_AMBER),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(260.0, 30.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::RestartCurrentStage);
                            }
                            ui.add_space(6.0);
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new("SETTINGS")
                                        .font(FontId::monospace(12.0))
                                        .color(TEXT_LIGHT),
                                )
                                .fill(BG_SLATE)
                                .min_size(EguiVec2::new(260.0, 30.0)),
                            )
                            .clicked()
                        {
                            state.settings_open = true;
                        }
                        ui.add_space(6.0);

                        if data.snapshot.zone != Act1ZoneId::NeukoellnWgStudio {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("RETURN TO WG STUDIO")
                                            .font(FontId::monospace(12.0))
                                            .color(NEON_CYAN),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(260.0, 30.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ReturnToStudio);
                            }
                            ui.add_space(6.0);
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new("MAIN MENU")
                                        .font(FontId::monospace(12.0))
                                        .color(ACID_MAGENTA),
                                )
                                .fill(BG_INK)
                                .stroke(Stroke::new(1.0, ACID_MAGENTA))
                                .min_size(EguiVec2::new(260.0, 28.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ReturnToMainMenu);
                        }
                    });
                });
        });
}

fn draw_settings_modal(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let mut edited = state.settings.clone();
    let mut changed = false;

    Area::new(Id::unique("settings_modal"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 248))
                .stroke(Stroke::new(2.0, SODIUM_AMBER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width(560.0);
                    ui.set_max_width(560.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("SYSTEM SETTINGS // PERSISTED TO SETTINGS.RON")
                                .font(FontId::monospace(13.0))
                                .strong()
                                .color(SODIUM_AMBER),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(
                                    RichText::new("X CLOSE [ESC]")
                                        .font(FontId::monospace(10.5))
                                        .color(ACID_MAGENTA),
                                )
                                .clicked()
                            {
                                state.settings_open = false;
                                actions.push(UiAction::CloseSettings);
                            }
                        });
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let tabs = [
                            (SettingsTab::Audio, "AUDIO"),
                            (SettingsTab::Video, "VIDEO & FEEL"),
                            (SettingsTab::Gameplay, "GAMEPLAY"),
                            (SettingsTab::ControlsMidi, "CONTROLS & MIDI"),
                        ];
                        for (tab, lbl) in tabs {
                            let active = state.settings_tab == tab;
                            let btn = Button::new(
                                RichText::new(lbl)
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(if active { BG_INK } else { TEXT_LIGHT }),
                            )
                            .fill(if active { NEON_CYAN } else { BG_SLATE });
                            if ui.add(btn).clicked() {
                                state.settings_tab = tab;
                            }
                        }
                    });
                    ui.separator();

                    match state.settings_tab {
                        SettingsTab::Audio => {
                            ui.label(
                                RichText::new("4-BUS MIXER")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            changed |= ui
                                .add(Slider::new(&mut edited.master_vol, 0.0..=1.2).text("Master Bus"))
                                .changed();
                            changed |= ui
                                .add(Slider::new(&mut edited.synth_vol, 0.0..=1.2).text("Player Synth Bus"))
                                .changed();
                            changed |= ui
                                .add(Slider::new(&mut edited.music_vol, 0.0..=1.2).text("Music / Drums Bus"))
                                .changed();
                            changed |= ui
                                .add(Slider::new(&mut edited.sfx_vol, 0.0..=1.2).text("SFX Bus"))
                                .changed();

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("AUDIO BACKEND & DEVICE")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            ui.horizontal(|ui| {
                                let shared = !edited.low_latency_audio;
                                if ui.selectable_label(shared, "Shared Mixer").clicked() && !shared {
                                    edited.low_latency_audio = false;
                                    changed = true;
                                    actions.push(UiAction::SwitchAudioBackend(
                                        AudioBackendMode::SharedDefault,
                                    ));
                                }
                                if ui
                                    .selectable_label(!shared, "Exclusive Low-Latency (128)")
                                    .clicked()
                                    && shared
                                {
                                    edited.low_latency_audio = true;
                                    changed = true;
                                    actions.push(UiAction::SwitchAudioBackend(
                                        AudioBackendMode::ExclusiveLowLatency,
                                    ));
                                }
                            });
                            ui.label(
                                RichText::new(format!("Live Device: {}", data.audio_backend_name))
                                    .font(FontId::monospace(9.5))
                                    .color(TEXT_MUTED),
                            );

                            ui.add_space(8.0);
                            // Interactive Rhythm Offset Calibrator (-50..+50 ms)
                            Frame::new()
                                .fill(BG_SLATE)
                                .stroke(Stroke::new(1.0, NEON_CYAN))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("RHYTHM OFFSET CALIBRATOR (120 BPM)")
                                            .font(FontId::monospace(10.5))
                                            .strong()
                                            .color(SODIUM_AMBER),
                                    );
                                    changed |= ui
                                        .add(
                                            Slider::new(&mut edited.rhythm_offset_ms, -50.0..=50.0)
                                                .suffix(" ms")
                                                .text("Latency Offset"),
                                        )
                                        .changed();

                                    // 120 BPM (0.5 s period) metronome phase
                                    let phase = (state.anim_time_secs * 2.0).fract() as f32;
                                    let flash = (1.0 - phase * 4.0).clamp(0.0, 1.0);
                                    ui.horizontal(|ui| {
                                        let (led_r, _) = ui.allocate_exact_size(
                                            EguiVec2::new(26.0, 26.0),
                                            Sense::hover(),
                                        );
                                        let c = led_r.center();
                                        let col = Color32::from_rgb(
                                            (40.0 + 215.0 * flash) as u8,
                                            (50.0 + 195.0 * flash) as u8,
                                            (70.0 + 142.0 * flash) as u8,
                                        );
                                        ui.painter().circle_filled(c, 8.0 + flash * 3.0, col);
                                        ui.painter().circle_stroke(c, 11.0, Stroke::new(1.0, NEON_CYAN));

                                        let space_tapped =
                                            ui.input(|i| i.key_pressed(Key::Space));
                                        let btn_clicked = ui
                                            .add(
                                                Button::new(
                                                    RichText::new("TAP BEAT / SPACE")
                                                        .font(FontId::monospace(11.0))
                                                        .strong()
                                                        .color(BG_INK),
                                                )
                                                .fill(NEON_CYAN),
                                            )
                                            .clicked();

                                        if btn_clicked || space_tapped {
                                            let err_cycles = if phase > 0.5 {
                                                phase - 1.0
                                            } else {
                                                phase
                                            };
                                            let err_ms = (err_cycles * 500.0).clamp(-50.0, 50.0);
                                            edited.rhythm_offset_ms =
                                                (edited.rhythm_offset_ms * 0.5 + err_ms * 0.5)
                                                    .clamp(-50.0, 50.0);
                                            state.last_tap_offset_ms = Some(err_ms);
                                            changed = true;
                                        }

                                        if let Some(last_err) = state.last_tap_offset_ms {
                                            ui.label(
                                                RichText::new(format!("Tap Δ {:+.1} ms", last_err))
                                                    .font(FontId::monospace(10.0))
                                                    .color(TEXT_LIGHT),
                                            );
                                        }
                                    });
                                });
                        }
                        SettingsTab::Video => {
                            changed |= ui.checkbox(&mut edited.fullscreen, "Borderless Fullscreen [F11]").changed();
                            changed |= ui.checkbox(&mut edited.vsync, "VSync (AutoVsync)").changed();
                            changed |= ui
                                .add(
                                    Slider::new(&mut edited.bloom_intensity, 0.0..=1.5)
                                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                        .text("Bloom Intensity"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    Slider::new(&mut edited.screen_shake, 0.0..=1.0)
                                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                        .text("Screen Shake"),
                                )
                                .changed();

                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Berlin Rain Density:").size(12.0));
                                for (dens, lbl) in [
                                    (RainDensity::Low, "Low"),
                                    (RainDensity::Medium, "Medium"),
                                    (RainDensity::High, "High"),
                                ] {
                                    if ui
                                        .selectable_label(edited.rain_density == dens, lbl)
                                        .clicked()
                                    {
                                        edited.rain_density = dens;
                                        changed = true;
                                    }
                                }
                            });
                            changed |= ui
                                .checkbox(&mut edited.show_perf_hud, "Show FPS / Frame-Time HUD")
                                .changed();
                        }
                        SettingsTab::Gameplay => {
                            ui.label(
                                RichText::new("DIFFICULTY SCALING")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            for diff in [
                                Difficulty::Story,
                                Difficulty::Standard,
                                Difficulty::BerlinHardcore,
                            ] {
                                if ui
                                    .selectable_label(edited.difficulty == diff, diff.name())
                                    .clicked()
                                {
                                    edited.difficulty = diff;
                                    changed = true;
                                }
                            }
                            ui.add_space(8.0);
                            changed |= ui
                                .checkbox(
                                    &mut edited.rhythm_assist,
                                    "Rhythm Assist (Wider On-Beat timing windows)",
                                )
                                .changed();
                            changed |= ui
                                .checkbox(
                                    &mut edited.free_pitch_override,
                                    "Free-Pitch Industrial Override (Bypass Dark Scale quantization)",
                                )
                                .changed();
                        }
                        SettingsTab::ControlsMidi => {
                            ui.label(
                                RichText::new("KEYBOARD & MOUSE BINDINGS")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            egui::Grid::new("settings_keybinds_grid")
                                .num_columns(2)
                                .spacing([16.0, 4.0])
                                .show(ui, |ui| {
                                    let rows = [
                                        ("WASD / Arrows", "Move (2:1 Isometric Screen-Aligned)"),
                                        ("Mouse Aim", "Ground-Plane Synth Targeting"),
                                        ("RMB / K / 1", "Slot 1 — SUB / BASS (Poise & Gate Slam)"),
                                        ("LMB / J / 2", "Slot 2 — LEAD / ARP (Waveform Slash)"),
                                        ("Q / 3", "Slot 3 — PAD / TEXTURE (Regen Slow Dome)"),
                                        ("E / Shift / 4", "Slot 4 — PERC PARRY (Deflect + Vent Heat)"),
                                        ("Space  |  R", "Tempo Dash  |  Half-Time Drop (100%)"),
                                        ("B  |  Tab  |  Esc", "Studio Console  |  Cycle Bank  |  Pause"),
                                    ];
                                    for (k, desc) in rows {
                                        ui.label(
                                            RichText::new(k)
                                                .font(FontId::monospace(10.5))
                                                .color(SODIUM_AMBER),
                                        );
                                        ui.label(RichText::new(desc).size(11.5).color(TEXT_LIGHT));
                                        ui.end_row();
                                    }
                                });
                            ui.add_space(8.0);
                            ui.separator();
                            ui.horizontal(|ui| {
                                let midi_txt =
                                    data.midi_port_name.unwrap_or("No USB/DIN MIDI Controller");
                                ui.label(
                                    RichText::new(format!("MIDI DEVICE: {midi_txt}"))
                                        .font(FontId::monospace(10.5))
                                        .color(if data.midi_port_name.is_some() {
                                            NEON_CYAN
                                        } else {
                                            TEXT_MUTED
                                        }),
                                );
                                if ui.button("Rescan MIDI").clicked() {
                                    actions.push(UiAction::RescanMidi);
                                }
                            });
                        }
                    }
                });
        });

    if changed {
        state.settings = edited.clone();
        actions.push(UiAction::ApplySettings(edited));
    }
}

fn draw_studio_console(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let slot = state.selected_slot.min(3);
    let screen_h = ctx.content_rect().height().max(520.0);

    Area::new(Id::unique("studio_console_panel"))
        .fade_in(false)
        .anchor(Align2::LEFT_TOP, EguiVec2::new(12.0, 86.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                // Leave right half of 1280px viewport open so Aoi & Soundcheck Dummy stay live!
                ui.set_width(572.0);
                ui.set_max_width(572.0);
                ui.set_max_height((screen_h - 104.0).max(540.0));

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("NEUKÖLLN WG STUDIO CONSOLE")
                            .font(FontId::monospace(12.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} SHARDS", data.snapshot.signal_shards))
                            .font(FontId::monospace(11.0))
                            .strong()
                            .color(SODIUM_AMBER),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(
                                RichText::new("X [ESC]")
                                    .font(FontId::monospace(10.0))
                                    .color(ACID_MAGENTA),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ToggleStudioConsole);
                        }
                    });
                });

                // 3 Crisp Studio Tabs
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let tabs = [
                        (StudioTab::DrumMachine, "1. DRUM MACHINE (4-BAR)"),
                        (StudioTab::SynthAndRoll, "2. SYNTH RACK & PIANO ROLL"),
                        (StudioTab::StageAndUpgrades, "3. UPGRADES & LAUNCH"),
                    ];
                    for (tab, lbl) in tabs {
                        let active = state.studio_tab == tab;
                        let btn = Button::new(
                            RichText::new(lbl)
                                .font(FontId::monospace(10.0))
                                .strong()
                                .color(if active { BG_INK } else { TEXT_LIGHT }),
                        )
                        .fill(if active { NEON_CYAN } else { BG_SLATE });
                        if ui.add(btn).clicked() {
                            state.studio_tab = tab;
                        }
                    }
                });
                ui.separator();

                ScrollArea::vertical()
                    .id_salt("studio_console_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| match state.studio_tab {
                        StudioTab::DrumMachine => {
                            draw_drum_machine_panel(
                                ui,
                                &state.save_profile.beat,
                                &mut state.drum_ui,
                                data.snapshot,
                                &state.save_profile.unlocked_drums,
                                slot,
                                actions,
                            );
                        }
                        StudioTab::SynthAndRoll => {
                            draw_synth_and_roll_tab(ctx, ui, state, data, slot, actions);
                        }
                        StudioTab::StageAndUpgrades => {
                            draw_upgrades_and_stage_tab(ui, state, data, actions);
                        }
                    });
            });
        });
}

fn draw_synth_and_roll_tab(
    ctx: &Context,
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    slot: usize,
    actions: &mut Vec<UiAction>,
) {
    // Slot tabs + Soundcheck telemetry strip
    ui.horizontal(|ui| {
        let slot_labels = ["1 SUB", "2 LEAD", "3 PAD", "4 PERC"];
        for (i, lbl) in slot_labels.iter().enumerate() {
            let selected = slot == i;
            let btn = Button::new(
                RichText::new(*lbl)
                    .font(FontId::monospace(10.5))
                    .strong()
                    .color(if selected { BG_INK } else { TEXT_LIGHT }),
            )
            .fill(if selected { NEON_CYAN } else { BG_SLATE });
            if ui.add(btn).clicked() {
                actions.push(UiAction::SelectSlot(i));
            }
        }
        ui.add_space(4.0);
        for b in 0..3 {
            let active = data.snapshot.player.active_bank == b;
            let btn = Button::new(
                RichText::new(format!("B{}", b + 1))
                    .font(FontId::monospace(9.5))
                    .color(if active { BG_INK } else { SODIUM_AMBER }),
            )
            .fill(if active { SODIUM_AMBER } else { BG_SLATE });
            if ui.add(btn).clicked() {
                actions.push(UiAction::SelectBank(b));
            }
        }
        ui.add_space(6.0);
        let sc = &data.snapshot.soundcheck;
        ui.label(
            RichText::new(format!(
                "DPS {:.0} | HIT {:.0} | GATE {:.0}",
                sc.live_dps, sc.last_hit_damage, sc.last_threshold_power
            ))
            .font(FontId::monospace(9.5))
            .color(SODIUM_AMBER),
        );
    });

    ui.add_space(4.0);
    let patch = &data.active_slots[slot];
    let mut edited = patch.clone();
    let mut changed = false;

    let SynthEngine::Subtractive {
        osc1,
        osc2,
        filter,
        envelope,
        lfo,
        ..
    } = &mut edited.engine;

    // OSC 1 & OSC 2 compact side-by-side waveform selectors (with Act I unlocks)
    ui.horizontal(|ui| {
        changed |= draw_act1_osc_selector(ui, "OSC 1", osc1, &state.save_profile.unlocked_oscs);
        ui.add_space(6.0);
        changed |= draw_act1_osc_selector(ui, "OSC 2", osc2, &state.save_profile.unlocked_oscs);
    });

    ui.add_space(3.0);
    // Custom Hardware Rotary Knobs: Osc Mix/Detune/Param + Filter + ADSR + LFO
    Frame::new()
        .fill(BG_SLATE)
        .stroke(Stroke::new(1.0, PANEL_BORDER))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("EURORACK BASE SYNTH // NO FX")
                        .font(FontId::monospace(9.0))
                        .strong()
                        .color(SODIUM_AMBER),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new("LFO:")
                        .font(FontId::monospace(9.0))
                        .color(TEXT_MUTED),
                );
                for (tgt, lbl) in [
                    (LfoTarget::FilterCutoff, "Cut"),
                    (LfoTarget::PulseWidth, "PWM"),
                    (LfoTarget::PitchCents, "Pitch"),
                    (LfoTarget::Amp, "Amp"),
                ] {
                    if ui.selectable_label(lfo.target == tgt, lbl).clicked() {
                        lfo.target = tgt;
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = EguiVec2::new(4.0, 3.0);
                changed |= rotary_knob(
                    ui,
                    ("osc1_det", slot),
                    "O1 DET",
                    &mut osc1.detune_cents,
                    -50.0..=50.0,
                    0.0,
                    "c",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("osc1_mix", slot),
                    "O1 MIX",
                    &mut osc1.mix,
                    0.0..=1.5,
                    1.0,
                    "%",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();
                changed |= draw_osc_param_knob(ui, ("osc1_prm", slot), "O1 PRM", &mut osc1.waveform, NEON_CYAN);

                changed |= rotary_knob(
                    ui,
                    ("osc2_det", slot),
                    "O2 DET",
                    &mut osc2.detune_cents,
                    -50.0..=50.0,
                    5.0,
                    "c",
                    SODIUM_AMBER,
                    30.0,
                    false,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("osc2_mix", slot),
                    "O2 MIX",
                    &mut osc2.mix,
                    0.0..=1.5,
                    0.35,
                    "%",
                    SODIUM_AMBER,
                    30.0,
                    false,
                )
                .changed();
                changed |= draw_osc_param_knob(ui, ("osc2_prm", slot), "O2 PRM", &mut osc2.waveform, SODIUM_AMBER);

                changed |= rotary_knob(
                    ui,
                    ("flt_cut", slot),
                    "CUTOFF",
                    &mut filter.cutoff_hz,
                    80.0..=6000.0,
                    1600.0,
                    "Hz",
                    NEON_CYAN,
                    30.0,
                    true,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("flt_res", slot),
                    "RES Q",
                    &mut filter.resonance_q,
                    0.0..=0.92,
                    0.45,
                    "",
                    ACID_MAGENTA,
                    30.0,
                    false,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("flt_key", slot),
                    "KEY TRK",
                    &mut filter.key_tracking,
                    0.0..=1.0,
                    0.4,
                    "%",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();

                changed |= rotary_knob(
                    ui,
                    ("env_a", slot),
                    "ATTACK",
                    &mut envelope.attack_ms,
                    0.5..=320.0,
                    5.0,
                    "ms",
                    SODIUM_AMBER,
                    30.0,
                    true,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("env_d", slot),
                    "DECAY",
                    &mut envelope.decay_ms,
                    20.0..=800.0,
                    180.0,
                    "ms",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("env_s", slot),
                    "SUSTAIN",
                    &mut envelope.sustain_level,
                    0.0..=1.0,
                    0.25,
                    "%",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("env_r", slot),
                    "RELEASE",
                    &mut envelope.release_ms,
                    10.0..=600.0,
                    65.0,
                    "ms",
                    NEON_CYAN,
                    30.0,
                    false,
                )
                .changed();

                changed |= rotary_knob(
                    ui,
                    ("lfo_rate", slot),
                    "LFO HZ",
                    &mut lfo.rate_hz,
                    0.1..=25.0,
                    3.0,
                    "Hz",
                    ACID_MAGENTA,
                    30.0,
                    true,
                )
                .changed();
                changed |= rotary_knob(
                    ui,
                    ("lfo_depth", slot),
                    "LFO DEP",
                    &mut lfo.depth,
                    0.0..=1.0,
                    0.15,
                    "%",
                    ACID_MAGENTA,
                    30.0,
                    false,
                )
                .changed();
            });
        });

    ui.add_space(2.0);
    // Live Filter & ADSR curve visualizers side by side
    ui.horizontal(|ui| {
        draw_filter_curve(ui, filter.cutoff_hz, filter.resonance_q, 268.0, 38.0);
        draw_adsr_curve(ui, envelope, 268.0, 38.0);
    });

    ui.add_space(2.0);
    // Compiled combat stat pills (compile_act1) with Gate / Hi-Pass threshold cues
    let stats = CompiledPatchStats::compile_act1(&edited);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = EguiVec2::new(4.0, 2.0);
        let gate_col = if stats.threshold_power >= 32.0 {
            NEON_CYAN
        } else {
            SODIUM_AMBER
        };
        let cut_col = if stats.cutoff_hz >= 600.0 || matches!(stats.primary_waveform, Waveform::Noise) {
            NEON_CYAN
        } else {
            ACID_MAGENTA
        };
        let pills = [
            (format!("DMG {:.0}", stats.base_damage), NEON_CYAN),
            (format!("RNG {:.1}m", stats.range), TEXT_LIGHT),
            (format!("WID {:.1}m", stats.width), TEXT_LIGHT),
            (format!("POISE {:.0}", stats.poise_damage), SODIUM_AMBER),
            (format!("SHD x{:.2}", stats.shield_break_mult), NEON_CYAN),
            (format!("GATE {:.0}/32", stats.threshold_power), gate_col),
            (format!("CUT {:.0}/600Hz", stats.cutoff_hz), cut_col),
            (format!("HEAT {:.1}", stats.voice_heat_per_shot), ACID_MAGENTA),
        ];
        for (txt, col) in pills {
            Frame::new()
                .fill(BG_INK)
                .stroke(Stroke::new(1.0, PANEL_BORDER))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(4, 1))
                .show(ui, |ui| {
                    ui.label(RichText::new(txt).font(FontId::monospace(8.5)).color(col));
                });
        }
    });

    if changed {
        edited.strip_fx_for_act1();
        actions.push(UiAction::ApplyPatch(slot, Box::new(edited.clone())));
    }

    ui.add_space(3.0);
    // 4-Beat x 2-Octave Dark-Scale Piano Roll
    draw_piano_roll_panel(
        ui,
        slot,
        &edited,
        state.selected_upcoming_stage,
        data.snapshot,
        actions,
    );

    ui.add_space(3.0);
    // Base64 Share & Import
    ui.horizontal(|ui| {
        if ui.button("COPY BASE64").clicked() {
            match edited.to_base64_string() {
                Ok(b64) => {
                    ctx.copy_text(b64);
                    state.set_status("Copied Base64 cartridge to clipboard.", true);
                }
                Err(err) => state.set_status(err, false),
            }
        }
        if ui.button("IMPORT BASE64").clicked() && !state.import_base64_input.trim().is_empty() {
            actions.push(UiAction::ImportBase64(slot, state.import_base64_input.clone()));
        }
        let te = ui.add(
            egui::TextEdit::singleline(&mut state.import_base64_input)
                .desired_width(240.0)
                .hint_text("Paste .patch.ron Base64..."),
        );
        state.text_edit_focused = te.has_focus();
    });
    if let Some((msg, ok)) = &state.status_message {
        ui.label(
            RichText::new(msg)
                .font(FontId::monospace(9.5))
                .color(if *ok { NEON_CYAN } else { ACID_MAGENTA }),
        );
    }
}

fn draw_act1_osc_selector(
    ui: &mut Ui,
    label: &str,
    osc: &mut game_data::OscConfig,
    unlocked_oscs: &[WaveformKind],
) -> bool {
    let mut changed = false;
    let cur_kind = osc.waveform.kind();
    ui.label(
        RichText::new(label)
            .font(FontId::monospace(9.5))
            .strong()
            .color(SODIUM_AMBER),
    );
    ComboBox::from_id_salt(format!("act1_osc_{label}"))
        .selected_text(
            RichText::new(cur_kind.name())
                .font(FontId::monospace(10.0))
                .color(NEON_CYAN),
        )
        .width(142.0)
        .show_ui(ui, |ui| {
            for kind in WaveformKind::ALL {
                let unlocked = unlocked_oscs.contains(&kind);
                let txt = if unlocked {
                    kind.name().to_string()
                } else {
                    format!("[LOCKED] {}", kind.name())
                };
                if ui
                    .add_enabled(unlocked, Button::selectable(cur_kind == kind, txt))
                    .on_hover_text(kind.combat_role_desc())
                    .clicked()
                {
                    osc.waveform = kind.default_waveform();
                    changed = true;
                }
            }
        });
    changed
}

fn draw_osc_param_knob(
    ui: &mut Ui,
    id_salt: (&str, usize),
    label: &str,
    waveform: &mut Waveform,
    accent: Color32,
) -> bool {
    match waveform {
        Waveform::Square { pulse_width } | Waveform::PwmSquare { pulse_width } => rotary_knob(
            ui,
            id_salt,
            "PW",
            pulse_width,
            0.10..=0.90,
            0.5,
            "%",
            accent,
            30.0,
            false,
        )
        .changed(),
        Waveform::SuperSaw { spread_cents } => rotary_knob(
            ui,
            id_salt,
            "SPREAD",
            spread_cents,
            0.0..=60.0,
            18.0,
            "c",
            accent,
            30.0,
            false,
        )
        .changed(),
        Waveform::HardSyncAcid { sync_ratio } => rotary_knob(
            ui,
            id_salt,
            "SYNC",
            sync_ratio,
            1.0..=8.0,
            2.5,
            "x",
            accent,
            30.0,
            false,
        )
        .changed(),
        _ => {
            let (rect, _) = ui.allocate_exact_size(EguiVec2::new(46.0, 56.0), Sense::hover());
            let painter = ui.painter();
            painter.text(
                Pos2::new(rect.center().x, rect.top() + 5.5),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(8.5),
                TEXT_MUTED,
            );
            let badge = Rect::from_center_size(rect.center(), EguiVec2::new(42.0, 18.0));
            painter.rect_filled(badge, CornerRadius::same(2), BG_INK);
            painter.rect_stroke(
                badge,
                CornerRadius::same(2),
                Stroke::new(1.0, PANEL_BORDER),
                StrokeKind::Inside,
            );
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "FIXED",
                FontId::monospace(8.0),
                TEXT_MUTED,
            );
            false
        }
    }
}

fn draw_upgrades_and_stage_tab(
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let save = &state.save_profile;

    // 1. Hardware Upgrades
    Frame::new()
        .fill(BG_SLATE)
        .stroke(Stroke::new(1.0, PANEL_BORDER))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("HARDWARE UPGRADES")
                        .font(FontId::monospace(10.5))
                        .strong()
                        .color(NEON_CYAN),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("SIGNAL SHARDS: {}", save.signal_shards))
                        .font(FontId::monospace(11.0))
                        .strong()
                        .color(SODIUM_AMBER),
                );
            });

            let rows = [
                (
                    UpgradeKind::Heatsink,
                    "Copper Heatsink",
                    save.upgrades.heatsink_lv,
                    3u8,
                    format!("+20%/lv cooling ({:.0}%)", save.upgrades.heat_cooling_mult() * 100.0),
                ),
                (
                    UpgradeKind::PsuHeadroom,
                    "Dual-Rail PSU",
                    save.upgrades.psu_lv,
                    3,
                    format!("+2/lv Polyphony (+{})", save.upgrades.polyphony_bonus()),
                ),
                (
                    UpgradeKind::PreampHp,
                    "Signal Preamp HP",
                    save.upgrades.preamp_hp_lv,
                    3,
                    format!("+25/lv Max HP ({:.0})", 100.0 + save.upgrades.max_hp_bonus()),
                ),
                (
                    UpgradeKind::ClockBuffer,
                    "Clock Buffer",
                    save.upgrades.clock_buffer_lv,
                    2,
                    format!("+{:.0}% Beat window", save.upgrades.beat_window_bonus() * 100.0),
                ),
                (
                    UpgradeKind::DashCore,
                    "Dash Core",
                    save.upgrades.dash_core_lv,
                    2,
                    format!("-15%/lv Dash CD ({:.0}%)", save.upgrades.dash_cd_mult() * 100.0),
                ),
            ];

            for (kind, name, lv, max_lv, desc) in rows {
                let maxed = lv >= max_lv;
                let cost = PlayerUpgrades::upgrade_cost(lv);
                let affordable = !maxed && save.signal_shards >= cost;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{name:<18} LV {lv}/{max_lv}"))
                            .font(FontId::monospace(10.0))
                            .color(TEXT_LIGHT),
                    );
                    ui.label(
                        RichText::new(desc)
                            .font(FontId::monospace(9.0))
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lbl = if maxed {
                            "MAXED".to_string()
                        } else {
                            format!("BUY ({cost})")
                        };
                        let btn = Button::new(
                            RichText::new(lbl)
                                .font(FontId::monospace(9.5))
                                .strong()
                                .color(if affordable { BG_INK } else { TEXT_MUTED }),
                        )
                        .fill(if affordable { SODIUM_AMBER } else { BG_INK });
                        if ui.add_enabled(affordable, btn).clicked() {
                            actions.push(UiAction::BuyUpgrade(kind));
                        }
                    });
                });
            }
        });

    ui.add_space(6.0);
    // 2. Soundcheck Dummy Mode & Aoi Jacket Palette
    ui.horizontal(|ui| {
        Frame::new()
            .fill(BG_SLATE)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(256.0);
                ui.label(
                    RichText::new("SOUNDCHECK DUMMY MODE")
                        .font(FontId::monospace(9.5))
                        .strong()
                        .color(NEON_CYAN),
                );
                for (mode, lbl) in [
                    (SoundcheckMode::Standard, "Standard"),
                    (SoundcheckMode::Shielded, "Shielded"),
                    (SoundcheckMode::NoiseGate, "Noise-Gate"),
                    (SoundcheckMode::HiPass, "Hi-Pass"),
                ] {
                    if ui
                        .selectable_label(data.snapshot.soundcheck_mode == mode, lbl)
                        .clicked()
                    {
                        actions.push(UiAction::SetSoundcheckMode(mode));
                    }
                }
            });

        Frame::new()
            .fill(BG_SLATE)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(268.0);
                ui.label(
                    RichText::new("AOI JACKET PALETTE")
                        .font(FontId::monospace(9.5))
                        .strong()
                        .color(NEON_CYAN),
                );
                for pal in AoiPaletteId::ALL {
                    let unlocked = save.unlocked_palettes.contains(&pal);
                    let selected = save.selected_palette == pal;
                    let lbl = if unlocked {
                        pal.name().to_string()
                    } else {
                        format!("[LOCKED] {}", pal.name())
                    };
                    if ui
                        .add_enabled(unlocked, Button::selectable(selected, lbl))
                        .clicked()
                    {
                        actions.push(UiAction::SetPalette(pal));
                    }
                }
            });
    });

    ui.add_space(6.0);
    // 3. Stage Selector & Intel Briefing + LOCK SET & LAUNCH
    Frame::new()
        .fill(BG_INK)
        .stroke(Stroke::new(1.5, NEON_CYAN))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("STAGE SELECTOR & INTEL BRIEFING")
                    .font(FontId::monospace(10.5))
                    .strong()
                    .color(NEON_CYAN),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = EguiVec2::new(4.0, 4.0);
                for zone in Act1ZoneId::ALL_STAGES {
                    let n = zone.stage_number().unwrap_or(1);
                    let unlocked = n <= save.highest_unlocked_stage;
                    let selected = state.selected_upcoming_stage == zone;
                    let rank_tag = save
                        .best_ranks
                        .iter()
                        .find(|(k, _)| *k == n)
                        .map(|(_, r)| format!("·{}", r.rank.label()))
                        .unwrap_or_default();
                    let lbl = format!("S{n}{rank_tag}");
                    let btn = Button::new(
                        RichText::new(lbl)
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(if selected {
                                BG_INK
                            } else if unlocked {
                                TEXT_LIGHT
                            } else {
                                TEXT_MUTED
                            }),
                    )
                    .fill(if selected {
                        NEON_CYAN
                    } else if unlocked {
                        BG_SLATE
                    } else {
                        BG_INK
                    });
                    if ui.add_enabled(unlocked, btn).clicked() {
                        state.selected_upcoming_stage = zone;
                        actions.push(UiAction::SetStudioAuditionStage(zone));
                    }
                }
                let b_selected =
                    state.selected_upcoming_stage == Act1ZoneId::BSideKottiUnderground;
                let b_btn = Button::new(
                    RichText::new("B-SIDE")
                        .font(FontId::monospace(10.0))
                        .strong()
                        .color(if b_selected {
                            BG_INK
                        } else if save.b_side_unlocked {
                            ACID_MAGENTA
                        } else {
                            TEXT_MUTED
                        }),
                )
                .fill(if b_selected { ACID_MAGENTA } else { BG_SLATE });
                if ui.add_enabled(save.b_side_unlocked, b_btn).clicked() {
                    state.selected_upcoming_stage = Act1ZoneId::BSideKottiUnderground;
                    actions.push(UiAction::SetStudioAuditionStage(
                        Act1ZoneId::BSideKottiUnderground,
                    ));
                }
            });

            let target = state.selected_upcoming_stage;
            let prof = target.audio_profile();
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "{}  |  {:.0} BPM  |  SCALE: {}",
                    target.display_name(),
                    prof.bpm,
                    prof.scale.name().to_uppercase()
                ))
                .font(FontId::monospace(10.5))
                .strong()
                .color(SODIUM_AMBER),
            );
            ui.label(
                RichText::new(format!("HOSTILES: {}", target.intel_enemies()))
                    .font(FontId::monospace(9.5))
                    .color(TEXT_LIGHT),
            );
            ui.label(
                RichText::new(format!("REWARD: {}", target.intel_reward()))
                    .font(FontId::monospace(9.5))
                    .color(NEON_CYAN),
            );

            // Non-blocking acoustic readiness warnings for Stages 3+ (Gate >= 32) and 5+ (Cutoff >= 600 Hz or Noise)
            let stage_num = target.stage_number().unwrap_or(9);
            let mut has_gate_breaker = false;
            let mut has_hipass_answer = false;
            for cart in data.active_slots {
                let stats = CompiledPatchStats::compile_act1(cart);
                let roll = cart.sequencer.effective_piano_roll(cart.slot_type);
                let has_accent = roll.steps.iter().any(|s| s.degree.is_some() && s.accent);
                let gate_cap = stats.threshold_power * if has_accent { 1.85 } else { 1.0 };
                if gate_cap >= 32.0 {
                    has_gate_breaker = true;
                }
                if stats.cutoff_hz >= 600.0 || matches!(stats.primary_waveform, Waveform::Noise) {
                    has_hipass_answer = true;
                }
            }
            if stage_num >= 3 && !has_gate_breaker {
                ui.label(
                    RichText::new(
                        "! READINESS TIP: No slot hits >= 32 Gate Power (with Accent). Raise Attack ms or add Accent in Tab 2 for Noise-Gate Turrets.",
                    )
                    .font(FontId::monospace(9.0))
                    .color(SODIUM_AMBER),
                );
            }
            if stage_num >= 5 && !has_hipass_answer {
                ui.label(
                    RichText::new(
                        "! READINESS TIP: No slot has Cutoff >= 600 Hz or Noise! Hi-Pass Drones will deflect all low-passed shots.",
                    )
                    .font(FontId::monospace(9.0))
                    .color(ACID_MAGENTA),
                );
            }

            ui.add_space(6.0);

            let cta_lbl = if let Some(n) = target.stage_number() {
                format!("LOCK SET & LAUNCH STAGE {n}")
            } else {
                "LOCK SET & LAUNCH B-SIDE 142".to_string()
            };
            if ui
                .add(
                    Button::new(
                        RichText::new(cta_lbl)
                            .font(FontId::monospace(13.0))
                            .strong()
                            .color(BG_INK),
                    )
                    .fill(NEON_CYAN)
                    .min_size(EguiVec2::new(520.0, 32.0)),
                )
                .clicked()
            {
                actions.push(UiAction::LaunchStage(target));
            }
        });
}

fn draw_top_left_zone_clock(ctx: &Context, state: &UiState, data: &UiFrameData<'_>) {
    let snap = data.snapshot;
    let profile = snap.zone.audio_profile();
    let step_64 = snap.beat_modifiers.current_step_64 as usize;
    let bar = (step_64 / 16) + 1;
    let step_in_bar = (step_64 % 16) + 1;
    let tier = snap.beat_modifiers.groove_tier;
    let tier_col = match tier {
        BeatGrooveTier::DeadAir => SODIUM_AMBER,
        BeatGrooveTier::LockedGroove => NEON_CYAN,
        BeatGrooveTier::ClippingMix => ACID_MAGENTA,
    };

    Area::new(Id::unique("hud_top_left"))
        .fade_in(false)
        .anchor(Align2::LEFT_TOP, EguiVec2::new(12.0, 10.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(snap.zone.display_name())
                            .font(FontId::monospace(13.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    if snap.total_waves > 0 {
                        ui.label(
                            RichText::new(format!("WAVE {}/{}", snap.wave_index, snap.total_waves))
                                .font(FontId::monospace(11.5))
                                .strong()
                                .color(SODIUM_AMBER),
                        );
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{:.0} BPM | {}",
                            snap.clock.bpm,
                            profile.scale.name().to_uppercase()
                        ))
                        .font(FontId::monospace(10.5))
                        .color(TEXT_LIGHT),
                    );
                    ui.add_space(6.0);
                    // 4 beat LEDs
                    let (rect, _) =
                        ui.allocate_exact_size(EguiVec2::new(56.0, 12.0), Sense::hover());
                    let painter = ui.painter();
                    for b in 0..4u8 {
                        let cx = rect.left() + 7.0 + (b as f32) * 14.0;
                        let cy = rect.center().y;
                        let active = snap.clock.beat_in_bar == b;
                        let radius = if active {
                            4.0 + snap.clock.beat_pulse * 1.8
                        } else {
                            3.0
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

                // 4-Bar Beat progress + groove tier + live drum trigger LEDs
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("BAR {bar}/4 · S{step_in_bar:02}"))
                            .font(FontId::monospace(9.5))
                            .color(TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new(tier.label())
                            .font(FontId::monospace(9.5))
                            .strong()
                            .color(tier_col),
                    );
                    for inst in [
                        DrumInstrument::Kick,
                        DrumInstrument::Snare,
                        DrumInstrument::ClosedHat,
                        DrumInstrument::OpenHat,
                    ] {
                        let lit = snap.beat_modifiers.last_fired_drums[inst.index()];
                        let [r, g, b, _] = VisualPalette::parse_hex_rgba(inst.color_hex());
                        let col = if lit {
                            Color32::from_rgb(r, g, b)
                        } else {
                            Color32::from_rgb(36, 42, 58)
                        };
                        ui.label(
                            RichText::new(inst.short_label())
                                .font(FontId::monospace(8.5))
                                .color(col),
                        );
                    }
                });

                if snap.clock.is_half_time {
                    ui.label(
                        RichText::new(format!(
                            "HALF-TIME DROP OVERLOAD: {:.1}s",
                            snap.clock.half_time_remaining
                        ))
                        .font(FontId::monospace(10.5))
                        .strong()
                        .color(ACID_MAGENTA),
                    );
                }

                if state.settings.show_perf_hud {
                    ui.label(
                        RichText::new(format!(
                            "FPS {:.0} ({:.2} ms)",
                            state.fps, state.frame_time_ms
                        ))
                        .font(FontId::monospace(9.5))
                        .color(SODIUM_AMBER),
                    );
                }
            });
        });
}

fn draw_boss_bar(ctx: &Context, data: &UiFrameData<'_>) {
    let boss = data.snapshot.enemies.iter().find(|e| {
        matches!(
            e.kind,
            EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss
        )
    });
    let Some(boss) = boss else {
        return;
    };

    let (title, status_default) = match boss.kind {
        EnemyKind::RadiatorWardenMidBoss => ("THE RADIATOR WARDEN", "BOILER OVERPRESSURE"),
        _ => ("THE EVICTION TRANSFORMER", "50 HZ LOCK"),
    };
    let phase_label = match boss.boss_phase {
        1 => "PHASE I",
        2 => "PHASE II",
        _ => "PHASE III — OVERDRIVE",
    };

    Area::new(Id::unique("hud_boss_bar"))
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, EguiVec2::new(0.0, 10.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(ACID_MAGENTA).show(ui, |ui| {
                ui.set_width(420.0);
                ui.set_max_width(420.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{title} — {phase_label}"))
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(ACID_MAGENTA),
                    );
                    ui.separator();
                    let status = if boss.staggered {
                        "STAGGERED!"
                    } else if boss.shield > 0.0 {
                        "SHIELDED — SHATTER CAPACITOR TOWERS!"
                    } else if !boss.gate_breached && boss.gate_threshold > 0.0 {
                        "GATE LOCKED (32)"
                    } else {
                        status_default
                    };
                    let status_col = if boss.staggered {
                        NEON_CYAN
                    } else if boss.shield > 0.0 || (!boss.gate_breached && boss.gate_threshold > 0.0) {
                        ACID_MAGENTA
                    } else {
                        SODIUM_AMBER
                    };
                    ui.label(
                        RichText::new(status)
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(status_col),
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
        .anchor(Align2::LEFT_BOTTOM, EguiVec2::new(12.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(236.0);

                let hp_frac = (p.hp / p.max_hp.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    228.0,
                    13.0,
                    hp_frac,
                    NEON_CYAN,
                    &format!("SIGNAL HP  {:.0}/{:.0}", p.hp, p.max_hp),
                );
                ui.add_space(4.0);

                let heat_frac = (p.voice_heat / 100.0).clamp(0.0, 1.0);
                let heat_col = if p.overheated || heat_frac > 0.85 {
                    ACID_MAGENTA
                } else {
                    SODIUM_AMBER
                };
                draw_meter_bar(
                    ui,
                    228.0,
                    11.0,
                    heat_frac,
                    heat_col,
                    &format!("VOICE HEAT  {:.0}%", p.voice_heat),
                );
                if p.overheated || p.voice_heat >= 85.0 {
                    ui.label(
                        RichText::new("OVERHEAT! PARRY [E] TO VENT")
                            .font(FontId::monospace(9.5))
                            .strong()
                            .color(ACID_MAGENTA),
                    );
                }
                ui.add_space(4.0);

                let poly_frac = (p.polyphony_used / p.polyphony_budget.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    228.0,
                    9.0,
                    poly_frac,
                    Color32::from_rgb(112, 165, 255),
                    &format!("POLYPHONY  {:.1}/{:.0}", p.polyphony_used, p.polyphony_budget),
                );
                ui.add_space(4.0);

                let res_frac = (p.crowd_resonance / 100.0).clamp(0.0, 1.0);
                let res_col = if p.crowd_resonance >= 100.0 {
                    NEON_CYAN
                } else {
                    ACID_MAGENTA
                };
                draw_meter_bar(
                    ui,
                    228.0,
                    11.0,
                    res_frac,
                    res_col,
                    &format!("RESONANCE  {:.0}%", p.crowd_resonance),
                );
                if p.crowd_resonance >= 100.0 {
                    ui.label(
                        RichText::new("HALF-TIME DROP READY [R]")
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                }
                ui.horizontal(|ui| {
                    if p.harmonic_lock_active {
                        ui.label(
                            RichText::new("HARMONIC LOCK +40%")
                                .font(FontId::monospace(9.5))
                                .strong()
                                .color(NEON_CYAN),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("SHARDS: {}", data.snapshot.signal_shards))
                                .font(FontId::monospace(9.5))
                                .strong()
                                .color(SODIUM_AMBER),
                        );
                    });
                });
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
    let in_studio = snap.zone == Act1ZoneId::NeukoellnWgStudio;

    Area::new(Id::unique("hud_bottom_center"))
        .fade_in(false)
        .anchor(Align2::CENTER_BOTTOM, EguiVec2::new(0.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(552.0);
                ui.set_max_width(552.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "PORTABLE RACK // BANK {}/3 [TAB]",
                            snap.player.active_bank + 1
                        ))
                        .font(FontId::monospace(10.0))
                        .color(SODIUM_AMBER),
                    );
                    ui.separator();
                    if in_studio {
                        let lbl = if state.workbench_open {
                            "[B] CLOSE STUDIO CONSOLE"
                        } else {
                            "[B] OPEN STUDIO CONSOLE"
                        };
                        if ui
                            .small_button(RichText::new(lbl).font(FontId::monospace(10.0)).color(NEON_CYAN))
                            .clicked()
                        {
                            actions.push(UiAction::ToggleStudioConsole);
                        }
                    } else {
                        ui.label(
                            RichText::new("RIG LOCKED — TUNE IN STUDIO")
                                .font(FontId::monospace(10.0))
                                .strong()
                                .color(ACID_MAGENTA),
                        );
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
                        let is_selected = in_studio && state.workbench_open && state.selected_slot == i;
                        let border = if is_selected { NEON_CYAN } else { stroke_c };

                        let resp = Frame::new()
                            .fill(BG_SLATE)
                            .stroke(Stroke::new(if is_selected { 2.0 } else { 1.0 }, border))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(116.0);
                                    ui.set_max_width(116.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(slot_short[i])
                                                .font(FontId::monospace(10.0))
                                                .strong()
                                                .color(stroke_c),
                                        );
                                        ui.label(
                                            RichText::new(key_tags[i])
                                                .font(FontId::monospace(8.5))
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&hud_slot.patch_name)
                                                .font(FontId::monospace(8.5))
                                                .color(TEXT_LIGHT),
                                        )
                                        .truncate(),
                                    );
                                    let roll = patch.sequencer.effective_piano_roll(patch.slot_type);
                                    let active_notes = roll.steps.iter().filter(|s| s.degree.is_some()).count();
                                    ui.label(
                                        RichText::new(format!(
                                            "{} NOTES · S{}/16",
                                            active_notes,
                                            hud_slot.current_step + 1
                                        ))
                                        .font(FontId::monospace(8.5))
                                        .color(SODIUM_AMBER),
                                    );
                                    let vu = tel.slot_envelopes[i].clamp(0.0, 1.0);
                                    draw_meter_bar(ui, 114.0, 4.0, vu, stroke_c, "");
                                });
                            })
                            .response;

                        if in_studio && resp.interact(Sense::click()).clicked() {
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
        .anchor(Align2::RIGHT_BOTTOM, EguiVec2::new(-12.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(256.0);
                ui.set_max_width(256.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SIGNAL SCOPE")
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("RMS {:.2}", tel.rms_level))
                            .font(FontId::monospace(9.5))
                            .color(TEXT_MUTED),
                    );
                });

                let (scope_rect, _) =
                    ui.allocate_exact_size(EguiVec2::new(240.0, 36.0), Sense::hover());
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
                    painter.line(pts, PathStroke::new(1.5, NEON_CYAN));
                }

                ui.add_space(4.0);
                let (fft_rect, _) =
                    ui.allocate_exact_size(EguiVec2::new(240.0, 22.0), Sense::hover());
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

                // Contextual prompts
                let mut prompt: Option<(&str, Color32)> = None;
                if let Some(wb_pos) = snap.workbench_pos {
                    if snap.player.pos.distance(wb_pos) <= 2.2 {
                        prompt = Some(("[B] / [F] STUDIO CONSOLE", NEON_CYAN));
                    }
                }
                if prompt.is_none() {
                    if let Some(notice_pos) = snap.eviction_notice_pos {
                        if snap.player.pos.distance(notice_pos) <= 2.2 {
                            prompt = Some(("[F] READ EVICTION NOTICE", SODIUM_AMBER));
                        }
                    }
                }
                if prompt.is_none() && snap.portal_open {
                    if let Some(portal_pos) = snap.portal_pos {
                        if snap.player.pos.distance(portal_pos) <= 2.5 {
                            prompt = Some(("STEP INTO PORTAL -> NEXT STAGE", NEON_CYAN));
                        } else {
                            prompt = Some(("PORTAL OPEN — FOLLOW CYAN BEACON", NEON_CYAN));
                        }
                    }
                }
                if let Some((msg, col)) = prompt {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(msg)
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(col),
                    );
                }

                // Narrative dialogue card with stylized vector Aoi expression portrait badge
                if !snap.narrative_text.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        draw_aoi_portrait_badge(
                            ui,
                            snap.player.expression,
                            snap.player.palette,
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(snap.narrative_speaker)
                                    .font(FontId::monospace(9.5))
                                    .strong()
                                    .color(SODIUM_AMBER),
                            );
                            ui.label(
                                RichText::new(snap.narrative_text)
                                    .size(10.5)
                                    .color(TEXT_LIGHT),
                            );
                        });
                    });
                }
            });
        });
}

fn draw_aoi_portrait_badge(ui: &mut Ui, expr: AoiExpression, palette: AoiPaletteId) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(36.0, 36.0), Sense::hover());
    let painter = ui.painter();
    let [ar, ag, ab, _] = VisualPalette::parse_hex_rgba(palette.accent_hex());
    let accent = Color32::from_rgb(ar, ag, ab);

    painter.rect_filled(rect, CornerRadius::same(2), BG_INK);
    painter.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.2, accent), StrokeKind::Inside);

    let c = rect.center();
    // Hair bob silhouette (#241E42)
    let hair = Color32::from_rgb(36, 30, 66);
    painter.circle_filled(Pos2::new(c.x, c.y - 2.0), 12.0, hair);
    // Face (#F2D7C6)
    let skin = Color32::from_rgb(242, 215, 198);
    painter.circle_filled(Pos2::new(c.x, c.y + 1.0), 8.0, skin);
    // Bangs
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(c.x - 9.0, c.y - 11.0), Pos2::new(c.x + 9.0, c.y - 3.0)),
        CornerRadius::same(2),
        hair,
    );

    // Visor / Eyes reflecting AoiExpression
    match expr {
        AoiExpression::Focused => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y - 0.5), Pos2::new(c.x - 1.5, c.y - 0.5)],
                Stroke::new(2.0, accent),
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.5, c.y - 0.5), Pos2::new(c.x + 5.5, c.y - 0.5)],
                Stroke::new(2.0, accent),
            );
            painter.line_segment(
                [Pos2::new(c.x - 2.5, c.y + 4.5), Pos2::new(c.x + 2.5, c.y + 4.5)],
                Stroke::new(1.2, BG_INK),
            );
        }
        AoiExpression::Ecstatic => {
            painter.circle_filled(Pos2::new(c.x - 3.5, c.y - 0.5), 2.0, accent);
            painter.circle_filled(Pos2::new(c.x + 3.5, c.y - 0.5), 2.0, accent);
            painter.line(
                vec![
                    Pos2::new(c.x - 3.5, c.y + 3.5),
                    Pos2::new(c.x, c.y + 5.8),
                    Pos2::new(c.x + 3.5, c.y + 3.5),
                ],
                PathStroke::new(1.5, ACID_MAGENTA),
            );
        }
        AoiExpression::Determined => {
            painter.line_segment(
                [Pos2::new(c.x - 6.0, c.y - 2.0), Pos2::new(c.x - 1.5, c.y)],
                Stroke::new(2.0, accent),
            );
            painter.line_segment(
                [Pos2::new(c.x + 6.0, c.y - 2.0), Pos2::new(c.x + 1.5, c.y)],
                Stroke::new(2.0, accent),
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.0, c.y + 4.5), Pos2::new(c.x + 3.0, c.y + 4.0)],
                Stroke::new(1.4, BG_INK),
            );
        }
        AoiExpression::Exhausted => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y), Pos2::new(c.x - 1.5, c.y + 0.8)],
                Stroke::new(1.8, ACID_MAGENTA),
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.5, c.y + 0.8), Pos2::new(c.x + 5.5, c.y)],
                Stroke::new(1.8, ACID_MAGENTA),
            );
            painter.circle_filled(Pos2::new(c.x + 6.5, c.y - 4.0), 1.6, SODIUM_AMBER);
        }
        AoiExpression::Surprised => {
            painter.circle_filled(Pos2::new(c.x - 3.5, c.y - 0.5), 2.2, SODIUM_AMBER);
            painter.circle_filled(Pos2::new(c.x + 3.5, c.y - 0.5), 2.2, SODIUM_AMBER);
            painter.circle_stroke(Pos2::new(c.x, c.y + 4.5), 2.0, Stroke::new(1.3, BG_INK));
        }
    }
}

fn draw_player_down_banner(ctx: &Context, state: &mut UiState) {
    Area::new(Id::unique("player_down_banner"))
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, EguiVec2::new(0.0, 58.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            cyber_panel_frame(ACID_MAGENTA).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SIGNAL CLIPPED — RECOVERED IN NEUKÖLLN WG STUDIO. RE-TUNE YOUR RIG!")
                            .font(FontId::monospace(11.5))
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

fn draw_stage_clear_screen(
    ctx: &Context,
    state: &UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let Some(summary) = &data.snapshot.stage_clear else {
        return;
    };
    let r_col = rank_color(summary.rank);

    Area::new(Id::unique("stage_clear_rank_card"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 244))
                .stroke(Stroke::new(2.0, r_col))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.set_width(540.0);
                    ui.set_max_width(540.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("STAGE CLEAR // PERFORMANCE RANK")
                                .font(FontId::monospace(11.5))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new(summary.zone.display_name())
                                .font(FontId::monospace(18.0))
                                .strong()
                                .color(TEXT_LIGHT),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(summary.rank.label())
                                .font(FontId::monospace(68.0))
                                .strong()
                                .color(r_col),
                        );
                    });

                    ui.add_space(6.0);
                    Frame::new()
                        .fill(BG_SLATE)
                        .stroke(Stroke::new(1.0, PANEL_BORDER))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            egui::Grid::new("rank_stats_grid")
                                .num_columns(2)
                                .spacing([32.0, 4.0])
                                .show(ui, |ui| {
                                    let rows = [
                                        ("CLEAR TIME", format!("{:.1} s", summary.clear_time_secs)),
                                        ("ON-BEAT ACCURACY", format!("{:.1}%", summary.beat_accuracy_pct)),
                                        ("PARRIES LANDED", format!("{}", summary.parries)),
                                        ("DAMAGE TAKEN", format!("{:.0} HP", summary.damage_taken)),
                                        ("SIGNAL SHARDS EARNED", format!("+{}", summary.shards_earned)),
                                        ("TOTAL SHARDS", format!("{}", state.save_profile.signal_shards)),
                                    ];
                                    for (k, v) in rows {
                                        ui.label(RichText::new(k).font(FontId::monospace(11.0)).color(TEXT_MUTED));
                                        ui.label(RichText::new(v).font(FontId::monospace(11.5)).strong().color(TEXT_LIGHT));
                                        ui.end_row();
                                    }
                                });
                        });

                    if !summary.unlock_announcements.is_empty() {
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(0, 245, 212, 22))
                            .stroke(Stroke::new(1.2, NEON_CYAN))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("NEW STUDIO UNLOCKS")
                                        .font(FontId::monospace(10.5))
                                        .strong()
                                        .color(NEON_CYAN),
                                );
                                for line in &summary.unlock_announcements {
                                    ui.label(
                                        RichText::new(format!(">> {line}"))
                                            .font(FontId::monospace(11.5))
                                            .strong()
                                            .color(SODIUM_AMBER),
                                    );
                                }
                            });
                    }

                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let is_act1_boss = summary.zone == Act1ZoneId::Stage8SubstationBoss;
                        let next_lbl = if is_act1_boss {
                            "ACT I DAWN ROOFTOP EPILOGUE"
                        } else if summary.zone.next_stage().is_some() {
                            "RETURN TO STUDIO (NEXT STAGE)"
                        } else {
                            "RETURN TO STUDIO"
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(next_lbl)
                                        .font(FontId::monospace(11.5))
                                        .strong()
                                        .color(BG_INK),
                                )
                                .fill(NEON_CYAN)
                                .min_size(EguiVec2::new(246.0, 34.0)),
                            )
                            .clicked()
                        {
                            if is_act1_boss {
                                actions.push(UiAction::ShowAct1Victory);
                            } else {
                                actions.push(UiAction::ReturnToStudio);
                            }
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new("RETRY STAGE")
                                        .font(FontId::monospace(11.0))
                                        .color(SODIUM_AMBER),
                                )
                                .fill(BG_SLATE)
                                .min_size(EguiVec2::new(124.0, 34.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::RestartCurrentStage);
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new("MAIN MENU")
                                        .font(FontId::monospace(11.0))
                                        .color(TEXT_LIGHT),
                                )
                                .fill(BG_INK)
                                .stroke(Stroke::new(1.0, PANEL_BORDER))
                                .min_size(EguiVec2::new(112.0, 34.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ReturnToMainMenu);
                        }
                    });
                });
        });
}

fn draw_act1_victory_screen(ctx: &Context, data: &UiFrameData<'_>, actions: &mut Vec<UiAction>) {
    Area::new(Id::unique("act1_victory_overlay"))
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 240))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.set_max_width(540.0);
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
                                .size(13.5)
                                .color(TEXT_LIGHT),
                        );
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("RETURN TO STUDIO")
                                            .font(FontId::monospace(12.5))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(NEON_CYAN)
                                    .min_size(EguiVec2::new(200.0, 34.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ReturnToStudio);
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("MAIN MENU")
                                            .font(FontId::monospace(12.5))
                                            .color(TEXT_LIGHT),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(150.0, 34.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ReturnToMainMenu);
                            }
                        });
                    });
                });
        });
}

fn rank_color(rank: StageRank) -> Color32 {
    match rank {
        StageRank::S => NEON_CYAN,
        StageRank::A => SODIUM_AMBER,
        StageRank::B => TEXT_LIGHT,
        StageRank::C => TEXT_MUTED,
    }
}

fn draw_meter_bar(
    ui: &mut Ui,
    width: f32,
    height: f32,
    frac: f32,
    color: Color32,
    label: &str,
) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(width, height), Sense::hover());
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
