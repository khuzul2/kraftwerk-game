//! Vector-styled Berlin dark-cyber `egui 0.38` Full Game Shell, Studio Console,
//! Hardware Rotary Knobs, 4-Bar Drum Machine, Dark-Scale Piano Roll, Settings Modal,
//! Pause Menu, and S/A/B/C Rank Cards.

use egui::epaint::PathStroke;
use egui::{
    Align2, Area, Button, Color32, Context, CornerRadius, FontId, Frame, Id, Key, Margin, Order,
    Pos2, Rect, RichText, Sense, Slider, Stroke, StrokeKind, Ui, Vec2 as EguiVec2,
};
use engine_core::{RenderSnapshot, SpectralMixState, UpgradeKind};
use game_data::{
    Act1ZoneId, ActInfo, AoiExpression, AoiPaletteId, BeatGrooveTier, BeatPattern, ChannelId,
    DarkScale, Difficulty, DrumInstrument, EnemyKind, GameSettings, PatchCartridge, RainDensity,
    SaveProfile, StageRank, VisualPalette,
};
use synth_dsp::{AudioBackendMode, AudioTelemetry};
use vector_render::StudioHotspotId;

use crate::daw_ui::{draw_studio_daw, pretty_patch_name, DawUiState};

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

/// User-initiated actions emitted by the `egui` overlay for `app.rs` to apply.
#[derive(Debug, Clone)]
pub enum UiAction {
    ContinueCampaign,
    NewGame,
    LaunchStage(Act1ZoneId),
    EnterAnechoicChamber,
    ReturnToStudio,
    ReturnToMainMenu,
    ResumeGame,
    RestartCurrentStage,
    ShowAct1Victory,
    QuitApp,
    ToggleStudioConsole,
    ToggleChannel(usize),
    SelectSlot(usize),
    ApplyPatch(usize, Box<PatchCartridge>),
    SetBeatPattern(Box<BeatPattern>),
    SetStudioPreview(bool, usize),
    SetStudioAuditionStage(Act1ZoneId),
    AuditionDrum(DrumInstrument),
    AuditionSynthNote { slot: usize, midi_note: u8 },
    FireSoundcheckSlot(usize),
    SetSoundcheckMode(game_data::SoundcheckMode),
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
    pub stage_select_open: bool,
    pub workbench_open: bool,
    pub studio_corkboard_open: bool,
    pub studio_spectrum_monitor_open: bool,
    pub hovered_studio_hotspot: Option<StudioHotspotId>,
    pub hovered_studio_rect: Option<[f32; 4]>,
    pub selected_studio_hotspot: Option<StudioHotspotId>,
    pub selected_slot: usize,
    pub selected_upcoming_stage: Act1ZoneId,
    pub daw: DawUiState,
    pub settings: GameSettings,
    pub save_profile: SaveProfile,
    pub has_existing_save: bool,
    pub confirm_new_game: bool,
    pub audio_mode: AudioBackendMode,
    pub import_base64_input: String,
    pub status_message: Option<(String, bool)>,
    pub show_player_down_banner: bool,
    pub text_edit_focused: bool,
    pub dialogue_key: (String, String),
    pub dialogue_timer_secs: f32,
    pub dialogue_dismissed: bool,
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
            stage_select_open: false,
            workbench_open: false,
            studio_corkboard_open: false,
            studio_spectrum_monitor_open: false,
            hovered_studio_hotspot: None,
            hovered_studio_rect: None,
            selected_studio_hotspot: None,
            selected_slot: 1,
            selected_upcoming_stage: upcoming,
            daw: DawUiState::default(),
            settings,
            save_profile,
            has_existing_save,
            confirm_new_game: false,
            audio_mode,
            import_base64_input: String::new(),
            status_message: None,
            show_player_down_banner: false,
            text_edit_focused: false,
            dialogue_key: (String::new(), String::new()),
            dialogue_timer_secs: 0.0,
            dialogue_dismissed: false,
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

    /// Tracks active dialogue beats and advances the 6.0-second auto-fade timer.
    pub fn advance_dialogue_timer(&mut self, speaker: &str, text: &str, dt_secs: f32) {
        if self.dialogue_key.0 != speaker || self.dialogue_key.1 != text {
            self.dialogue_key = (speaker.to_string(), text.to_string());
            self.dialogue_timer_secs = 0.0;
            self.dialogue_dismissed = false;
        } else if !text.is_empty() && !self.dialogue_dismissed {
            self.dialogue_timer_secs = (self.dialogue_timer_secs + dt_secs.max(0.0)).min(10.0);
        }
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
    pub inventory: &'a [PatchCartridge],
    pub active_scale: DarkScale,
    pub root_midi: u8,
    pub midi_port_name: Option<&'a str>,
    pub audio_backend_name: &'a str,
}

/// Builds the full KRAFTWERK game shell, HUD, Studio DAW, Settings Modal, Pause Menu, and Rank Cards.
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

    let in_studio_hub = data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio;
    let anechoic_daw_open =
        data.snapshot.zone == Act1ZoneId::AnechoicChamber && state.workbench_open;

    if in_studio_hub || anechoic_daw_open {
        // Fixed 2D Illustrated Studio Hub / Anechoic Hot-Edit DAW owns the studio header + popovers + slide-up DAW
        draw_studio_daw(ctx, state, data, &mut actions);
        if state.show_player_down_banner && in_studio_hub {
            draw_player_down_banner(ctx, state, 46.0);
        }
    } else {
        draw_top_left_zone_clock(ctx, state, data);
        draw_boss_bar(ctx, data);
        if data.snapshot.zone == Act1ZoneId::AnechoicChamber {
            draw_anechoic_top_right_bar(ctx, &mut actions);
        }
        draw_bottom_left_vitals(ctx, state, data);
        draw_bottom_center_rack(ctx, state, data, &mut actions);
        draw_bottom_right_telemetry_and_prompts(ctx, state, data);

        if state.show_player_down_banner && data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio {
            draw_player_down_banner(ctx, state, 58.0);
        }
    }

    // Prevent HUD/Studio buttons from stealing keyboard focus (e.g. Space Dash / DAW Play) unless text edit is active.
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
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 240))
                .stroke(Stroke::new(2.0, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    let width = 1040.0;
                    ui.set_width(width);
                    ui.set_max_width(width);
                    let has_save_to_overwrite = state.has_existing_save
                        || state.save_profile.highest_unlocked_stage > 1
                        || !state.save_profile.cleared_stages.is_empty();

                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("5-ACT BERLIN SYNTH CAMPAIGN // ACT I PLAYABLE")
                                .font(FontId::monospace(10.5))
                                .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new("K R A F T W E R K")
                                .font(FontId::monospace(34.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.label(
                            RichText::new("2.5D PROCEDURAL VECTOR SYNTH ACTION-RPG")
                                .font(FontId::monospace(10.5))
                                .color(ACID_MAGENTA),
                        );
                        ui.add_space(6.0);

                        // Live animated oscilloscope pulse bar
                        draw_menu_oscilloscope_bar(
                            ui,
                            width - 24.0,
                            26.0,
                            data.telemetry,
                            state.anim_time_secs,
                        );
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let mut row_w = 152.0 + 114.0 + 92.0 + 8.0 * 2.0;
                            if has_save_to_overwrite {
                                row_w += 270.0 + 8.0;
                            }
                            let new_btn_w = if state.confirm_new_game { 260.0 } else { 192.0 };
                            row_w += new_btn_w + 8.0;
                            ui.add_space(((width - row_w) * 0.5).max(0.0));

                            if has_save_to_overwrite {
                                let cont_lbl = format!(
                                    "▶ CONTINUE (ACT I · STAGE {})",
                                    state.save_profile.highest_unlocked_stage.clamp(1, 8)
                                );
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(cont_lbl)
                                                .font(FontId::monospace(12.0))
                                                .strong()
                                                .color(BG_INK),
                                        )
                                        .fill(NEON_CYAN)
                                        .min_size(EguiVec2::new(270.0, 32.0)),
                                    )
                                    .clicked()
                                {
                                    state.confirm_new_game = false;
                                    actions.push(UiAction::ContinueCampaign);
                                }
                            }

                            let (new_lbl, new_fill, new_stroke, new_txt_col) =
                                if state.confirm_new_game {
                                    (
                                        "CONFIRM NEW GAME? (RESET)",
                                        ACID_MAGENTA,
                                        ACID_MAGENTA,
                                        Color32::WHITE,
                                    )
                                } else if has_save_to_overwrite {
                                    (
                                        "NEW RUN (RESET)",
                                        BG_SLATE,
                                        NEON_CYAN,
                                        TEXT_LIGHT,
                                    )
                                } else {
                                    ("NEW RUN (RESET)", NEON_CYAN, NEON_CYAN, BG_INK)
                                };
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(new_lbl)
                                            .font(FontId::monospace(11.0))
                                            .strong()
                                            .color(new_txt_col),
                                    )
                                    .fill(new_fill)
                                    .stroke(Stroke::new(1.2, new_stroke))
                                    .min_size(EguiVec2::new(new_btn_w, 32.0)),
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

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(if state.stage_select_open {
                                            "▲ HIDE STAGES"
                                        } else {
                                            "▼ STAGES 1–8"
                                        })
                                        .font(FontId::monospace(11.0))
                                        .color(SODIUM_AMBER),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(152.0, 32.0)),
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
                                            .font(FontId::monospace(11.0))
                                            .color(TEXT_LIGHT),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(114.0, 32.0)),
                                )
                                .clicked()
                            {
                                state.confirm_new_game = false;
                                state.settings_open = true;
                            }

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("QUIT")
                                            .font(FontId::monospace(11.0))
                                            .color(TEXT_MUTED),
                                    )
                                    .fill(BG_INK)
                                    .stroke(Stroke::new(1.0, PANEL_BORDER))
                                    .min_size(EguiVec2::new(92.0, 32.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::QuitApp);
                            }
                        });
                    });

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    draw_five_act_campaign_rail(
                        ui,
                        &state.save_profile,
                        has_save_to_overwrite,
                        actions,
                    );

                    if state.stage_select_open {
                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        draw_stage_select_grid(ui, &state.save_profile, actions);
                    }

                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Audio: {}  •  MIDI: {}  •  ◆ {} Shards",
                                data.audio_backend_name,
                                data.midi_port_name.unwrap_or("None"),
                                state.save_profile.signal_shards
                            ))
                            .font(FontId::monospace(9.5))
                            .color(TEXT_MUTED),
                        );
                    });
                });
        });
}

fn draw_five_act_campaign_rail(
    ui: &mut Ui,
    save: &SaveProfile,
    has_save: bool,
    actions: &mut Vec<UiAction>,
) {
    ui.label(
        RichText::new("BERLIN 5-ACT RELEASE RAIL")
            .font(FontId::monospace(10.0))
            .strong()
            .color(SODIUM_AMBER),
    );
    ui.add_space(4.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for act in ActInfo::ALL {
            let act_num = act.id.number();
            let act_unlocked = save.is_act_unlocked(act_num);
            let is_playable = act.is_playable;
            let border = if is_playable {
                NEON_CYAN
            } else if act_unlocked {
                SODIUM_AMBER
            } else {
                PANEL_BORDER
            };
            let bg = if is_playable {
                Color32::from_rgb(16, 28, 42)
            } else {
                BG_INK
            };

            Frame::new()
                .fill(bg)
                .stroke(Stroke::new(if is_playable { 1.6 } else { 1.0 }, border))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(9, 8))
                .show(ui, |ui| {
                    ui.set_width(180.0);
                    ui.set_min_height(152.0);
                    ui.vertical(|ui| {
                        if is_playable {
                            ui.label(
                                RichText::new(format!(
                                    "ACT I · PLAYABLE · STAGE {}/8",
                                    save.highest_unlocked_stage.clamp(1, 8)
                                ))
                                .font(FontId::monospace(8.5))
                                .strong()
                                .color(NEON_CYAN),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("ACT {act_num}"))
                                        .font(FontId::monospace(11.0))
                                        .strong()
                                        .color(SODIUM_AMBER),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let status_tag = if act_unlocked { "UNLOCKED" } else { "LOCKED" };
                                    ui.label(
                                        RichText::new(status_tag)
                                            .font(FontId::monospace(8.5))
                                            .strong()
                                            .color(if act_unlocked { SODIUM_AMBER } else { TEXT_MUTED }),
                                    );
                                });
                            });
                        }

                        ui.label(
                            RichText::new(act.title)
                                .font(FontId::monospace(10.5))
                                .strong()
                                .color(if is_playable { TEXT_LIGHT } else { TEXT_MUTED }),
                        );
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(if is_playable {
                                "NEUKÖLLN WG STUDIO · HIRAJOSHI → PHRYGIAN · 124–138 BPM"
                            } else {
                                act.studio_name
                            })
                            .font(FontId::monospace(8.5))
                            .color(if is_playable { TEXT_LIGHT } else { TEXT_MUTED }),
                        );
                        if !is_playable {
                            ui.label(
                                RichText::new(format!("{} · {}", act.bpm_range, act.scale_summary))
                                    .font(FontId::monospace(8.0))
                                    .color(TEXT_MUTED),
                            );
                        }
                        ui.label(
                            RichText::new(format!("BOSS: {}", act.boss_name))
                                .font(FontId::monospace(8.0))
                                .color(if is_playable { ACID_MAGENTA } else { TEXT_MUTED }),
                        );
                        ui.label(
                            RichText::new(act.reserved_stem_teaser)
                                .font(FontId::monospace(8.0))
                                .color(if is_playable { SODIUM_AMBER } else { Color32::from_rgb(104, 114, 138) }),
                        );

                        ui.add_space(6.0);
                        if is_playable {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("▶ ENTER STUDIO")
                                            .font(FontId::monospace(10.0))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(NEON_CYAN)
                                    .min_size(EguiVec2::new(172.0, 24.0)),
                                )
                                .clicked()
                            {
                                if has_save {
                                    actions.push(UiAction::ContinueCampaign);
                                } else {
                                    actions.push(UiAction::NewGame);
                                }
                            }
                        } else {
                            let lock_lbl = if act_unlocked {
                                "[UNLOCKED] COMING SOON".to_string()
                            } else {
                                format!("[LOCKED] CLEAR ACT {}", act_num - 1)
                            };
                            Frame::new()
                                .fill(BG_SLATE)
                                .stroke(Stroke::new(0.8, PANEL_BORDER))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(5, 4))
                                .show(ui, |ui| {
                                    ui.set_width(166.0);
                                    ui.label(
                                        RichText::new(lock_lbl)
                                            .font(FontId::monospace(8.0))
                                            .color(if act_unlocked { NEON_CYAN } else { TEXT_MUTED }),
                                    );
                                });
                        }
                    });
                });
        }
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
    let has_live_audio = wf.iter().any(|s| s.abs() > 0.025);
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
                            RichText::new(data.snapshot.level_display_name.clone())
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

                        if data.snapshot.zone.is_combat_stage() || data.snapshot.is_custom_level {
                            let restart_lbl = if data.snapshot.is_custom_level {
                                "RESTART CUSTOM MAP"
                            } else {
                                "RESTART STAGE"
                            };
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(restart_lbl)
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
                            changed |= ui
                                .checkbox(
                                    &mut edited.auto_engage_bass_on_guard,
                                    "Auto-Engage Bass [2] on Bass Guard (RMB)",
                                )
                                .changed();
                        }
                        SettingsTab::ControlsMidi => {
                            ui.label(
                                RichText::new("2.5D SIDE-SCROLLING & SYNTH MIX BINDINGS")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(NEON_CYAN),
                            );
                            egui::Grid::new("settings_keybinds_grid")
                                .num_columns(2)
                                .spacing([16.0, 4.0])
                                .show(ui, |ui| {
                                    let rows = [
                                        ("A / D  |  Arrows", "Move Left / Right"),
                                        ("Space", "Jump  |  On-Beat Double Jump"),
                                        ("W / S  |  Up / Down", "Ladders / Ledge Vault (W) / Bass Slam (S)"),
                                        ("Shift", "Tempo Dash (Air-Refresh on Beat / Wall)"),
                                        ("Mouse Aim", "2.5D World-Plane Synth Targeting"),
                                        ("LMB / J", "Channel 1 — LEAD / ARP (Waveform Slash)"),
                                        ("RMB / K", "Channel 2 — BASS GUARD / Reflect / Slam"),
                                        ("Q  |  E", "Channel 3 — PAD CAST  |  Channel 4 — PERC PARRY"),
                                        ("1–8  (or Z/X/C/V)", "Live Channel Stem Toggles (1–4 Active)"),
                                        ("R  |  B  |  Esc", "Half-Time Drop  |  Hot-Edit DAW  |  Pause"),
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

fn draw_top_left_zone_clock(ctx: &Context, state: &UiState, data: &UiFrameData<'_>) {
    let snap = data.snapshot;

    Area::new(Id::unique("hud_top_left"))
        .fade_in(false)
        .anchor(Align2::LEFT_TOP, EguiVec2::new(12.0, 10.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                // Line 1: ANECHOIC SANDBOX · FREE TEST or <LEVEL_DISPLAY_NAME> · WAVE X/Y
                ui.horizontal(|ui| {
                    if snap.zone == Act1ZoneId::AnechoicChamber {
                        ui.label(
                            RichText::new("ANECHOIC SANDBOX · FREE TEST")
                                .font(FontId::monospace(12.0))
                                .strong()
                                .color(NEON_CYAN),
                        );
                    } else {
                        ui.label(
                            RichText::new(snap.level_display_name.clone())
                                .font(FontId::monospace(12.5))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        if snap.total_waves > 0 {
                            ui.label(
                                RichText::new(format!("· WAVE {}/{}", snap.wave_index, snap.total_waves))
                                    .font(FontId::monospace(11.5))
                                    .strong()
                                    .color(SODIUM_AMBER),
                            );
                        }
                    }
                });

                // Line 2: <BPM> BPM · <SCALE> + 4 glowing beat dots (+ optional FPS)
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{:.0} BPM · {}",
                            snap.clock.bpm,
                            data.active_scale.name().to_uppercase()
                        ))
                        .font(FontId::monospace(10.5))
                        .color(TEXT_LIGHT),
                    );
                    ui.add_space(6.0);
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
                    if state.settings.show_perf_hud {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{:.0} FPS", state.fps))
                                .font(FontId::monospace(9.5))
                                .color(SODIUM_AMBER),
                        );
                    }
                });

                if snap.clock.is_half_time {
                    ui.label(
                        RichText::new(format!(
                            "HALF-TIME DROP: {:.1}s",
                            snap.clock.half_time_remaining
                        ))
                        .font(FontId::monospace(10.0))
                        .strong()
                        .color(ACID_MAGENTA),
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
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 246))
                .stroke(Stroke::new(1.5, ACID_MAGENTA))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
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

fn draw_anechoic_top_right_bar(ctx: &Context, actions: &mut Vec<UiAction>) {
    Area::new(Id::unique("anechoic_top_right_bar"))
        .fade_in(false)
        .anchor(Align2::RIGHT_TOP, EguiVec2::new(-12.0, 10.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(NEON_CYAN).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui
                        .add(
                            Button::new(
                                RichText::new("B: HOT-EDIT DAW")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(BG_INK),
                            )
                            .fill(NEON_CYAN)
                            .min_size(EguiVec2::new(138.0, 24.0)),
                        )
                        .clicked()
                    {
                        actions.push(UiAction::ToggleStudioConsole);
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new("← RETURN TO STUDIO")
                                    .font(FontId::monospace(10.5))
                                    .strong()
                                    .color(BG_INK),
                            )
                            .fill(SODIUM_AMBER)
                            .min_size(EguiVec2::new(152.0, 24.0)),
                        )
                        .clicked()
                    {
                        actions.push(UiAction::ReturnToStudio);
                    }
                });
            });
        });
}

fn draw_bottom_left_vitals(ctx: &Context, state: &UiState, data: &UiFrameData<'_>) {
    let p = &data.snapshot.player;
    let bm = &data.snapshot.beat_modifiers;
    let spec = &data.snapshot.spectrum;
    let groove_col = match bm.groove_tier {
        BeatGrooveTier::DeadAir => SODIUM_AMBER,
        BeatGrooveTier::LockedGroove => NEON_CYAN,
        BeatGrooveTier::ClippingMix => ACID_MAGENTA,
    };

    Area::new(Id::unique("hud_bottom_left"))
        .fade_in(false)
        .anchor(Align2::LEFT_BOTTOM, EguiVec2::new(12.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(248.0);

                // Bar 1: SIGNAL HP
                let hp_frac = (p.hp / p.max_hp.max(1.0)).clamp(0.0, 1.0);
                draw_meter_bar(
                    ui,
                    240.0,
                    13.0,
                    hp_frac,
                    NEON_CYAN,
                    &format!("SIGNAL HP  {:.0}/{:.0}", p.hp, p.max_hp),
                );
                ui.add_space(3.0);

                // Bar 2: DROP RESONANCE [R]
                let res_frac = (p.crowd_resonance / 100.0).clamp(0.0, 1.0);
                let res_col = if p.crowd_resonance >= 100.0 {
                    NEON_CYAN
                } else {
                    ACID_MAGENTA
                };
                draw_meter_bar(
                    ui,
                    240.0,
                    12.0,
                    res_frac,
                    res_col,
                    &format!("DROP RESONANCE [R]  {:.0}%", p.crowd_resonance),
                );
                if p.crowd_resonance >= 100.0 {
                    ui.label(
                        RichText::new("HALF-TIME DROP READY [R]")
                            .font(FontId::monospace(9.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                }
                ui.add_space(3.0);

                // Slim HEAT strip (always labeled HEAT 0%..100%)
                let heat_frac = (p.voice_heat / 100.0).clamp(0.0, 1.0);
                let pulse = ((state.anim_time_secs * 8.0).sin() * 0.5 + 0.5) as f32;
                let heat_col = if p.overheated || p.voice_heat >= 85.0 {
                    let a = (170.0 + 85.0 * pulse) as u8;
                    Color32::from_rgba_unmultiplied(255, 42, 133, a)
                } else if p.voice_heat >= 65.0 {
                    let a = (165.0 + 90.0 * pulse) as u8;
                    Color32::from_rgba_unmultiplied(255, 158, 44, a)
                } else {
                    Color32::from_rgb(96, 114, 148)
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("HEAT")
                            .font(FontId::monospace(8.5))
                            .strong()
                            .color(if p.overheated {
                                ACID_MAGENTA
                            } else if p.voice_heat >= 65.0 {
                                SODIUM_AMBER
                            } else {
                                TEXT_MUTED
                            }),
                    );
                    draw_meter_bar(ui, 166.0, 7.0, heat_frac, heat_col, "");
                    ui.label(
                        RichText::new(format!("{:.0}%", p.voice_heat.clamp(0.0, 100.0)))
                            .font(FontId::monospace(8.5))
                            .strong()
                            .color(if p.overheated {
                                ACID_MAGENTA
                            } else if p.voice_heat >= 65.0 {
                                SODIUM_AMBER
                            } else {
                                TEXT_LIGHT
                            }),
                    );
                });
                if p.overheated || p.voice_heat >= 65.0 {
                    ui.label(
                        RichText::new(if p.overheated {
                            "OVERHEAT — PARRY [E] TO VENT".to_string()
                        } else {
                            format!("HIGH HEAT {:.0}% — PARRY [E] VENTS", p.voice_heat)
                        })
                        .font(FontId::monospace(8.0))
                        .strong()
                        .color(if p.overheated { ACID_MAGENTA } else { SODIUM_AMBER }),
                    );
                }

                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("◆ {} SHARDS", data.snapshot.signal_shards))
                            .font(FontId::monospace(9.0))
                            .strong()
                            .color(SODIUM_AMBER),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(0.8, groove_col))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("GROOVE {:.0}%", bm.headroom_pct))
                                        .font(FontId::monospace(8.0))
                                        .color(groove_col),
                                );
                            });
                    });
                });

                // Compact 3-Band Live Spectrum Widget (LOW / MID / HIGH + 85% tick + mix state pill)
                ui.add_space(3.0);
                ui.separator();
                ui.add_space(2.0);
                let (state_lbl, state_col) = if spec.drop_ready {
                    ("DROP READY!", SODIUM_AMBER)
                } else {
                    match spec.mix_state {
                        SpectralMixState::MasteredFlow => ("MASTERED FLOW", NEON_CYAN),
                        SpectralMixState::BreakdownStealth => ("STEALTH", TEXT_MUTED),
                        SpectralMixState::LowMudClip => ("LOW MUD!", SODIUM_AMBER),
                        SpectralMixState::MidBoxyClip => ("MID CLIP!", SODIUM_AMBER),
                        SpectralMixState::HighShrillClip => ("HIGH CLIP!", ACID_MAGENTA),
                        SpectralMixState::MasterOverload => ("OVERLOAD!", ACID_MAGENTA),
                    }
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("3-BAND MIX")
                            .font(FontId::monospace(8.5))
                            .strong()
                            .color(TEXT_LIGHT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(0.9, state_col))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(state_lbl)
                                        .font(FontId::monospace(8.0))
                                        .strong()
                                        .color(state_col),
                                );
                            });
                    });
                });

                ui.add_space(2.0);
                for (band_lbl, val, base_col, tick_thresh) in [
                    ("LO ", spec.low, SODIUM_AMBER, 0.85_f32),
                    ("MD ", spec.mid, NEON_CYAN, 0.85_f32),
                    ("HI ", spec.high, ACID_MAGENTA, 0.85_f32),
                    ("SUM", spec.total_energy, Color32::WHITE, 1.00_f32),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(band_lbl)
                                .font(FontId::monospace(8.0))
                                .strong()
                                .color(if band_lbl == "SUM" && val > 1.0 {
                                    Color32::from_rgb(255, 56, 96)
                                } else {
                                    base_col
                                }),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(EguiVec2::new(206.0, 7.5), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, CornerRadius::same(1), BG_INK);
                        let frac = (val / 1.2).clamp(0.0, 1.0);
                        let bar_col = if band_lbl == "SUM" {
                            if val > 1.0 {
                                Color32::from_rgb(255, 56, 96)
                            } else {
                                Color32::WHITE
                            }
                        } else if val > 1.0 {
                            ACID_MAGENTA
                        } else if val > 0.85 {
                            SODIUM_AMBER
                        } else {
                            base_col
                        };
                        if frac > 0.01 {
                            let fr = Rect::from_min_max(
                                rect.min,
                                Pos2::new(rect.left() + rect.width() * frac, rect.max.y),
                            );
                            painter.rect_filled(fr, CornerRadius::same(1), bar_col);
                        }
                        // Threshold tick (85% headroom for LO/MD/HI; 100% overload for SUM)
                        let tick_x = rect.left() + rect.width() * (tick_thresh / 1.2);
                        painter.line_segment(
                            [Pos2::new(tick_x, rect.top()), Pos2::new(tick_x, rect.bottom())],
                            Stroke::new(
                                1.0,
                                if band_lbl == "SUM" {
                                    Color32::from_rgba_unmultiplied(255, 56, 96, 195)
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                                },
                            ),
                        );
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(1),
                            Stroke::new(0.8, PANEL_BORDER),
                            StrokeKind::Inside,
                        );
                    });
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
    let spec = &snap.spectrum;
    let in_studio_or_sandbox = snap.zone.is_studio_or_sandbox();
    let drop_pulse = ((state.anim_time_secs * 7.5).sin() * 0.5 + 0.5) as f32;

    Area::new(Id::unique("hud_bottom_center"))
        .fade_in(false)
        .anchor(Align2::CENTER_BOTTOM, EguiVec2::new(0.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(564.0);
                ui.set_max_width(564.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("1–8 LIVE STEM MIX")
                            .font(FontId::monospace(10.0))
                            .strong()
                            .color(SODIUM_AMBER),
                    );
                    ui.label(
                        RichText::new("[1–4 / Z X C V]")
                            .font(FontId::monospace(8.5))
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if in_studio_or_sandbox {
                            let lbl = if state.workbench_open {
                                "[B] HIDE DAW"
                            } else {
                                "[B] HOT-EDIT DAW"
                            };
                            if ui
                                .small_button(RichText::new(lbl).font(FontId::monospace(9.5)).color(NEON_CYAN))
                                .clicked()
                            {
                                actions.push(UiAction::ToggleStudioConsole);
                            }
                        } else {
                            ui.label(
                                RichText::new("PATCH LOCKED · LIVE STEMS ARMED")
                                    .font(FontId::monospace(8.5))
                                    .color(TEXT_MUTED),
                            );
                        }

                        // Compact [E] PARRY status pill (flashes magenta/amber when HEAT >= 65%)
                        let high_heat = snap.player.overheated || snap.player.voice_heat >= 65.0;
                        let parry_flash = ((state.anim_time_secs * 9.0).sin() * 0.5 + 0.5) as f32;
                        let (parry_bg, parry_border, parry_txt_col, parry_txt) = if high_heat {
                            let is_mag = parry_flash >= 0.5;
                            let col = if is_mag { ACID_MAGENTA } else { SODIUM_AMBER };
                            (col, Color32::WHITE, BG_INK, "[E] PARRY · VENT")
                        } else {
                            (BG_INK, ACID_MAGENTA, ACID_MAGENTA, "[E] PARRY")
                        };
                        Frame::new()
                            .fill(parry_bg)
                            .stroke(Stroke::new(1.0, parry_border))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(parry_txt)
                                        .font(FontId::monospace(8.0))
                                        .strong()
                                        .color(parry_txt_col),
                                );
                            });
                    });
                });

                ui.add_space(3.0);
                // Active Channels 1..4 in canonical ChannelId order: [Lead, Bass, Pads, Beat]
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let ch_meta = [
                        (0usize, 1usize, "1 LEAD", "LMB", NEON_CYAN),
                        (1usize, 0usize, "2 BASS", "RMB", SODIUM_AMBER),
                        (2usize, 2usize, "3 PADS", "Q", Color32::from_rgb(146, 108, 255)),
                        (3usize, 3usize, "4 BEAT", "[4/V]", ACID_MAGENTA),
                    ];
                    for (ch, slot_idx, title, bind, col) in ch_meta {
                        let active = spec.channel_active[ch];
                        let hud_slot = &snap.rack_slots[slot_idx];
                        let border = if active { col } else { PANEL_BORDER };
                        let fill = if active {
                            BG_SLATE
                        } else {
                            Color32::from_rgba_unmultiplied(12, 14, 22, 210)
                        };
                        let title_col = if active { col } else { TEXT_MUTED };

                        let resp = Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(if active { 1.4 } else { 0.9 }, border))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(7, 4))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(120.0);
                                    ui.set_max_width(120.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{title} · {bind}"))
                                                .font(FontId::monospace(9.0))
                                                .strong()
                                                .color(title_col),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let badge = if !active {
                                                    ("MUTED", TEXT_MUTED)
                                                } else if spec.drop_ready && (ch == 1 || ch == 3) {
                                                    (
                                                        "DROP",
                                                        Color32::from_rgba_unmultiplied(
                                                            255,
                                                            158,
                                                            44,
                                                            (150.0 + 105.0 * drop_pulse) as u8,
                                                        ),
                                                    )
                                                } else {
                                                    ("ON", col)
                                                };
                                                ui.label(
                                                    RichText::new(badge.0)
                                                        .font(FontId::monospace(8.0))
                                                        .strong()
                                                        .color(badge.1),
                                                );
                                            },
                                        );
                                    });
                                    let sub_txt = if !active {
                                        "MUTED [PRESS KEY]".to_string()
                                    } else if spec.drop_ready && (ch == 1 || ch == 3) {
                                        "DROP READY ON BEAT 1!".to_string()
                                    } else if ch == 3 {
                                        format!("GROOVE {:.0}%", snap.beat_modifiers.headroom_pct)
                                    } else {
                                        pretty_patch_name(&hud_slot.patch_name)
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(sub_txt)
                                                .font(FontId::monospace(8.0))
                                                .color(if !active {
                                                    TEXT_MUTED
                                                } else if spec.drop_ready && (ch == 1 || ch == 3) {
                                                    SODIUM_AMBER
                                                } else {
                                                    TEXT_LIGHT
                                                }),
                                        )
                                        .truncate(),
                                    );
                                    let vu = if active {
                                        spec.channel_levels[ch]
                                            .max(data.telemetry.slot_envelopes[slot_idx])
                                            .clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    draw_meter_bar(ui, 118.0, 4.0, vu, title_col, "");
                                });
                            })
                            .response;

                        if resp.interact(Sense::click()).clicked() {
                            actions.push(UiAction::ToggleChannel(ch));
                        }
                    }
                });

                ui.add_space(4.0);
                // Reserved Stems 5..8 dimmed placeholder pips
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let reserved_pips = [
                        (4usize, "[5 ARP]"),
                        (5usize, "[6 FX]"),
                        (6usize, "[7 MOD]"),
                        (7usize, "[8 MST]"),
                    ];
                    for (ch, short_lbl) in reserved_pips {
                        let cid = ChannelId::ALL[ch];
                        let r = Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(0.7, PANEL_BORDER))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.set_width(122.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(short_lbl)
                                            .font(FontId::monospace(8.0))
                                            .color(Color32::from_rgb(92, 102, 126)),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new("ACTS II–V")
                                                    .font(FontId::monospace(7.5))
                                                    .color(Color32::from_rgb(76, 84, 104)),
                                            );
                                        },
                                    );
                                });
                            })
                            .response;
                        r.on_hover_text(cid.role_label());
                    }
                });
            });
        });
}

fn draw_bottom_right_telemetry_and_prompts(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
) {
    let snap = data.snapshot;
    let tel = data.telemetry;

    Area::new(Id::unique("hud_bottom_right"))
        .fade_in(false)
        .anchor(Align2::RIGHT_BOTTOM, EguiVec2::new(-12.0, -12.0))
        .order(Order::Middle)
        .show(ctx, |ui| {
            cyber_panel_frame(PANEL_BORDER).show(ui, |ui| {
                ui.set_width(248.0);
                ui.set_max_width(248.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SIGNAL SCOPE")
                            .font(FontId::monospace(9.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("RMS {:.2}", tel.rms_level))
                            .font(FontId::monospace(9.0))
                            .color(TEXT_MUTED),
                    );
                });

                let (scope_rect, _) =
                    ui.allocate_exact_size(EguiVec2::new(236.0, 32.0), Sense::hover());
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

                // Contextual prompts
                let mut prompt: Option<(&str, Color32)> = None;
                if let Some(wb_pos) = snap.workbench_pos {
                    if snap.player.pos.distance(wb_pos) <= 2.2 {
                        prompt = Some(("[B] / [F] OPEN STUDIO DAW", NEON_CYAN));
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
                            .font(FontId::monospace(9.5))
                            .strong()
                            .color(col),
                    );
                }

                // Auto-fading Dialogue Toast (6.0 s total; fades over final 1.0 s; clickable [×])
                let show_dialogue = !snap.narrative_text.is_empty()
                    && !state.dialogue_dismissed
                    && state.dialogue_timer_secs < 6.0;
                if show_dialogue {
                    let alpha = if state.dialogue_timer_secs > 5.0 {
                        (6.0 - state.dialogue_timer_secs).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let a_u8 = (alpha * 255.0).round() as u8;
                    let fade = |c: Color32| {
                        Color32::from_rgba_unmultiplied(
                            c.r(),
                            c.g(),
                            c.b(),
                            ((c.a() as u16 * a_u8 as u16) / 255) as u8,
                        )
                    };
                    ui.add_space(4.0);
                    let (sep_r, _) =
                        ui.allocate_exact_size(EguiVec2::new(236.0, 4.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            Pos2::new(sep_r.left(), sep_r.center().y),
                            Pos2::new(sep_r.right(), sep_r.center().y),
                        ],
                        Stroke::new(1.0, fade(PANEL_BORDER)),
                    );
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(11, 13, 20, ((160 * a_u8 as u16) / 255) as u8))
                        .stroke(Stroke::new(1.0, fade(PANEL_BORDER)))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(5, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let speaker_up = snap.narrative_speaker.to_uppercase();
                                if speaker_up.contains("AOI") {
                                    draw_aoi_portrait_badge(
                                        ui,
                                        snap.player.expression,
                                        snap.player.palette,
                                        a_u8,
                                    );
                                } else if speaker_up.contains("LUKAS") {
                                    draw_lukas_cassette_badge(ui, a_u8);
                                } else {
                                    draw_hazard_waveform_badge(ui, a_u8);
                                }
                                let speaker_col = if speaker_up.contains("AOI") {
                                    NEON_CYAN
                                } else if speaker_up.contains("LUKAS") {
                                    SODIUM_AMBER
                                } else {
                                    ACID_MAGENTA
                                };
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(snap.narrative_speaker.clone())
                                                .font(FontId::monospace(9.5))
                                                .strong()
                                                .color(fade(speaker_col)),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new("×")
                                                                .font(FontId::monospace(9.5))
                                                                .color(fade(TEXT_MUTED)),
                                                        )
                                                        .fill(Color32::TRANSPARENT)
                                                        .stroke(Stroke::NONE)
                                                        .min_size(EguiVec2::new(16.0, 14.0)),
                                                    )
                                                    .clicked()
                                                {
                                                    state.dialogue_dismissed = true;
                                                }
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(snap.narrative_text.clone())
                                            .size(10.5)
                                            .color(fade(TEXT_LIGHT)),
                                    );
                                });
                            });
                        });
                }
            });
        });
}

fn draw_aoi_portrait_badge(ui: &mut Ui, expr: AoiExpression, palette: AoiPaletteId, alpha: u8) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(36.0, 36.0), Sense::hover());
    let painter = ui.painter();
    let [ar, ag, ab, _] = VisualPalette::parse_hex_rgba(palette.accent_hex());
    let fade = |c: Color32| {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            ((c.a() as u16 * alpha as u16) / 255) as u8,
        )
    };
    let accent = fade(Color32::from_rgb(ar, ag, ab));

    painter.rect_filled(rect, CornerRadius::same(2), fade(BG_INK));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.2, accent),
        StrokeKind::Inside,
    );

    let c = rect.center();
    // Hair bob silhouette (#241E42)
    let hair = fade(Color32::from_rgb(36, 30, 66));
    painter.circle_filled(Pos2::new(c.x, c.y - 2.0), 12.0, hair);
    // Face (#F2D7C6)
    let skin = fade(Color32::from_rgb(242, 215, 198));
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
                Stroke::new(1.2, fade(BG_INK)),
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
                PathStroke::new(1.5, fade(ACID_MAGENTA)),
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
                Stroke::new(1.4, fade(BG_INK)),
            );
        }
        AoiExpression::Exhausted => {
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y), Pos2::new(c.x - 1.5, c.y + 0.8)],
                Stroke::new(1.8, fade(ACID_MAGENTA)),
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.5, c.y + 0.8), Pos2::new(c.x + 5.5, c.y)],
                Stroke::new(1.8, fade(ACID_MAGENTA)),
            );
            painter.circle_filled(Pos2::new(c.x + 6.5, c.y - 4.0), 1.6, fade(SODIUM_AMBER));
        }
        AoiExpression::Surprised => {
            painter.circle_filled(Pos2::new(c.x - 3.5, c.y - 0.5), 2.2, fade(SODIUM_AMBER));
            painter.circle_filled(Pos2::new(c.x + 3.5, c.y - 0.5), 2.2, fade(SODIUM_AMBER));
            painter.circle_stroke(Pos2::new(c.x, c.y + 4.5), 2.0, Stroke::new(1.3, fade(BG_INK)));
        }
    }
}

fn draw_lukas_cassette_badge(ui: &mut Ui, alpha: u8) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(36.0, 36.0), Sense::hover());
    let painter = ui.painter();
    let fade = |c: Color32| {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            ((c.a() as u16 * alpha as u16) / 255) as u8,
        )
    };
    let amber = fade(SODIUM_AMBER);
    painter.rect_filled(rect, CornerRadius::same(2), fade(BG_INK));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.2, amber),
        StrokeKind::Inside,
    );

    let shell = rect.shrink2(EguiVec2::new(4.0, 8.0));
    painter.rect_filled(shell, CornerRadius::same(2), fade(BG_SLATE));
    painter.rect_stroke(shell, CornerRadius::same(2), Stroke::new(1.2, amber), StrokeKind::Inside);

    // Tape reels (left & right)
    let y_reel = shell.center().y - 1.5;
    let r_l = Pos2::new(shell.left() + 8.0, y_reel);
    let r_r = Pos2::new(shell.right() - 8.0, y_reel);
    for rc in [r_l, r_r] {
        painter.circle_stroke(rc, 4.2, Stroke::new(1.2, amber));
        painter.circle_filled(rc, 1.5, fade(TEXT_LIGHT));
    }
    // Tape bridge window
    let win = Rect::from_min_max(
        Pos2::new(r_l.x + 3.0, y_reel - 2.0),
        Pos2::new(r_r.x - 3.0, y_reel + 2.0),
    );
    painter.rect_filled(win, CornerRadius::ZERO, fade(BG_INK));
    // Bottom cassette trapezoid bar
    painter.line_segment(
        [
            Pos2::new(shell.left() + 5.0, shell.bottom() - 3.0),
            Pos2::new(shell.right() - 5.0, shell.bottom() - 3.0),
        ],
        Stroke::new(1.2, fade(NEON_CYAN)),
    );
}

fn draw_hazard_waveform_badge(ui: &mut Ui, alpha: u8) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(36.0, 36.0), Sense::hover());
    let painter = ui.painter();
    let fade = |c: Color32| {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            ((c.a() as u16 * alpha as u16) / 255) as u8,
        )
    };
    let mag = fade(ACID_MAGENTA);
    let amb = fade(SODIUM_AMBER);
    painter.rect_filled(rect, CornerRadius::same(2), fade(BG_INK));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.2, mag),
        StrokeKind::Inside,
    );

    // Hazard diamond outline
    let c = rect.center();
    let r = 12.0;
    let diamond = vec![
        Pos2::new(c.x, c.y - r),
        Pos2::new(c.x + r, c.y),
        Pos2::new(c.x, c.y + r),
        Pos2::new(c.x - r, c.y),
        Pos2::new(c.x, c.y - r),
    ];
    painter.line(diamond, PathStroke::new(1.2, amb));

    // Jagged 50 Hz hazard waveform across center
    let wave = vec![
        Pos2::new(rect.left() + 4.0, c.y),
        Pos2::new(c.x - 6.0, c.y - 6.0),
        Pos2::new(c.x - 2.0, c.y + 7.0),
        Pos2::new(c.x + 3.0, c.y - 7.0),
        Pos2::new(c.x + 7.0, c.y + 5.0),
        Pos2::new(rect.right() - 4.0, c.y),
    ];
    painter.line(wave, PathStroke::new(1.6, mag));
}

fn draw_player_down_banner(ctx: &Context, state: &mut UiState, top_y: f32) {
    Area::new(Id::unique("player_down_banner"))
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, EguiVec2::new(0.0, top_y))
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
    let is_custom = data.snapshot.is_custom_level;
    let title_str = if is_custom {
        data.snapshot.level_display_name.clone()
    } else {
        summary.zone.display_name().to_string()
    };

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
                            RichText::new(if is_custom {
                                "CUSTOM MAP CLEAR // PERFORMANCE RANK"
                            } else {
                                "STAGE CLEAR // PERFORMANCE RANK"
                            })
                            .font(FontId::monospace(11.5))
                            .color(SODIUM_AMBER),
                        );
                        ui.label(
                            RichText::new(title_str)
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
                        if is_custom {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("RETRY CUSTOM MAP")
                                            .font(FontId::monospace(11.5))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(NEON_CYAN)
                                    .min_size(EguiVec2::new(190.0, 34.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::RestartCurrentStage);
                            }

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("OPEN STUDIO")
                                            .font(FontId::monospace(11.0))
                                            .color(SODIUM_AMBER),
                                    )
                                    .fill(BG_SLATE)
                                    .min_size(EguiVec2::new(150.0, 34.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ReturnToStudio);
                            }

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("QUIT")
                                            .font(FontId::monospace(11.0))
                                            .color(TEXT_LIGHT),
                                    )
                                    .fill(BG_INK)
                                    .stroke(Stroke::new(1.0, PANEL_BORDER))
                                    .min_size(EguiVec2::new(130.0, 34.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::QuitApp);
                            }
                        } else {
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
                            RichText::new(data.snapshot.narrative_text.clone())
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
        let tint_alpha = ((color.a() as u16 * 170) / 255) as u8;
        let fill_tint = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), tint_alpha);
        painter.rect_filled(fill_rect, CornerRadius::same(1), fill_tint);
        painter.line_segment(
            [
                Pos2::new(fill_rect.left(), fill_rect.top() + 0.75),
                Pos2::new(fill_rect.right(), fill_rect.top() + 0.75),
            ],
            Stroke::new(1.5, color),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(1),
        Stroke::new(1.0, PANEL_BORDER),
        StrokeKind::Inside,
    );
    if !label.is_empty() {
        let font = FontId::monospace((height - 2.0).clamp(8.5, 11.0));
        let pos = Pos2::new(rect.left() + 5.0, rect.center().y);
        painter.text(
            pos + EguiVec2::new(1.0, 1.0),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            BG_INK,
        );
        painter.text(pos, Align2::LEFT_CENTER, label, font, Color32::WHITE);
    }
}
