//! Bitwig / Ableton Live-inspired Full-Width Bottom-Dock 4-Bar Studio DAW (`daw_ui.rs`).

use egui::{
    Align2, Area, Button, Color32, ComboBox, Context, CornerRadius, FontId, Frame, Id, Margin,
    Order, Pos2, Rect, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui,
    Vec2 as EguiVec2,
};
use engine_core::{CompiledPatchStats, SpectralMixState, UpgradeKind};
use game_data::{
    Act1ZoneId, AoiPaletteId, BeatGrooveTier, BeatPattern, ChannelId, DrumInstrument, LfoTarget,
    PatchCartridge, PlayerUpgrades, SoundcheckMode, StepVelocity, SynthEngine, VisualPalette,
    Waveform, WaveformKind, BEAT_BARS, BEAT_TOTAL_STEPS, STEPS_PER_BAR,
};
use vector_render::studio_2d_hotspots;

use crate::knob::{draw_adsr_curve, draw_filter_curve, rotary_knob};
use crate::piano_roll::{draw_piano_roll_panel, PianoRollUiState};
use crate::ui::{
    UiAction, UiFrameData, UiState, ACID_MAGENTA, BG_INK, BG_SLATE, NEON_CYAN, PANEL_BORDER,
    SODIUM_AMBER, TEXT_LIGHT, TEXT_MUTED,
};

/// Formats an internal patch identifier (e.g. `"Act1_Neukoelln_Sub"`) into a clean display name.
pub fn pretty_patch_name(raw: &str) -> String {
    let stripped = raw.strip_prefix("Act1_").unwrap_or(raw);
    stripped.replace('_', " ")
}

/// Active track selected inside the Studio DAW Left Track Column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DawTrack {
    #[default]
    Drums,
    Synth(usize),
}

#[derive(Debug, Clone, Copy)]
struct DrumDragPaint {
    inst: DrumInstrument,
    target_vel: StepVelocity,
    last_step: usize,
}

#[derive(Debug, Clone, Copy)]
struct StemDragState {
    last_step: usize,
}

/// Persistent UI state for the Bitwig / Ableton-inspired Studio DAW.
#[derive(Debug, Clone)]
pub struct DawUiState {
    pub track: DawTrack,
    /// `true` = 4-Bar (64-step) overview (default); `false` = 1-Bar (16-step) zoom.
    pub four_bar_view: bool,
    pub selected_bar: usize,
    pub selected_drum_lane: DrumInstrument,
    pub intel_popover_open: bool,
    pub upgrades_popover_open: bool,
    pub share_popover_open: bool,
    pub locked_drawer_open: bool,
    pub hint_dismissed: bool,
    pub piano_roll: PianoRollUiState,
    drag_paint: Option<DrumDragPaint>,
    stem_drag: Option<StemDragState>,
}

impl Default for DawUiState {
    fn default() -> Self {
        Self {
            track: DawTrack::Drums,
            four_bar_view: true,
            selected_bar: 0,
            selected_drum_lane: DrumInstrument::Kick,
            intel_popover_open: false,
            upgrades_popover_open: false,
            share_popover_open: false,
            locked_drawer_open: false,
            hint_dismissed: false,
            piano_roll: PianoRollUiState::default(),
            drag_paint: None,
            stem_drag: None,
        }
    }
}

fn drum_color(inst: DrumInstrument) -> Color32 {
    let [r, g, b, a] = VisualPalette::parse_hex_rgba(inst.color_hex());
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn drum_audition_label(inst: DrumInstrument) -> &'static str {
    match inst {
        DrumInstrument::Kick => "KICK 909",
        DrumInstrument::Snare => "SNARE",
        DrumInstrument::ClosedHat => "CLOSED HAT",
        DrumInstrument::OpenHat => "OPEN HAT",
        DrumInstrument::Rimshot => "RIMSHOT",
        DrumInstrument::Cowbell808 => "808 COWBELL",
        DrumInstrument::Clap909 => "CLAP 909",
        DrumInstrument::RideCymbal => "RIDE CYM",
        DrumInstrument::CrashCymbal => "CRASH CYM",
        DrumInstrument::MetallicClank => "CLANK",
        DrumInstrument::SubTom808 => "808 TOM",
    }
}

fn drum_buff_badge(inst: DrumInstrument) -> &'static str {
    match inst {
        DrumInstrument::Kick => "+40% DMG",
        DrumInstrument::Snare => "+60% POISE",
        DrumInstrument::ClosedHat => "+SPEED",
        DrumInstrument::OpenHat => "-HEAT",
        DrumInstrument::Rimshot => "-25% GATE",
        DrumInstrument::Cowbell808 => "2× RES",
        DrumInstrument::Clap909 => "+PARRY ARC",
        DrumInstrument::RideCymbal => "+PAD DUR",
        DrumInstrument::CrashCymbal => "BAR EMP",
        DrumInstrument::MetallicClank => "SHRED",
        DrumInstrument::SubTom808 => "TREMOR",
    }
}

fn drum_unlock_stage(inst: DrumInstrument) -> Option<u8> {
    match inst {
        DrumInstrument::Kick
        | DrumInstrument::Snare
        | DrumInstrument::ClosedHat
        | DrumInstrument::OpenHat => None,
        DrumInstrument::Rimshot => Some(1),
        DrumInstrument::Cowbell808 => Some(2),
        DrumInstrument::Clap909 => Some(3),
        DrumInstrument::RideCymbal => Some(4),
        DrumInstrument::CrashCymbal => Some(5),
        DrumInstrument::MetallicClank => Some(6),
        DrumInstrument::SubTom808 => Some(7),
    }
}

/// Computes and applies the initial velocity when clicking a drum step cell.
///
/// - Normal LMB click: `Off -> Normal`, any active step -> `Off`.
/// - Shift+LMB click: cycles `Off/Ghost -> Normal -> Accent -> Ghost`.
/// - RMB (`erase = true`): always sets `StepVelocity::Off`.
pub fn paint_drum_step_press(
    beat: &mut BeatPattern,
    inst: DrumInstrument,
    step: usize,
    shift_held: bool,
    erase: bool,
) -> StepVelocity {
    let target = if erase {
        StepVelocity::Off
    } else {
        let cur = beat.get_velocity(inst, step);
        if shift_held {
            match cur {
                StepVelocity::Off | StepVelocity::Ghost => StepVelocity::Normal,
                StepVelocity::Normal => StepVelocity::Accent,
                StepVelocity::Accent => StepVelocity::Ghost,
            }
        } else if cur == StepVelocity::Off {
            StepVelocity::Normal
        } else {
            StepVelocity::Off
        }
    };
    beat.set_velocity(inst, step, target);
    target
}

/// Maps a normalized vertical position from the bottom of the Velocity Stem Lane (`0.0..=1.0`)
/// to a [`StepVelocity`] tier (`Off`, `Ghost`, `Normal`, `Accent`).
pub fn velocity_from_stem_y(rel_y_from_bottom: f32) -> StepVelocity {
    let t = rel_y_from_bottom.clamp(0.0, 1.0);
    if t < 0.16 {
        StepVelocity::Off
    } else if t < 0.50 {
        StepVelocity::Ghost
    } else if t < 0.82 {
        StepVelocity::Normal
    } else {
        StepVelocity::Accent
    }
}

/// Cycles through currently unlocked Act I stages (and B-Side if unlocked).
pub fn cycle_unlocked_stage(
    current: Act1ZoneId,
    highest_unlocked_stage: u8,
    b_side_unlocked: bool,
    dir: i8,
) -> Act1ZoneId {
    let mut unlocked: Vec<Act1ZoneId> = Act1ZoneId::ALL_STAGES
        .iter()
        .copied()
        .filter(|z| z.stage_number().unwrap_or(1) <= highest_unlocked_stage.max(1))
        .collect();
    if b_side_unlocked {
        unlocked.push(Act1ZoneId::BSideKottiUnderground);
    }
    if unlocked.is_empty() {
        return Act1ZoneId::Stage1SpaetiRain;
    }
    let idx = unlocked.iter().position(|z| *z == current).unwrap_or(0);
    let len = unlocked.len();
    let next_idx = if dir >= 0 {
        (idx + 1) % len
    } else {
        (idx + len - 1) % len
    };
    unlocked[next_idx]
}

fn short_stage_label(zone: Act1ZoneId) -> String {
    match zone {
        Act1ZoneId::BSideKottiUnderground => "B-SIDE · KOTTI 142".to_string(),
        _ => zone.display_name().to_string(),
    }
}

/// Draws the Fixed 2D Illustrated Studio Hub top 38 px bar, optional popovers
/// (Stage Corkboard, Live 3-Band Studio Spectrum Monitor, Upgrades), floating hotspot tooltip,
/// and the slide-up Bitwig/Ableton bottom-dock DAW drawer when `state.workbench_open` is true.
pub fn draw_studio_daw(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let screen_rect = ctx.content_rect();
    let screen_w = screen_rect.width().max(960.0);
    let screen_h = screen_rect.height().max(600.0);
    let daw_h = (screen_h * 0.576).clamp(380.0, 520.0);

    draw_top_studio_header(ctx, state, data, screen_w, actions);

    if state.studio_corkboard_open || state.daw.intel_popover_open {
        draw_intel_popover(ctx, state, data, actions);
    }
    if state.daw.upgrades_popover_open {
        draw_upgrades_popover(ctx, state, data, actions);
    }
    if state.studio_spectrum_monitor_open {
        draw_spectrum_monitor_popover(ctx, state, data, actions);
    }

    if state.workbench_open {
        if !state.daw.hint_dismissed
            && !state.studio_corkboard_open
            && !state.daw.intel_popover_open
            && !state.daw.upgrades_popover_open
            && !state.studio_spectrum_monitor_open
        {
            draw_onboarding_hint_strip(ctx, state, screen_w, screen_h - daw_h - 22.0);
        }
        draw_bottom_daw_deck(ctx, state, data, screen_w, daw_h, actions);
    } else if data.snapshot.zone == Act1ZoneId::NeukoellnWgStudio {
        draw_studio_2d_hotspot_tooltip(ctx, state, screen_rect);
        draw_studio_status_toast(ctx, state, screen_w, screen_h);
    }
}

fn draw_top_studio_header(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    screen_w: f32,
    actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let target = state.selected_upcoming_stage;
    let in_anechoic = snap.zone == Act1ZoneId::AnechoicChamber;

    Area::new(Id::unique("studio_daw_top_header"))
        .fade_in(false)
        .fixed_pos(Pos2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 244))
                .stroke(Stroke::new(1.0, PANEL_BORDER))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.set_width((screen_w - 20.0).max(100.0));
                    ui.set_height(28.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;

                        if in_anechoic {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("← RETURN TO STUDIO")
                                            .font(FontId::monospace(10.0))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(SODIUM_AMBER)
                                    .min_size(EguiVec2::new(146.0, 24.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ReturnToStudio);
                            }
                        } else {
                            // [STAGES 1-8] Corkboard popover
                            let stages_active = state.studio_corkboard_open || state.daw.intel_popover_open;
                            let stages_lbl = if let Some(n) = target.stage_number() {
                                format!("STAGES 1–8 (S{n})")
                            } else {
                                "STAGES 1–8 (B-SIDE)".to_string()
                            };
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(stages_lbl)
                                            .font(FontId::monospace(10.0))
                                            .strong()
                                            .color(if stages_active { BG_INK } else { NEON_CYAN }),
                                    )
                                    .fill(if stages_active { NEON_CYAN } else { BG_SLATE })
                                    .min_size(EguiVec2::new(124.0, 24.0)),
                                )
                                .clicked()
                            {
                                let next = !stages_active;
                                state.studio_corkboard_open = next;
                                state.daw.intel_popover_open = next;
                                if next {
                                    state.daw.upgrades_popover_open = false;
                                    state.studio_spectrum_monitor_open = false;
                                }
                            }

                            // [ANECHOIC CHAMBER]
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("ANECHOIC CHAMBER")
                                            .font(FontId::monospace(10.0))
                                            .strong()
                                            .color(TEXT_LIGHT),
                                    )
                                    .fill(BG_SLATE)
                                    .stroke(Stroke::new(1.0, NEON_CYAN))
                                    .min_size(EguiVec2::new(132.0, 24.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::EnterAnechoicChamber);
                            }
                        }

                        // [DAW RACK (B)]
                        let daw_open = state.workbench_open;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if daw_open { "DAW RACK (B) ▼" } else { "DAW RACK (B)" })
                                        .font(FontId::monospace(10.0))
                                        .strong()
                                        .color(if daw_open { BG_INK } else { TEXT_LIGHT }),
                                )
                                .fill(if daw_open { NEON_CYAN } else { BG_SLATE })
                                .min_size(EguiVec2::new(112.0, 24.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::ToggleStudioConsole);
                        }

                        // [SPECTRUM MONITOR]
                        let spec_open = state.studio_spectrum_monitor_open;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("SPECTRUM MONITOR")
                                        .font(FontId::monospace(10.0))
                                        .strong()
                                        .color(if spec_open { BG_INK } else { TEXT_LIGHT }),
                                )
                                .fill(if spec_open { NEON_CYAN } else { BG_SLATE })
                                .min_size(EguiVec2::new(132.0, 24.0)),
                            )
                            .clicked()
                        {
                            state.studio_spectrum_monitor_open = !state.studio_spectrum_monitor_open;
                            if state.studio_spectrum_monitor_open {
                                state.studio_corkboard_open = false;
                                state.daw.intel_popover_open = false;
                                state.daw.upgrades_popover_open = false;
                            }
                        }

                        // [UPGRADES (◆ N)] popover button
                        let upg_active = state.daw.upgrades_popover_open;
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("UPGRADES (◆ {})", snap.signal_shards))
                                        .font(FontId::monospace(10.0))
                                        .strong()
                                        .color(if upg_active { BG_INK } else { SODIUM_AMBER }),
                                )
                                .fill(if upg_active { SODIUM_AMBER } else { BG_SLATE })
                                .min_size(EguiVec2::new(116.0, 24.0)),
                            )
                            .clicked()
                        {
                            state.daw.upgrades_popover_open = !state.daw.upgrades_popover_open;
                            if state.daw.upgrades_popover_open {
                                state.studio_corkboard_open = false;
                                state.daw.intel_popover_open = false;
                                state.studio_spectrum_monitor_open = false;
                            }
                        }

                        // Right-aligned controls: DPS chip + prominent LAUNCH STAGE N CTA
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;

                            if !in_anechoic {
                                let cta_lbl = if let Some(n) = target.stage_number() {
                                    format!("▶ LAUNCH STAGE {n}")
                                } else {
                                    "▶ LAUNCH B-SIDE".to_string()
                                };
                                let cta_btn = Button::new(
                                    RichText::new(cta_lbl)
                                        .font(FontId::monospace(11.0))
                                        .strong()
                                        .color(BG_INK),
                                )
                                .fill(NEON_CYAN)
                                .stroke(Stroke::new(1.5, Color32::WHITE))
                                .min_size(EguiVec2::new(166.0, 26.0));
                                if ui.add(cta_btn).clicked() {
                                    state.studio_corkboard_open = false;
                                    state.daw.intel_popover_open = false;
                                    state.daw.upgrades_popover_open = false;
                                    state.studio_spectrum_monitor_open = false;
                                    actions.push(UiAction::LaunchStage(target));
                                }
                            } else if daw_open
                                && ui
                                    .add(
                                        Button::new(
                                            RichText::new("HIDE DAW (B)")
                                                .font(FontId::monospace(9.5))
                                                .color(TEXT_MUTED),
                                        )
                                        .fill(BG_SLATE)
                                        .min_size(EguiVec2::new(92.0, 24.0)),
                                    )
                                    .clicked()
                            {
                                actions.push(UiAction::ToggleStudioConsole);
                            }

                            let sc = &snap.soundcheck;
                            if sc.total_hits > 0 {
                                Frame::new()
                                    .fill(BG_SLATE)
                                    .stroke(Stroke::new(1.0, SODIUM_AMBER))
                                    .corner_radius(CornerRadius::same(2))
                                    .inner_margin(Margin::symmetric(7, 3))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "DPS {:.0} · {} HITS",
                                                sc.live_dps, sc.total_hits
                                            ))
                                            .font(FontId::monospace(9.5))
                                            .strong()
                                            .color(SODIUM_AMBER),
                                        );
                                    });
                            }
                        });
                    });
                });
        });
}

fn draw_intel_popover(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let target = state.selected_upcoming_stage;
    let save = &state.save_profile;
    let prof = target.audio_profile();

    Area::new(Id::unique("studio_intel_popover"))
        .fade_in(false)
        .fixed_pos(Pos2::new(12.0, 42.0))
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 248))
                .stroke(Stroke::new(1.5, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(500.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "BERLIN U-BAHN STAGE CORKBOARD // {} · {:.0} BPM · {}",
                                short_stage_label(target),
                                prof.bpm,
                                prof.scale.name().to_uppercase()
                            ))
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(NEON_CYAN),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                state.studio_corkboard_open = false;
                                state.daw.intel_popover_open = false;
                            }
                        });
                    });
                    ui.separator();

                    // Stage selector dots 1..8 (+ B-Side) on a single row (strictly sequential!)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = EguiVec2::new(3.0, 2.0);
                        if ui.small_button("<").clicked() {
                            let prev = cycle_unlocked_stage(
                                target,
                                save.highest_unlocked_stage,
                                save.b_side_unlocked,
                                -1,
                            );
                            state.selected_upcoming_stage = prev;
                            actions.push(UiAction::SetStudioAuditionStage(prev));
                        }
                        for zone in Act1ZoneId::ALL_STAGES {
                            let n = zone.stage_number().unwrap_or(1);
                            let unlocked = n <= save.highest_unlocked_stage;
                            let selected = target == zone;
                            let rank_tag = save
                                .best_ranks
                                .iter()
                                .find(|(k, _)| *k == n)
                                .map(|(_, r)| format!("·{}", r.rank.label()))
                                .unwrap_or_default();
                            let btn = Button::new(
                                RichText::new(format!("S{n}{rank_tag}"))
                                    .font(FontId::monospace(9.0))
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
                        if ui.small_button(">").clicked() {
                            let next = cycle_unlocked_stage(
                                target,
                                save.highest_unlocked_stage,
                                save.b_side_unlocked,
                                1,
                            );
                            state.selected_upcoming_stage = next;
                            actions.push(UiAction::SetStudioAuditionStage(next));
                        }
                        if save.b_side_unlocked {
                            let b_sel = target == Act1ZoneId::BSideKottiUnderground;
                            let b_btn = Button::new(
                                RichText::new("B-SIDE")
                                    .font(FontId::monospace(9.0))
                                    .strong()
                                    .color(if b_sel { BG_INK } else { ACID_MAGENTA }),
                            )
                            .fill(if b_sel { ACID_MAGENTA } else { BG_SLATE });
                            if ui.add(b_btn).clicked() {
                                state.selected_upcoming_stage = Act1ZoneId::BSideKottiUnderground;
                                actions.push(UiAction::SetStudioAuditionStage(
                                    Act1ZoneId::BSideKottiUnderground,
                                ));
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("HOSTILES: {}", target.intel_enemies()))
                            .font(FontId::monospace(10.0))
                            .color(TEXT_LIGHT),
                    );
                    ui.label(
                        RichText::new(format!("REWARD: {}", target.intel_reward()))
                            .font(FontId::monospace(10.0))
                            .color(SODIUM_AMBER),
                    );

                    // Non-blocking acoustic readiness tips for Stages 3+ & 5+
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
                        if stats.cutoff_hz >= 600.0
                            || matches!(stats.primary_waveform, Waveform::Noise)
                        {
                            has_hipass_answer = true;
                        }
                    }
                    if stage_num >= 3 && !has_gate_breaker {
                        ui.label(
                            RichText::new(
                                "! TIP: Raise Attack ms or add Accent on a Synth track to reach ≥ 32 Gate Power.",
                            )
                            .font(FontId::monospace(9.5))
                            .color(SODIUM_AMBER),
                        );
                    }
                    if stage_num >= 5 && !has_hipass_answer {
                        ui.label(
                            RichText::new(
                                "! TIP: Hi-Pass Drones deflect < 600 Hz Cutoff! Raise Cutoff or equip Noise.",
                            )
                            .font(FontId::monospace(9.5))
                            .color(ACID_MAGENTA),
                        );
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let launch_lbl = if let Some(n) = target.stage_number() {
                            format!("▶ LAUNCH STAGE {n}")
                        } else {
                            "▶ LAUNCH B-SIDE".to_string()
                        };
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(launch_lbl)
                                        .font(FontId::monospace(10.5))
                                        .strong()
                                        .color(BG_INK),
                                )
                                .fill(NEON_CYAN)
                                .min_size(EguiVec2::new(148.0, 24.0)),
                            )
                            .clicked()
                        {
                            state.studio_corkboard_open = false;
                            state.daw.intel_popover_open = false;
                            actions.push(UiAction::LaunchStage(target));
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("TEST IN ANECHOIC CHAMBER")
                                        .font(FontId::monospace(9.0))
                                        .color(TEXT_LIGHT),
                                )
                                .fill(BG_SLATE)
                                .min_size(EguiVec2::new(172.0, 24.0)),
                            )
                            .clicked()
                        {
                            state.studio_corkboard_open = false;
                            state.daw.intel_popover_open = false;
                            actions.push(UiAction::EnterAnechoicChamber);
                        }
                        let cur_mode = data.snapshot.soundcheck_mode;
                        ComboBox::from_id_salt("studio_corkboard_soundcheck")
                            .selected_text(
                                RichText::new(format!(
                                    "DUMMY: {}",
                                    cur_mode.label().to_uppercase()
                                ))
                                .font(FontId::monospace(8.5))
                                .color(NEON_CYAN),
                            )
                            .width(146.0)
                            .show_ui(ui, |ui| {
                                for (mode, lbl) in [
                                    (SoundcheckMode::Standard, "Standard"),
                                    (SoundcheckMode::Shielded, "Shielded"),
                                    (SoundcheckMode::NoiseGate, "Noise-Gate (≥32)"),
                                    (SoundcheckMode::HiPass, "Hi-Pass (<600Hz Deflect)"),
                                ] {
                                    if ui.selectable_label(cur_mode == mode, lbl).clicked() {
                                        actions.push(UiAction::SetSoundcheckMode(mode));
                                    }
                                }
                            });
                    });
                });
        });
}

fn draw_spectrum_monitor_popover(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let spec = &data.snapshot.spectrum;
    let preview_on = data.snapshot.studio_preview_playing;

    Area::new(Id::unique("studio_spectrum_monitor_popover"))
        .fade_in(false)
        .fixed_pos(Pos2::new(538.0, 42.0))
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 248))
                .stroke(Stroke::new(1.5, NEON_CYAN))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width(450.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("STUDIO MONITORS // LIVE 3-BAND SPECTRUM PREVIEW")
                                .font(FontId::monospace(10.5))
                                .strong()
                                .color(NEON_CYAN),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                state.studio_spectrum_monitor_open = false;
                            }
                        });
                    });
                    ui.separator();

                    // Mix State Pill + Preview Play Toggle
                    let (mix_lbl, mix_col) = match spec.mix_state {
                        SpectralMixState::MasteredFlow => ("MASTERED FLOW (+15% SPD / CRIT)", NEON_CYAN),
                        SpectralMixState::BreakdownStealth => ("BREAKDOWN STEALTH (2× COOLING)", TEXT_MUTED),
                        SpectralMixState::LowMudClip => ("LOW MUD CLIP! (MUTE BASS/KICK)", SODIUM_AMBER),
                        SpectralMixState::MidBoxyClip => ("MID BOXY CLIP! (+HEAT)", SODIUM_AMBER),
                        SpectralMixState::HighShrillClip => ("HIGH SHRILL CLIP!", ACID_MAGENTA),
                        SpectralMixState::MasterOverload => ("MASTER OVERLOAD! (>100% FUSE)", ACID_MAGENTA),
                    };
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(if preview_on { "■ STOP MIX" } else { "▶ PREVIEW MIX" })
                                        .font(FontId::monospace(10.0))
                                        .strong()
                                        .color(BG_INK),
                                )
                                .fill(if preview_on { ACID_MAGENTA } else { NEON_CYAN })
                                .min_size(EguiVec2::new(112.0, 22.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::SetStudioPreview(!preview_on, state.selected_slot));
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("PULSE SOUNDCHECK")
                                        .font(FontId::monospace(9.5))
                                        .color(SODIUM_AMBER),
                                )
                                .fill(BG_SLATE)
                                .min_size(EguiVec2::new(124.0, 22.0)),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::FireSoundcheckSlot(state.selected_slot));
                        }
                        Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(1.0, mix_col))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(mix_lbl)
                                        .font(FontId::monospace(9.0))
                                        .strong()
                                        .color(mix_col),
                                );
                            });
                    });

                    ui.add_space(6.0);
                    // Live 3-Band Vertical Spectrum Bars with 85% headroom line
                    let bands = [
                        ("LOW", spec.low, SODIUM_AMBER),
                        ("MID", spec.mid, NEON_CYAN),
                        ("HIGH", spec.high, ACID_MAGENTA),
                        ("TOTAL", spec.total_energy, TEXT_LIGHT),
                    ];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for (lbl, val, col) in bands {
                            ui.vertical(|ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    EguiVec2::new(98.0, 74.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter();
                                p.rect_filled(rect, CornerRadius::same(2), BG_INK);
                                let norm = (val / 1.2).clamp(0.0, 1.0);
                                let fill_h = rect.height() * norm;
                                let bar_col = if val > 1.0 {
                                    ACID_MAGENTA
                                } else if val > 0.85 {
                                    SODIUM_AMBER
                                } else {
                                    col
                                };
                                if fill_h > 1.0 {
                                    let fr = Rect::from_min_max(
                                        Pos2::new(rect.left() + 8.0, rect.bottom() - fill_h),
                                        Pos2::new(rect.right() - 8.0, rect.bottom()),
                                    );
                                    p.rect_filled(
                                        fr,
                                        CornerRadius::same(1),
                                        Color32::from_rgba_unmultiplied(
                                            bar_col.r(),
                                            bar_col.g(),
                                            bar_col.b(),
                                            175,
                                        ),
                                    );
                                }
                                // 85% ceiling tick line
                                let tick_y = rect.bottom() - rect.height() * (0.85 / 1.2);
                                p.line_segment(
                                    [Pos2::new(rect.left() + 2.0, tick_y), Pos2::new(rect.right() - 2.0, tick_y)],
                                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 158, 44, 180)),
                                );
                                p.rect_stroke(
                                    rect,
                                    CornerRadius::same(2),
                                    Stroke::new(1.0, PANEL_BORDER),
                                    StrokeKind::Inside,
                                );
                                p.text(
                                    Pos2::new(rect.center().x, rect.top() + 9.0),
                                    Align2::CENTER_CENTER,
                                    format!("{lbl} {:.0}%", val * 100.0),
                                    FontId::monospace(9.5),
                                    TEXT_LIGHT,
                                );
                            });
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("INTERACTIVE STEM TEST TOGGLES (1–4 ACTIVE, 5–8 ACTS II–V)")
                            .font(FontId::monospace(9.0))
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal(|ui| {
                        let ch_colors = [
                            NEON_CYAN,
                            SODIUM_AMBER,
                            Color32::from_rgb(146, 108, 255),
                            ACID_MAGENTA,
                        ];
                        for ch in 0..4 {
                            let active = spec.channel_active[ch];
                            let cid = ChannelId::ALL[ch];
                            let col = ch_colors[ch];
                            let lbl = format!("{}:{}{}", ch + 1, cid.label(), if active { "" } else { " [M]" });
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(lbl)
                                            .font(FontId::monospace(9.0))
                                            .strong()
                                            .color(if active { BG_INK } else { TEXT_MUTED }),
                                    )
                                    .fill(if active { col } else { BG_SLATE })
                                    .min_size(EguiVec2::new(100.0, 22.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::ToggleChannel(ch));
                            }
                        }
                    });
                });
        });
}

fn draw_studio_2d_hotspot_tooltip(ctx: &Context, state: &UiState, screen_rect: Rect) {
    let Some(hov_id) = state.hovered_studio_hotspot else {
        return;
    };
    let Some(hs) = studio_2d_hotspots().iter().find(|h| h.id == hov_id) else {
        return;
    };
    let norm_rect = state.hovered_studio_rect.unwrap_or(hs.norm_rect);
    let w = screen_rect.width();
    let h = screen_rect.height();
    let cx = ((norm_rect[0] + norm_rect[2]) * 0.5 * w).clamp(150.0, (w - 150.0).max(150.0));
    let is_desk_hardware = matches!(
        hov_id,
        vector_render::StudioHotspotId::DrumMachine
            | vector_render::StudioHotspotId::LeadSynth
            | vector_render::StudioHotspotId::BassSynth
            | vector_render::StudioHotspotId::PadSynth
            | vector_render::StudioHotspotId::ReservedRacks
            | vector_render::StudioHotspotId::StudioMonitors
    );
    let top_y = if is_desk_hardware {
        (norm_rect[3] * h + 6.0).clamp(44.0, (h - 70.0).max(44.0))
    } else {
        (norm_rect[1] * h - 62.0).clamp(44.0, (h - 86.0).max(44.0))
    };

    Area::new(Id::unique("studio_2d_hotspot_tooltip"))
        .fade_in(false)
        .fixed_pos(Pos2::new(cx - 140.0, top_y))
        .order(Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 236))
                .stroke(Stroke::new(1.5, NEON_CYAN))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(260.0);
                    ui.label(
                        RichText::new(hs.label)
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.label(
                        RichText::new(hs.subtitle)
                            .font(FontId::monospace(9.0))
                            .color(TEXT_LIGHT),
                    );
                });
        });
}

fn draw_studio_status_toast(
    ctx: &Context,
    state: &mut UiState,
    screen_w: f32,
    screen_h: f32,
) {
    let Some((msg, is_ok)) = state.status_message.clone() else {
        return;
    };
    let border = if is_ok { NEON_CYAN } else { ACID_MAGENTA };
    Area::new(Id::unique("studio_2d_status_toast"))
        .fade_in(false)
        .fixed_pos(Pos2::new((screen_w * 0.5 - 230.0).max(12.0), (screen_h - 48.0).max(48.0)))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 238))
                .stroke(Stroke::new(1.2, border))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(msg)
                                .font(FontId::monospace(10.0))
                                .strong()
                                .color(border),
                        );
                        if ui.small_button("×").clicked() {
                            state.status_message = None;
                        }
                    });
                });
        });
}

fn draw_upgrades_popover(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    actions: &mut Vec<UiAction>,
) {
    let save = &state.save_profile;

    Area::new(Id::unique("studio_upgrades_popover"))
        .fade_in(false)
        .anchor(Align2::RIGHT_TOP, EguiVec2::new(-12.0, 42.0))
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 248))
                .stroke(Stroke::new(1.5, SODIUM_AMBER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(520.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "HARDWARE UPGRADES & JACKET PALETTES // ◆ {} SHARDS",
                                data.snapshot.signal_shards
                            ))
                            .font(FontId::monospace(10.5))
                            .strong()
                            .color(SODIUM_AMBER),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                state.daw.upgrades_popover_open = false;
                            }
                        });
                    });
                    ui.separator();

                    let rows = [
                        (
                            UpgradeKind::PreampHp,
                            "Preamp Health",
                            save.upgrades.preamp_hp_lv,
                            3u8,
                            format!("+25/lv Max HP ({:.0})", 100.0 + save.upgrades.max_hp_bonus()),
                        ),
                        (
                            UpgradeKind::Heatsink,
                            "Copper Cooling",
                            save.upgrades.heatsink_lv,
                            3,
                            format!(
                                "+20%/lv cooling ({:.0}%)",
                                save.upgrades.heat_cooling_mult() * 100.0
                            ),
                        ),
                        (
                            UpgradeKind::PsuHeadroom,
                            "Dual-Rail PSU",
                            save.upgrades.psu_lv,
                            3,
                            format!("+2/lv Polyphony (+{})", save.upgrades.polyphony_bonus()),
                        ),
                        (
                            UpgradeKind::ClockBuffer,
                            "Clock Buffer",
                            save.upgrades.clock_buffer_lv,
                            2,
                            format!(
                                "+{:.0}% Beat window",
                                save.upgrades.beat_window_bonus() * 100.0
                            ),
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
                        let affordable = !maxed && data.snapshot.signal_shards >= cost;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{name:<15} LV {lv}/{max_lv}"))
                                    .font(FontId::monospace(10.0))
                                    .color(TEXT_LIGHT),
                            );
                            ui.label(
                                RichText::new(desc)
                                    .font(FontId::monospace(9.5))
                                    .color(TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let lbl = if maxed {
                                        "MAXED".to_string()
                                    } else {
                                        format!("BUY ◆{cost}")
                                    };
                                    let btn = Button::new(
                                        RichText::new(lbl)
                                            .font(FontId::monospace(9.5))
                                            .strong()
                                            .color(if affordable { BG_INK } else { TEXT_MUTED }),
                                    )
                                    .fill(if affordable { SODIUM_AMBER } else { BG_SLATE })
                                    .min_size(EguiVec2::new(78.0, 20.0));
                                    if ui.add_enabled(affordable, btn).clicked() {
                                        actions.push(UiAction::BuyUpgrade(kind));
                                    }
                                },
                            );
                        });
                    }

                    ui.add_space(3.0);
                    ui.separator();
                    ui.label(
                        RichText::new("AOI JACKET & VISOR PALETTE")
                            .font(FontId::monospace(9.0))
                            .strong()
                            .color(NEON_CYAN),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = EguiVec2::new(5.0, 2.0);
                        for pal in AoiPaletteId::ALL {
                            let unlocked = save.unlocked_palettes.contains(&pal);
                            let selected = save.selected_palette == pal;
                            let [ar, ag, ab, _] = VisualPalette::parse_hex_rgba(pal.accent_hex());
                            let acc = Color32::from_rgb(ar, ag, ab);
                            let btn = Button::new(
                                RichText::new(pal.name())
                                    .font(FontId::monospace(9.0))
                                    .color(if selected {
                                        BG_INK
                                    } else if unlocked {
                                        acc
                                    } else {
                                        TEXT_MUTED
                                    }),
                            )
                            .fill(if selected { acc } else { BG_SLATE })
                            .stroke(Stroke::new(1.0, if selected { Color32::WHITE } else { PANEL_BORDER }));
                            let resp = ui.add_enabled(unlocked, btn);
                            if unlocked {
                                if resp.clicked() {
                                    actions.push(UiAction::SetPalette(pal));
                                }
                            } else {
                                resp.on_disabled_hover_text("Locked — clear Act I stages to unlock");
                            }
                        }
                    });
                });
        });
}

fn draw_onboarding_hint_strip(ctx: &Context, state: &mut UiState, screen_w: f32, y: f32) {
    Area::new(Id::unique("studio_daw_hint_strip"))
        .fade_in(false)
        .fixed_pos(Pos2::new(0.0, y))
        .order(Order::Middle)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 15, 24, 218))
                .stroke(Stroke::new(0.8, Color32::from_rgb(32, 42, 60)))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(Margin::symmetric(12, 2))
                .show(ui, |ui| {
                    ui.set_width((screen_w - 24.0).max(100.0));
                    ui.set_height(18.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(
                                "Paint your 4-bar beat (Space to preview)  →  Click 1–4 tracks to sculpt synths  →  Click ▶ LAUNCH STAGE",
                            )
                            .font(FontId::monospace(9.5))
                            .color(TEXT_LIGHT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("×")
                                            .font(FontId::monospace(10.0))
                                            .color(TEXT_MUTED),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .min_size(EguiVec2::new(18.0, 16.0)),
                                )
                                .clicked()
                            {
                                state.daw.hint_dismissed = true;
                            }
                        });
                    });
                });
        });
}

fn draw_bottom_daw_deck(
    ctx: &Context,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    screen_w: f32,
    daw_h: f32,
    actions: &mut Vec<UiAction>,
) {
    let slot = state.selected_slot.min(3);
    let mut edited_beat = state.save_profile.beat.clone();
    let mut beat_changed = false;

    Area::new(Id::unique("studio_daw_bottom_deck"))
        .fade_in(false)
        .anchor(Align2::LEFT_BOTTOM, EguiVec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(11, 13, 20, 246))
                .stroke(Stroke::new(1.5, PANEL_BORDER))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width((screen_w - 16.0).max(100.0));
                    ui.set_height((daw_h - 12.0).max(100.0));

                    // 1. Transport & 4-Bar Loop Bar (~36 px)
                    draw_transport_bar(
                        ui,
                        state,
                        data,
                        &mut edited_beat,
                        &mut beat_changed,
                        slot,
                        actions,
                    );

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // 2. Body: Left Track Column (195 px) + Main Editor Area
                    let body_h = (ui.available_height() - 2.0).max(200.0);
                    let track_col_w = 195.0;
                    let editor_w = (ui.available_width() - track_col_w - 10.0).max(400.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        // Left Track Column (top-down layout!)
                        ui.allocate_ui_with_layout(
                            EguiVec2::new(track_col_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(track_col_w);
                                draw_left_track_column(ui, state, data, &edited_beat, actions);
                            },
                        );

                        // Main Editor Area (top-down layout!)
                        ui.allocate_ui_with_layout(
                            EguiVec2::new(editor_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(editor_w);
                                match state.daw.track {
                                    DawTrack::Drums => {
                                        draw_drums_editor(
                                            ui,
                                            state,
                                            data,
                                            &mut edited_beat,
                                            &mut beat_changed,
                                            actions,
                                        );
                                    }
                                    DawTrack::Synth(active_slot) => {
                                        draw_synth_editor(
                                            ctx,
                                            ui,
                                            state,
                                            data,
                                            active_slot,
                                            actions,
                                        );
                                    }
                                }
                            },
                        );
                    });
                });
        });

    if beat_changed {
        actions.push(UiAction::SetBeatPattern(Box::new(edited_beat)));
    }
}

fn draw_transport_bar(
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    edited_beat: &mut BeatPattern,
    beat_changed: &mut bool,
    slot: usize,
    actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let preview_on = snap.studio_preview_playing;
    let cur_step_64 = (snap.beat_modifiers.current_step_64 as usize) % BEAT_TOTAL_STEPS;
    let cur_bar = cur_step_64 / STEPS_PER_BAR;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.set_height(28.0);

        // [ ▶ PLAY / ■ STOP ]
        let play_btn = Button::new(
            RichText::new(if preview_on { "■ STOP" } else { "▶ PLAY" })
                .font(FontId::monospace(10.5))
                .strong()
                .color(BG_INK),
        )
        .fill(if preview_on { ACID_MAGENTA } else { NEON_CYAN })
        .min_size(EguiVec2::new(76.0, 24.0));
        if ui
            .add(play_btn)
            .on_hover_text("Play / Stop 4-Bar Beat & Synth preview [Space]")
            .clicked()
        {
            actions.push(UiAction::SetStudioPreview(!preview_on, slot));
        }

        // BPM + DARK SCALE badge
        Frame::new()
            .fill(BG_SLATE)
            .stroke(Stroke::new(1.0, PANEL_BORDER))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{:.0} BPM · {}",
                        snap.clock.bpm,
                        data.active_scale.name().to_uppercase()
                    ))
                    .font(FontId::monospace(10.0))
                    .strong()
                    .color(TEXT_LIGHT),
                );
            });

        let drums_active = state.daw.track == DawTrack::Drums;
        let dim_col = |c: Color32| {
            if drums_active {
                c
            } else {
                Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 105)
            }
        };

        // [ 4-BAR | 1-BAR ] view toggle (Drum-specific)
        let is_4bar = state.daw.four_bar_view;
        if ui
            .add(
                Button::new(
                    RichText::new("4-BAR")
                        .font(FontId::monospace(9.5))
                        .strong()
                        .color(if is_4bar { dim_col(BG_INK) } else { dim_col(TEXT_LIGHT) }),
                )
                .fill(if is_4bar { dim_col(SODIUM_AMBER) } else { BG_SLATE })
                .min_size(EguiVec2::new(50.0, 24.0)),
            )
            .on_hover_text("4-Bar (64-step) drum overview")
            .clicked()
        {
            state.daw.four_bar_view = true;
        }
        if ui
            .add(
                Button::new(
                    RichText::new("1-BAR")
                        .font(FontId::monospace(9.5))
                        .strong()
                        .color(if !is_4bar { dim_col(BG_INK) } else { dim_col(TEXT_LIGHT) }),
                )
                .fill(if !is_4bar { dim_col(SODIUM_AMBER) } else { BG_SLATE })
                .min_size(EguiVec2::new(50.0, 24.0)),
            )
            .on_hover_text("1-Bar (16-step) drum zoom")
            .clicked()
        {
            state.daw.four_bar_view = false;
        }

        // Interactive 4-Bar Loop Strip (BAR 1..4 with mini activity dots + active bar highlight)
        for bar in 0..BEAT_BARS {
            let is_sel_bar = !is_4bar && state.daw.selected_bar == bar;
            let is_playing_bar = preview_on && cur_bar == bar;
            let (rect, resp) =
                ui.allocate_exact_size(EguiVec2::new(54.0, 24.0), Sense::click());
            let painter = ui.painter();
            let bg = if is_sel_bar {
                Color32::from_rgb(28, 56, 68)
            } else if is_playing_bar {
                Color32::from_rgb(32, 38, 56)
            } else {
                BG_SLATE
            };
            let border = if is_playing_bar {
                dim_col(NEON_CYAN)
            } else if is_sel_bar {
                dim_col(SODIUM_AMBER)
            } else {
                PANEL_BORDER
            };
            painter.rect_filled(rect, CornerRadius::same(2), bg);
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(if is_playing_bar || is_sel_bar { 1.3 } else { 1.0 }, border),
                StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(rect.center().x, rect.top() + 7.5),
                Align2::CENTER_CENTER,
                format!("BAR {}", bar + 1),
                FontId::monospace(8.0),
                if is_playing_bar {
                    dim_col(NEON_CYAN)
                } else if is_sel_bar {
                    dim_col(SODIUM_AMBER)
                } else {
                    dim_col(TEXT_LIGHT)
                },
            );

            // Mini activity dots for beats 1..4 inside this bar
            let bar_base = bar * STEPS_PER_BAR;
            for q in 0..4 {
                let mut any_hit = false;
                for s in 0..4 {
                    let abs_s = bar_base + q * 4 + s;
                    if DrumInstrument::ALL.iter().any(|d| edited_beat.get(*d, abs_s)) {
                        any_hit = true;
                        break;
                    }
                }
                let dot_x = rect.left() + 11.0 + q as f32 * 10.5;
                let dot_y = rect.bottom() - 5.5;
                painter.circle_filled(
                    Pos2::new(dot_x, dot_y),
                    2.2,
                    if any_hit {
                        dim_col(SODIUM_AMBER)
                    } else {
                        Color32::from_rgb(40, 48, 66)
                    },
                );
            }

            if resp.clicked() {
                state.daw.selected_bar = bar;
                state.daw.four_bar_view = false;
            }
        }

        // [DUP B1→ALL]
        let src_bar = if is_4bar { 0 } else { state.daw.selected_bar };
        if ui
            .add(
                Button::new(
                    RichText::new(format!("DUP B{}→ALL", src_bar + 1))
                        .font(FontId::monospace(9.5))
                        .color(dim_col(SODIUM_AMBER)),
                )
                .fill(BG_SLATE)
                .min_size(EguiVec2::new(86.0, 24.0)),
            )
            .on_hover_text("Duplicate source drum bar across all 4 bars")
            .clicked()
        {
            edited_beat.copy_bar_to_all(src_bar);
            *beat_changed = true;
        }

        // [GROOVES ▾] dropdown
        ComboBox::from_id_salt("daw_grooves_combo")
            .selected_text(
                RichText::new("GROOVES")
                    .font(FontId::monospace(9.5))
                    .color(TEXT_LIGHT),
            )
            .width(102.0)
            .show_ui(ui, |ui| {
                for (name, pat) in [
                    ("Berlin 4x4 Techno", BeatPattern::starter_berlin_4x4()),
                    ("Späti Electro Break", BeatPattern::starter_electro_syncopated()),
                    ("Substation Industrial", BeatPattern::starter_industrial_drive()),
                ] {
                    if ui
                        .selectable_label(edited_beat.name == pat.name, name)
                        .clicked()
                    {
                        *edited_beat = pat;
                        *beat_changed = true;
                    }
                }
            });

        // [CLEAR BEAT]
        if ui
            .add(
                Button::new(
                    RichText::new("CLEAR BEAT")
                        .font(FontId::monospace(9.5))
                        .color(dim_col(ACID_MAGENTA)),
                )
                .fill(BG_SLATE)
                .min_size(EguiVec2::new(76.0, 24.0)),
            )
            .on_hover_text("Clear all 4-bar Drum Beat steps")
            .clicked()
        {
            edited_beat.clear_all();
            *beat_changed = true;
        }

        // Right-aligned single-line GROOVE meter bar
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let pct = edited_beat.headroom_percent();
            let tier = edited_beat.groove_tier();
            let (col, lbl) = match tier {
                BeatGrooveTier::DeadAir => (SODIUM_AMBER, format!("GROOVE: DEAD AIR {:.0}% (55%)", pct)),
                BeatGrooveTier::LockedGroove => {
                    (NEON_CYAN, format!("GROOVE: LOCKED {:.0}% (100% BONUS)", pct))
                }
                BeatGrooveTier::ClippingMix => {
                    (ACID_MAGENTA, format!("GROOVE: CLIPPING {:.0}% (40%)", pct))
                }
            };
            let meter_w = ui.available_width().clamp(160.0, 250.0);
            let (rect, _) = ui.allocate_exact_size(EguiVec2::new(meter_w, 22.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(2), BG_INK);
            let sweet_l = rect.left() + rect.width() * 0.25;
            let sweet_r = rect.left() + rect.width() * 0.90;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(sweet_l, rect.top()), Pos2::new(sweet_r, rect.bottom())),
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 245, 212, 18),
            );
            let fill_w = rect.width() * (pct / 100.0).clamp(0.0, 1.0);
            if fill_w > 1.0 {
                let fill_rect =
                    Rect::from_min_max(rect.min, Pos2::new(rect.left() + fill_w, rect.max.y));
                painter.rect_filled(
                    fill_rect,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 165),
                );
                painter.line_segment(
                    [
                        Pos2::new(fill_rect.left(), fill_rect.top() + 0.75),
                        Pos2::new(fill_rect.right(), fill_rect.top() + 0.75),
                    ],
                    Stroke::new(1.5, col),
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.0, col),
                StrokeKind::Inside,
            );
            let g_font = FontId::monospace(9.0);
            painter.text(
                rect.center() + EguiVec2::new(1.0, 1.0),
                Align2::CENTER_CENTER,
                &lbl,
                g_font.clone(),
                BG_INK,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                lbl,
                g_font,
                Color32::WHITE,
            );
        });
    });
}

fn draw_left_track_column(
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    beat: &BeatPattern,
    actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let tel = data.telemetry;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;

        // DRUMS (4-BAR) track card
        let drums_sel = state.daw.track == DawTrack::Drums;
        let total_hits: u32 = DrumInstrument::ALL
            .iter()
            .filter(|d| state.save_profile.unlocked_drums.contains(d))
            .map(|d| beat.lanes[d.index()].count_ones())
            .sum();
        let drum_vu = if snap.studio_preview_playing
            && snap.beat_modifiers.last_fired_drums.iter().any(|&f| f)
        {
            0.85
        } else {
            tel.rms_level.clamp(0.0, 1.0)
        };

        let drum_card_h = 56.0;
        let (d_rect, d_resp) =
            ui.allocate_exact_size(EguiVec2::new(ui.available_width(), drum_card_h), Sense::click());
        {
            let painter = ui.painter();
            let fill = if drums_sel {
                Color32::from_rgb(28, 34, 48)
            } else {
                BG_SLATE
            };
            let stroke_col = if drums_sel { SODIUM_AMBER } else { PANEL_BORDER };
            painter.rect_filled(d_rect, CornerRadius::same(2), fill);
            painter.rect_stroke(
                d_rect,
                CornerRadius::same(2),
                Stroke::new(if drums_sel { 1.6 } else { 1.0 }, stroke_col),
                StrokeKind::Inside,
            );
            // Left amber accent strip
            painter.rect_filled(
                Rect::from_min_max(
                    d_rect.min,
                    Pos2::new(d_rect.left() + 5.0, d_rect.bottom()),
                ),
                CornerRadius::ZERO,
                SODIUM_AMBER,
            );
            painter.text(
                Pos2::new(d_rect.left() + 12.0, d_rect.top() + 14.0),
                Align2::LEFT_CENTER,
                "DRUMS (CH4 · 4-BAR)",
                FontId::monospace(10.0),
                if drums_sel { SODIUM_AMBER } else { TEXT_LIGHT },
            );
            painter.text(
                Pos2::new(d_rect.left() + 12.0, d_rect.top() + 30.0),
                Align2::LEFT_CENTER,
                format!("{} HITS · {} VOICES", total_hits, state.save_profile.unlocked_drums.len()),
                FontId::monospace(8.5),
                TEXT_MUTED,
            );
            // Mini VU bar
            let vu_rect = Rect::from_min_max(
                Pos2::new(d_rect.left() + 12.0, d_rect.bottom() - 10.0),
                Pos2::new(d_rect.right() - 8.0, d_rect.bottom() - 5.0),
            );
            painter.rect_filled(vu_rect, CornerRadius::same(1), BG_INK);
            if drum_vu > 0.01 {
                painter.rect_filled(
                    Rect::from_min_max(
                        vu_rect.min,
                        Pos2::new(vu_rect.left() + vu_rect.width() * drum_vu, vu_rect.max.y),
                    ),
                    CornerRadius::same(1),
                    SODIUM_AMBER,
                );
            }
        }
        if d_resp.clicked() {
            state.daw.track = DawTrack::Drums;
        }

        // 4 Synth Track Headers in canonical ChannelId order:
        // 1 LEAD · LMB (slot 1), 2 BASS · RMB (slot 0), 3 PADS · Q (slot 2), 4 PARRY · E (slot 3)
        let canonical_tracks = [
            (1usize, "1 LEAD · LMB", NEON_CYAN),
            (0usize, "2 BASS · RMB", SODIUM_AMBER),
            (2usize, "3 PADS · Q", Color32::from_rgb(146, 108, 255)),
            (3usize, "4 PARRY · E", ACID_MAGENTA),
        ];
        for (i, header_lbl, accent) in canonical_tracks {
            let hud_slot = &snap.rack_slots[i];
            let patch = &data.active_slots[i];
            let selected = state.daw.track == DawTrack::Synth(i);
            let roll = patch.sequencer.effective_piano_roll(patch.slot_type);
            let active_notes = roll.steps.iter().filter(|s| s.degree.is_some()).count();
            let vu = tel.slot_envelopes[i].clamp(0.0, 1.0);

            let card_h = 56.0;
            let (card_rect, card_resp) =
                ui.allocate_exact_size(EguiVec2::new(ui.available_width(), card_h), Sense::click());
            let play_btn_rect = Rect::from_min_size(
                Pos2::new(card_rect.right() - 28.0, card_rect.top() + 7.0),
                EguiVec2::new(22.0, 20.0),
            );
            let pointer_pos = ui.input(|inp| inp.pointer.interact_pos());
            let play_hovered = pointer_pos.is_some_and(|p| play_btn_rect.contains(p));

            {
                let painter = ui.painter();
                let fill = if selected {
                    Color32::from_rgb(24, 34, 48)
                } else {
                    BG_SLATE
                };
                painter.rect_filled(card_rect, CornerRadius::same(2), fill);
                painter.rect_stroke(
                    card_rect,
                    CornerRadius::same(2),
                    Stroke::new(if selected { 1.6 } else { 1.0 }, if selected { accent } else { PANEL_BORDER }),
                    StrokeKind::Inside,
                );
                // Left colored accent strip
                painter.rect_filled(
                    Rect::from_min_max(
                        card_rect.min,
                        Pos2::new(card_rect.left() + 5.0, card_rect.bottom()),
                    ),
                    CornerRadius::ZERO,
                    accent,
                );
                painter.text(
                    Pos2::new(card_rect.left() + 12.0, card_rect.top() + 13.0),
                    Align2::LEFT_CENTER,
                    header_lbl,
                    FontId::monospace(10.0),
                    if selected { accent } else { TEXT_LIGHT },
                );

                // Patch short name + active step count badge
                let short_name: String = pretty_patch_name(&hud_slot.patch_name)
                    .chars()
                    .take(15)
                    .collect();
                painter.text(
                    Pos2::new(card_rect.left() + 12.0, card_rect.top() + 29.0),
                    Align2::LEFT_CENTER,
                    format!("{short_name} · {active_notes}/16"),
                    FontId::monospace(8.5),
                    TEXT_MUTED,
                );

                // Live audio VU bar
                let vu_rect = Rect::from_min_max(
                    Pos2::new(card_rect.left() + 12.0, card_rect.bottom() - 10.0),
                    Pos2::new(card_rect.right() - 8.0, card_rect.bottom() - 5.0),
                );
                painter.rect_filled(vu_rect, CornerRadius::same(1), BG_INK);
                if vu > 0.01 {
                    painter.rect_filled(
                        Rect::from_min_max(
                            vu_rect.min,
                            Pos2::new(vu_rect.left() + vu_rect.width() * vu, vu_rect.max.y),
                        ),
                        CornerRadius::same(1),
                        accent,
                    );
                }

                // Compact [▶] audition button
                painter.rect_filled(
                    play_btn_rect,
                    CornerRadius::same(2),
                    if play_hovered { accent } else { BG_INK },
                );
                painter.rect_stroke(
                    play_btn_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0, accent),
                    StrokeKind::Inside,
                );
                painter.text(
                    play_btn_rect.center(),
                    Align2::CENTER_CENTER,
                    "▶",
                    FontId::monospace(9.5),
                    if play_hovered { BG_INK } else { accent },
                );
            }

            if card_resp.clicked() {
                if play_hovered {
                    actions.push(UiAction::FireSoundcheckSlot(i));
                } else {
                    state.daw.track = DawTrack::Synth(i);
                    state.selected_slot = i;
                    actions.push(UiAction::SelectSlot(i));
                }
            }
        }
    });
}

fn draw_drums_editor(
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    edited_beat: &mut BeatPattern,
    beat_changed: &mut bool,
    actions: &mut Vec<UiAction>,
) {
    let snap = data.snapshot;
    let unlocked_drums: Vec<DrumInstrument> = DrumInstrument::ALL
        .iter()
        .copied()
        .filter(|d| state.save_profile.unlocked_drums.contains(d))
        .collect();
    let locked_drums: Vec<DrumInstrument> = DrumInstrument::ALL
        .iter()
        .copied()
        .filter(|d| !state.save_profile.unlocked_drums.contains(d))
        .collect();

    if !unlocked_drums.contains(&state.daw.selected_drum_lane) {
        state.daw.selected_drum_lane = unlocked_drums
            .first()
            .copied()
            .unwrap_or(DrumInstrument::Kick);
    }

    let is_4bar = state.daw.four_bar_view;
    let num_steps = if is_4bar { BEAT_TOTAL_STEPS } else { STEPS_PER_BAR };
    let step_offset = if is_4bar {
        0
    } else {
        state.daw.selected_bar.min(BEAT_BARS - 1) * STEPS_PER_BAR
    };

    let subheader_w = 195.0;
    let matrix_w = (ui.available_width() - subheader_w - 8.0).max(320.0);
    let step_w = matrix_w / num_steps as f32;

    let cur_step_64 = (snap.beat_modifiers.current_step_64 as usize) % BEAT_TOTAL_STEPS;
    let cur_bar = cur_step_64 / STEPS_PER_BAR;
    let sub_step_frac = (snap.clock.beat_phase * 4.0).fract() as f32;

    let drawer_reserved = if locked_drums.is_empty() {
        0.0
    } else if state.daw.locked_drawer_open {
        104.0
    } else {
        26.0
    };
    let has_alt_trigger = edited_beat.lanes[DrumInstrument::Snare.index()] != 0
        || edited_beat.lanes[DrumInstrument::Clap909.index()] != 0
        || edited_beat.lanes[DrumInstrument::MetallicClank.index()] != 0;
    let hint_reserved = if has_alt_trigger { 0.0 } else { 18.0 };
    let stem_lane_h = 46.0;
    let ruler_h = 18.0;
    let rows_avail_h = (ui.available_height()
        - ruler_h
        - stem_lane_h
        - drawer_reserved
        - hint_reserved
        - 14.0)
        .max(110.0);
    let row_h = (rows_avail_h / unlocked_drums.len().max(1) as f32).clamp(28.0, 52.0);

    // Clear drag state when mouse button released
    let lmb_down = ui.input(|i| i.pointer.primary_down());
    let rmb_down = ui.input(|i| i.pointer.secondary_down());
    if !lmb_down && !rmb_down {
        state.daw.drag_paint = None;
        state.daw.stem_drag = None;
    }

    // 1. Beat / Bar Ruler directly above Step Matrix
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (lbl_r, _) = ui.allocate_exact_size(EguiVec2::new(subheader_w, ruler_h), Sense::hover());
        ui.painter().text(
            Pos2::new(lbl_r.left() + 6.0, lbl_r.center().y),
            Align2::LEFT_CENTER,
            if is_4bar {
                "DRUMS · Shift+Click: Vel"
            } else {
                "1-BAR · Shift+Click: Vel"
            },
            FontId::monospace(8.5),
            TEXT_MUTED,
        );

        let (ruler_r, _) = ui.allocate_exact_size(EguiVec2::new(matrix_w, ruler_h), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(ruler_r, CornerRadius::same(1), BG_INK);

        if is_4bar {
            for bar in 0..BEAT_BARS {
                for beat in 0..4 {
                    let s0 = bar * 16 + beat * 4;
                    let x0 = ruler_r.left() + s0 as f32 * step_w;
                    let bw = 4.0 * step_w;
                    let bg = if beat % 2 == 0 {
                        Color32::from_rgb(24, 30, 44)
                    } else {
                        Color32::from_rgb(16, 20, 30)
                    };
                    painter.rect_filled(
                        Rect::from_min_size(Pos2::new(x0, ruler_r.top()), EguiVec2::new(bw, ruler_h)),
                        CornerRadius::ZERO,
                        bg,
                    );
                    painter.text(
                        Pos2::new(x0 + 3.0, ruler_r.center().y),
                        Align2::LEFT_CENTER,
                        format!("{}.{}", bar + 1, beat + 1),
                        FontId::monospace(8.5),
                        if beat == 0 { SODIUM_AMBER } else { TEXT_MUTED },
                    );
                }
                if bar > 0 {
                    let bx = ruler_r.left() + (bar * 16) as f32 * step_w;
                    painter.line_segment(
                        [Pos2::new(bx, ruler_r.top()), Pos2::new(bx, ruler_r.bottom())],
                        Stroke::new(1.6, Color32::from_rgb(92, 110, 142)),
                    );
                }
            }
        } else {
            let bar_num = state.daw.selected_bar.min(BEAT_BARS - 1) + 1;
            for beat in 0..4 {
                let x0 = ruler_r.left() + (beat * 4) as f32 * step_w;
                let bw = 4.0 * step_w;
                let bg = if beat % 2 == 0 {
                    Color32::from_rgb(24, 30, 44)
                } else {
                    Color32::from_rgb(16, 20, 30)
                };
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, ruler_r.top()), EguiVec2::new(bw, ruler_h)),
                    CornerRadius::ZERO,
                    bg,
                );
                painter.text(
                    Pos2::new(x0 + 6.0, ruler_r.center().y),
                    Align2::LEFT_CENTER,
                    format!("BAR {bar_num} · BEAT {}", beat + 1),
                    FontId::monospace(9.0),
                    SODIUM_AMBER,
                );
            }
        }
    });

    // 2. Active Unlocked Drum Rows (scrollable only when many drums unlock)
    let scroll_max_h = (rows_avail_h).max(96.0);
    let mut matrix_left_right: Option<(f32, f32, f32, f32)> = None;

    let scroll_out = ScrollArea::vertical()
        .id_salt("daw_drums_rows_scroll")
        .max_height(scroll_max_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let lmb_just = ui.input(|i| i.pointer.primary_pressed());
            let rmb_just = ui.input(|i| i.pointer.secondary_pressed());
            let shift_held = ui.input(|i| i.modifiers.shift);
            let pointer_pos = ui.input(|i| i.pointer.interact_pos());

            for &inst in &unlocked_drums {
                let col = drum_color(inst);
                let idx = inst.index();
                let is_lane_sel = state.daw.selected_drum_lane == inst;
                let fired_now =
                    snap.studio_preview_playing && snap.beat_modifiers.last_fired_drums[idx];
                let muted = edited_beat.muted[idx];
                let soloed = edited_beat.soloed[idx];

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Sub-track header (195 px)
                    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(
                        EguiVec2::new(subheader_w, row_h - 2.0),
                        Sense::click(),
                    );
                    let m_rect = Rect::from_min_size(
                        Pos2::new(hdr_rect.right() - 44.0, hdr_rect.center().y - 9.0),
                        EguiVec2::new(19.0, 18.0),
                    );
                    let s_rect = Rect::from_min_size(
                        Pos2::new(hdr_rect.right() - 22.0, hdr_rect.center().y - 9.0),
                        EguiVec2::new(19.0, 18.0),
                    );
                    let m_hov = pointer_pos.is_some_and(|p| m_rect.contains(p));
                    let s_hov = pointer_pos.is_some_and(|p| s_rect.contains(p));

                    {
                        let p = ui.painter();
                        let bg = if is_lane_sel {
                            Color32::from_rgb(34, 44, 66)
                        } else {
                            BG_SLATE
                        };
                        p.rect_filled(hdr_rect, CornerRadius::same(2), bg);
                        p.rect_stroke(
                            hdr_rect,
                            CornerRadius::same(2),
                            Stroke::new(
                                if is_lane_sel { 1.4 } else { 0.8 },
                                if is_lane_sel { col } else { PANEL_BORDER },
                            ),
                            StrokeKind::Inside,
                        );
                        // Left color strip
                        p.rect_filled(
                            Rect::from_min_max(
                                hdr_rect.min,
                                Pos2::new(hdr_rect.left() + 4.0, hdr_rect.bottom()),
                            ),
                            CornerRadius::ZERO,
                            col,
                        );
                        // Live pulse LED
                        let led_c = Pos2::new(hdr_rect.left() + 12.0, hdr_rect.center().y - 5.0);
                        p.circle_filled(
                            led_c,
                            3.5,
                            if fired_now {
                                Color32::WHITE
                            } else {
                                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 80)
                            },
                        );
                        // Audition Pad label
                        p.text(
                            Pos2::new(hdr_rect.left() + 20.0, hdr_rect.center().y - 5.5),
                            Align2::LEFT_CENTER,
                            drum_audition_label(inst),
                            FontId::monospace(9.5),
                            if muted { TEXT_MUTED } else { col },
                        );
                        // Crisp 2-word buff badge
                        p.text(
                            Pos2::new(hdr_rect.left() + 20.0, hdr_rect.center().y + 7.0),
                            Align2::LEFT_CENTER,
                            drum_buff_badge(inst),
                            FontId::monospace(8.0),
                            TEXT_MUTED,
                        );

                        // [M] Mute button
                        p.rect_filled(
                            m_rect,
                            CornerRadius::same(2),
                            if muted { ACID_MAGENTA } else { BG_INK },
                        );
                        p.rect_stroke(
                            m_rect,
                            CornerRadius::same(2),
                            Stroke::new(0.8, if m_hov { Color32::WHITE } else { PANEL_BORDER }),
                            StrokeKind::Inside,
                        );
                        p.text(
                            m_rect.center(),
                            Align2::CENTER_CENTER,
                            "M",
                            FontId::monospace(8.5),
                            if muted { BG_INK } else { TEXT_LIGHT },
                        );

                        // [S] Solo button
                        p.rect_filled(
                            s_rect,
                            CornerRadius::same(2),
                            if soloed { SODIUM_AMBER } else { BG_INK },
                        );
                        p.rect_stroke(
                            s_rect,
                            CornerRadius::same(2),
                            Stroke::new(0.8, if s_hov { Color32::WHITE } else { PANEL_BORDER }),
                            StrokeKind::Inside,
                        );
                        p.text(
                            s_rect.center(),
                            Align2::CENTER_CENTER,
                            "S",
                            FontId::monospace(8.5),
                            if soloed { BG_INK } else { TEXT_LIGHT },
                        );
                    }

                    if hdr_resp.clicked() {
                        if m_hov {
                            edited_beat.muted[idx] = !edited_beat.muted[idx];
                            *beat_changed = true;
                        } else if s_hov {
                            edited_beat.soloed[idx] = !edited_beat.soloed[idx];
                            *beat_changed = true;
                        } else {
                            state.daw.selected_drum_lane = inst;
                            actions.push(UiAction::AuditionDrum(inst));
                        }
                    }
                    hdr_resp.on_hover_text(format!(
                        "{}: {} (Click to audition & edit Velocity Stems)",
                        inst.name(),
                        inst.gameplay_effect_desc()
                    ));

                    // Step Matrix row
                    let (row_rect, row_resp) = ui.allocate_exact_size(
                        EguiVec2::new(matrix_w, row_h - 2.0),
                        Sense::click_and_drag(),
                    );
                    if let Some((_, _, top_y, _)) = matrix_left_right {
                        matrix_left_right =
                            Some((row_rect.left(), row_rect.right(), top_y, row_rect.bottom()));
                    } else {
                        matrix_left_right = Some((
                            row_rect.left(),
                            row_rect.right(),
                            row_rect.top(),
                            row_rect.bottom(),
                        ));
                    }

                    // Click-and-drag painting on this row
                    if let Some(pos) = pointer_pos {
                        if row_rect.contains(pos) {
                            let local_step =
                                (((pos.x - row_rect.left()) / step_w).floor() as usize).min(num_steps - 1);
                            let abs_step = step_offset + local_step;

                            if (lmb_just || rmb_just) && (row_resp.hovered() || row_resp.clicked() || row_resp.dragged()) {
                                let erase = rmb_just;
                                let target = paint_drum_step_press(
                                    edited_beat,
                                    inst,
                                    abs_step,
                                    shift_held,
                                    erase,
                                );
                                state.daw.selected_drum_lane = inst;
                                state.daw.drag_paint = Some(DrumDragPaint {
                                    inst,
                                    target_vel: target,
                                    last_step: abs_step,
                                });
                                *beat_changed = true;
                                if target != StepVelocity::Off && lmb_just {
                                    actions.push(UiAction::AuditionDrum(inst));
                                }
                            } else if lmb_down || rmb_down {
                                if let Some(mut drag) = state.daw.drag_paint {
                                    if drag.inst == inst {
                                        let target = if rmb_down {
                                            StepVelocity::Off
                                        } else {
                                            drag.target_vel
                                        };
                                        let (s0, s1) = if drag.last_step <= abs_step {
                                            (drag.last_step, abs_step)
                                        } else {
                                            (abs_step, drag.last_step)
                                        };
                                        for s in s0..=s1 {
                                            if edited_beat.get_velocity(inst, s) != target {
                                                edited_beat.set_velocity(inst, s, target);
                                                *beat_changed = true;
                                            }
                                        }
                                        drag.last_step = abs_step;
                                        state.daw.drag_paint = Some(drag);
                                    }
                                }
                            }
                        }
                    }

                    // Draw alternating beat columns, steps with velocity heights, and bar dividers
                    let painter = ui.painter();
                    painter.rect_filled(row_rect, CornerRadius::same(1), Color32::from_rgb(13, 16, 26));
                    let beat_groups = num_steps / 4;
                    for bg_idx in 0..beat_groups {
                        let x0 = row_rect.left() + (bg_idx * 4) as f32 * step_w;
                        let bg_col = if bg_idx % 2 == 0 {
                            Color32::from_rgb(21, 26, 40)
                        } else {
                            Color32::from_rgb(14, 17, 28)
                        };
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(x0, row_rect.top()),
                                EguiVec2::new(4.0 * step_w, row_rect.height()),
                            ),
                            CornerRadius::ZERO,
                            bg_col,
                        );
                    }

                    for s in 0..num_steps {
                        let abs_s = step_offset + s;
                        let vel = edited_beat.get_velocity(inst, abs_s);
                        let sx0 = row_rect.left() + s as f32 * step_w + 1.0;
                        let sx1 = row_rect.left() + (s + 1) as f32 * step_w - 1.0;
                        let slot_r = Rect::from_min_max(
                            Pos2::new(sx0, row_rect.top() + 2.0),
                            Pos2::new(sx1, row_rect.bottom() - 2.0),
                        );

                        let is_play = snap.studio_preview_playing && cur_step_64 == abs_s;
                        let cell_stroke = if is_play {
                            Stroke::new(1.0, NEON_CYAN)
                        } else {
                            Stroke::new(0.5, Color32::from_rgb(32, 38, 54))
                        };
                        painter.rect_stroke(slot_r, CornerRadius::same(1), cell_stroke, StrokeKind::Inside);

                        let (h_frac, fill_col, neon_cap) = match vel {
                            StepVelocity::Off => (0.0, Color32::TRANSPARENT, false),
                            StepVelocity::Ghost => (
                                0.45,
                                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 125),
                                false,
                            ),
                            StepVelocity::Normal => (
                                0.78,
                                if is_play { Color32::WHITE } else { col },
                                false,
                            ),
                            StepVelocity::Accent => (
                                1.0,
                                if is_play { Color32::WHITE } else { col },
                                true,
                            ),
                        };

                        if h_frac > 0.0 {
                            let fill_h = slot_r.height() * h_frac;
                            let fill_r = Rect::from_min_max(
                                Pos2::new(slot_r.left() + 0.5, slot_r.bottom() - fill_h),
                                Pos2::new(slot_r.right() - 0.5, slot_r.bottom()),
                            );
                            let final_col = if muted {
                                Color32::from_rgba_unmultiplied(
                                    fill_col.r(),
                                    fill_col.g(),
                                    fill_col.b(),
                                    65,
                                )
                            } else {
                                fill_col
                            };
                            painter.rect_filled(fill_r, CornerRadius::same(1), final_col);
                            if neon_cap {
                                painter.line_segment(
                                    [
                                        Pos2::new(fill_r.left(), fill_r.top() + 1.0),
                                        Pos2::new(fill_r.right(), fill_r.top() + 1.0),
                                    ],
                                    Stroke::new(2.0, Color32::WHITE),
                                );
                            }
                        }
                    }

                    // Bold bar divider lines in 4-bar view
                    if is_4bar {
                        for bar in 1..BEAT_BARS {
                            let bx = row_rect.left() + (bar * 16) as f32 * step_w;
                            painter.line_segment(
                                [Pos2::new(bx, row_rect.top()), Pos2::new(bx, row_rect.bottom())],
                                Stroke::new(1.5, Color32::from_rgb(86, 102, 134)),
                            );
                        }
                    }
                });
            }
        });

    // Draw smooth continuous playhead clipped strictly to the drum matrix ScrollArea viewport
    if snap.studio_preview_playing {
        if let Some((left_x, _right_x, top_y, bot_y)) = matrix_left_right {
            let scroll_vp = scroll_out.inner_rect;
            let clamped_top = top_y.max(scroll_vp.top());
            let clamped_bot = bot_y.min(scroll_vp.bottom());
            let show_line = (is_4bar || cur_bar == state.daw.selected_bar.min(BEAT_BARS - 1))
                && clamped_bot > clamped_top;
            if show_line {
                let local_step = if is_4bar {
                    cur_step_64
                } else {
                    cur_step_64 % STEPS_PER_BAR
                };
                let px = left_x + (local_step as f32 + sub_step_frac) * step_w;
                let painter = ui.painter_at(scroll_vp);
                painter.line_segment(
                    [Pos2::new(px, clamped_top), Pos2::new(px, clamped_bot)],
                    Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 245, 212, 60)),
                );
                painter.line_segment(
                    [Pos2::new(px, clamped_top), Pos2::new(px, clamped_bot)],
                    Stroke::new(1.8, NEON_CYAN),
                );
            }
        }
    }

    ui.add_space(4.0);
    if !has_alt_trigger {
        ui.label(
            RichText::new("Tip: Add Snare/Clank for Stage 6+ alternating platforms")
                .font(FontId::monospace(8.5))
                .color(SODIUM_AMBER),
        );
    }

    // 3. Bottom Velocity Stem Lane (~44 px) for selected_drum_lane
    let sel_inst = state.daw.selected_drum_lane;
    let stem_col = drum_color(sel_inst);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (lbl_r, _) =
            ui.allocate_exact_size(EguiVec2::new(subheader_w, stem_lane_h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(lbl_r, CornerRadius::same(2), BG_INK);
        p.rect_stroke(
            lbl_r,
            CornerRadius::same(2),
            Stroke::new(0.8, PANEL_BORDER),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(lbl_r.left() + 8.0, lbl_r.center().y - 7.0),
            Align2::LEFT_CENTER,
            format!("VELOCITY · {}", sel_inst.short_label()),
            FontId::monospace(9.0),
            stem_col,
        );
        p.text(
            Pos2::new(lbl_r.left() + 8.0, lbl_r.center().y + 7.0),
            Align2::LEFT_CENTER,
            "Drag Stems · RMB Clear",
            FontId::monospace(8.0),
            TEXT_MUTED,
        );

        let (stem_r, stem_resp) =
            ui.allocate_exact_size(EguiVec2::new(matrix_w, stem_lane_h), Sense::click_and_drag());

        let lmb_just = ui.input(|i| i.pointer.primary_pressed());
        let lmb_down = ui.input(|i| i.pointer.primary_down());
        let rmb_down = ui.input(|i| i.pointer.secondary_down());
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());

        if let Some(pos) = pointer_pos {
            if stem_r.contains(pos) && (stem_resp.hovered() || stem_resp.dragged() || lmb_just || rmb_down) {
                let local_step =
                    (((pos.x - stem_r.left()) / step_w).floor() as usize).min(num_steps - 1);
                let abs_step = step_offset + local_step;
                let rel_y = ((stem_r.bottom() - pos.y) / stem_r.height().max(1.0)).clamp(0.0, 1.0);
                let target_vel = if rmb_down {
                    StepVelocity::Off
                } else {
                    velocity_from_stem_y(rel_y)
                };

                if lmb_just || rmb_down {
                    edited_beat.set_velocity(sel_inst, abs_step, target_vel);
                    state.daw.stem_drag = Some(StemDragState {
                        last_step: abs_step,
                    });
                    *beat_changed = true;
                } else if lmb_down {
                    if let Some(mut sd) = state.daw.stem_drag {
                        let (s0, s1) = if sd.last_step <= abs_step {
                            (sd.last_step, abs_step)
                        } else {
                            (abs_step, sd.last_step)
                        };
                        for s in s0..=s1 {
                            edited_beat.set_velocity(sel_inst, s, target_vel);
                        }
                        sd.last_step = abs_step;
                        state.daw.stem_drag = Some(sd);
                        *beat_changed = true;
                    }
                }
            }
        }

        let painter = ui.painter();
        painter.rect_filled(stem_r, CornerRadius::same(1), BG_INK);
        // 3 subtle horizontal velocity guide lines (GHOST / NORM / ACC) + tiny right-edge labels
        for (h_frac, tier_lbl) in [(0.38_f32, "GHOST"), (0.72_f32, "NORM"), (1.0_f32, "ACC")] {
            let gy = stem_r.bottom() - 3.0 - (stem_r.height() - 6.0) * h_frac;
            painter.line_segment(
                [Pos2::new(stem_r.left() + 1.0, gy), Pos2::new(stem_r.right() - 1.0, gy)],
                Stroke::new(0.8, Color32::from_rgba_unmultiplied(138, 150, 174, 38)),
            );
            painter.text(
                Pos2::new(stem_r.right() - 3.0, gy + 4.0),
                Align2::RIGHT_CENTER,
                tier_lbl,
                FontId::monospace(6.8),
                Color32::from_rgba_unmultiplied(138, 150, 174, 130),
            );
        }
        painter.rect_stroke(
            stem_r,
            CornerRadius::same(1),
            Stroke::new(0.8, PANEL_BORDER),
            StrokeKind::Inside,
        );
        for s in 0..num_steps {
            let abs_s = step_offset + s;
            let vel = edited_beat.get_velocity(sel_inst, abs_s);
            let cx = stem_r.left() + (s as f32 + 0.5) * step_w;
            let h_frac = match vel {
                StepVelocity::Off => 0.0,
                StepVelocity::Ghost => 0.38,
                StepVelocity::Normal => 0.72,
                StepVelocity::Accent => 1.0,
            };
            if h_frac > 0.0 {
                let top = stem_r.bottom() - 3.0 - (stem_r.height() - 6.0) * h_frac;
                painter.line_segment(
                    [Pos2::new(cx, stem_r.bottom() - 3.0), Pos2::new(cx, top)],
                    Stroke::new((step_w * 0.35).clamp(2.0, 5.0), stem_col),
                );
                painter.circle_filled(
                    Pos2::new(cx, top),
                    if vel == StepVelocity::Accent { 2.8 } else { 2.0 },
                    if vel == StepVelocity::Accent {
                        Color32::WHITE
                    } else {
                        stem_col
                    },
                );
            } else {
                painter.circle_filled(
                    Pos2::new(cx, stem_r.bottom() - 3.5),
                    1.2,
                    Color32::from_rgb(44, 52, 72),
                );
            }
        }
        if is_4bar {
            for bar in 1..BEAT_BARS {
                let bx = stem_r.left() + (bar * 16) as f32 * step_w;
                painter.line_segment(
                    [Pos2::new(bx, stem_r.top()), Pos2::new(bx, stem_r.bottom())],
                    Stroke::new(1.4, Color32::from_rgb(76, 90, 120)),
                );
            }
        }
        if snap.studio_preview_playing
            && (is_4bar || cur_bar == state.daw.selected_bar.min(BEAT_BARS - 1))
        {
            let local_step = if is_4bar {
                cur_step_64
            } else {
                cur_step_64 % STEPS_PER_BAR
            };
            let px = stem_r.left() + (local_step as f32 + sub_step_frac) * step_w;
            painter.line_segment(
                [Pos2::new(px, stem_r.top()), Pos2::new(px, stem_r.bottom())],
                Stroke::new(1.6, NEON_CYAN),
            );
        }
    });

    // 4. Collapsed Locked-Drum Drawer at very bottom (only if locked drums > 0)
    if !locked_drums.is_empty() {
        ui.add_space(4.0);
        let arrow = if state.daw.locked_drawer_open { "▴" } else { "▾" };
        let drawer_lbl = format!(
            "+{} Drum Sounds Locked (Clear Stages 1-7)  [{arrow}]",
            locked_drums.len()
        );
        if ui
            .add(
                Button::new(
                    RichText::new(drawer_lbl)
                        .font(FontId::monospace(9.0))
                        .color(TEXT_MUTED),
                )
                .fill(BG_INK)
                .stroke(Stroke::new(0.8, PANEL_BORDER))
                .min_size(EguiVec2::new(ui.available_width(), 22.0)),
            )
            .clicked()
        {
            state.daw.locked_drawer_open = !state.daw.locked_drawer_open;
        }
        if state.daw.locked_drawer_open {
            ScrollArea::vertical()
                .id_salt("daw_locked_drums_scroll")
                .max_height(72.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = EguiVec2::new(8.0, 4.0);
                        for inst in locked_drums {
                            let st = drum_unlock_stage(inst).unwrap_or(1);
                            Frame::new()
                                .fill(BG_SLATE)
                                .stroke(Stroke::new(0.8, PANEL_BORDER))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(6, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "S{st} · {} ({})",
                                            inst.name(),
                                            drum_buff_badge(inst)
                                        ))
                                        .font(FontId::monospace(8.5))
                                        .color(TEXT_MUTED),
                                    );
                                });
                        }
                    });
                });
        }
    }
}

fn draw_synth_editor(
    ctx: &Context,
    ui: &mut Ui,
    state: &mut UiState,
    data: &UiFrameData<'_>,
    slot: usize,
    actions: &mut Vec<UiAction>,
) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let roll_w = (total_w * 0.56).max(340.0);
    let device_w = (total_w - roll_w - 8.0).max(300.0);

    let patch = data.active_slots[slot].clone();
    let mut edited = patch.clone();
    let mut changed = false;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // Left (~56%): Spacious 4-Beat × 2-Octave Dark-Scale Piano Roll
        ui.allocate_ui_with_layout(
            EguiVec2::new(roll_w, total_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(roll_w);
                draw_piano_roll_panel(
                    ui,
                    &mut state.daw.piano_roll,
                    slot,
                    &edited,
                    data.root_midi,
                    data.active_scale,
                    data.snapshot,
                    actions,
                );
            },
        );

        // Right (~44%): Bitwig-Style Base Synth Device Strip
        ui.allocate_ui_with_layout(
            EguiVec2::new(device_w, total_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(device_w);
                Frame::new()
                    .fill(BG_SLATE)
                    .stroke(Stroke::new(1.0, PANEL_BORDER))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(device_w - 18.0);
                        ui.set_height(total_h - 14.0);

                    let slot_titles = ["2 BASS", "1 LEAD", "3 PADS", "4 PARRY"];
                    let slot_accent = match slot {
                        1 => NEON_CYAN,
                        0 => SODIUM_AMBER,
                        2 => Color32::from_rgb(146, 108, 255),
                        _ => ACID_MAGENTA,
                    };

                    // Top bar: Slot title + pretty patch name + ACT I · NO FX + [▶ TEST (T)] + [PRESET ▾] + [SHARE ▾]
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} · {}",
                                    slot_titles[slot],
                                    pretty_patch_name(&edited.patch_name)
                                ))
                                .font(FontId::monospace(9.5))
                                .strong()
                                .color(slot_accent),
                            )
                            .truncate(),
                        );
                        Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(0.8, SODIUM_AMBER))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(4, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("ACT I · NO FX")
                                        .font(FontId::monospace(7.5))
                                        .color(SODIUM_AMBER),
                                );
                            })
                            .response
                            .on_hover_text("Act I Base Synthesis: FX slots unlock in Act II");

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let share_open = state.daw.share_popover_open;
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("SHARE ▾")
                                            .font(FontId::monospace(8.5))
                                            .color(if share_open { BG_INK } else { TEXT_LIGHT }),
                                    )
                                    .fill(if share_open { NEON_CYAN } else { BG_INK })
                                    .min_size(EguiVec2::new(52.0, 20.0)),
                                )
                                .clicked()
                            {
                                state.daw.share_popover_open = !state.daw.share_popover_open;
                            }

                            ComboBox::from_id_salt(("daw_preset_combo", slot))
                                .selected_text(
                                    RichText::new("PRESET")
                                        .font(FontId::monospace(8.5))
                                        .color(TEXT_LIGHT),
                                )
                                .width(66.0)
                                .show_ui(ui, |ui| {
                                    let base_patch =
                                        PatchCartridge::starter_act1_base_rack()[slot].clone();
                                    if ui
                                        .selectable_label(
                                            edited.patch_name == base_patch.patch_name,
                                            format!(
                                                "Base: {}",
                                                pretty_patch_name(&base_patch.patch_name)
                                            ),
                                        )
                                        .clicked()
                                    {
                                        edited = base_patch;
                                        edited.strip_fx_for_act1();
                                        changed = true;
                                    }
                                    if !data.inventory.is_empty() {
                                        ui.separator();
                                        let mut seen: Vec<String> = Vec::new();
                                        for cart in data.inventory {
                                            if seen.contains(&cart.patch_name) {
                                                continue;
                                            }
                                            seen.push(cart.patch_name.clone());
                                            let SynthEngine::Subtractive { osc1, osc2, .. } =
                                                &cart.engine;
                                            let unlocked = state
                                                .save_profile
                                                .unlocked_oscs
                                                .contains(&osc1.waveform.kind())
                                                && state
                                                    .save_profile
                                                    .unlocked_oscs
                                                    .contains(&osc2.waveform.kind());
                                            let lbl = if unlocked {
                                                pretty_patch_name(&cart.patch_name)
                                            } else {
                                                format!(
                                                    "{} (LOCKED)",
                                                    pretty_patch_name(&cart.patch_name)
                                                )
                                            };
                                            if ui
                                                .add_enabled(
                                                    unlocked,
                                                    Button::selectable(
                                                        edited.patch_name == cart.patch_name,
                                                        lbl,
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                edited = cart.clone();
                                                edited.strip_fx_for_act1();
                                                changed = true;
                                            }
                                        }
                                    }
                                });

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("▶ TEST (T)")
                                            .font(FontId::monospace(8.5))
                                            .strong()
                                            .color(BG_INK),
                                    )
                                    .fill(SODIUM_AMBER)
                                    .min_size(EguiVec2::new(66.0, 20.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::FireSoundcheckSlot(slot));
                            }
                        });
                    });

                    // Inline Share Base64 popover strip when toggled open
                    if state.daw.share_popover_open {
                        ui.add_space(3.0);
                        Frame::new()
                            .fill(BG_INK)
                            .stroke(Stroke::new(1.0, NEON_CYAN))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui.button("COPY B64").clicked() {
                                        match edited.to_base64_string() {
                                            Ok(b64) => {
                                                ctx.copy_text(b64);
                                                state.set_status("Copied Base64 patch.", true);
                                            }
                                            Err(err) => state.set_status(err, false),
                                        }
                                    }
                                    if ui.button("IMPORT").clicked()
                                        && !state.import_base64_input.trim().is_empty()
                                    {
                                        actions.push(UiAction::ImportBase64(
                                            slot,
                                            state.import_base64_input.clone(),
                                        ));
                                    }
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut state.import_base64_input)
                                            .desired_width(170.0)
                                            .hint_text("Paste .patch.ron Base64..."),
                                    );
                                    state.text_edit_focused = te.has_focus();
                                });
                                if let Some((msg, ok)) = &state.status_message {
                                    ui.label(
                                        RichText::new(msg)
                                            .font(FontId::monospace(8.5))
                                            .color(if *ok { NEON_CYAN } else { ACID_MAGENTA }),
                                    );
                                }
                            });
                    }

                    ui.add_space(4.0);

                    let SynthEngine::Subtractive {
                        osc1,
                        osc2,
                        filter,
                        envelope,
                        lfo,
                        ..
                    } = &mut edited.engine;

                    // Oscillator selectors: OSC 1 + OSC 2 + MIX + LFO target
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        changed |= draw_act1_osc_selector(
                            ui,
                            "OSC1",
                            osc1,
                            &state.save_profile.unlocked_oscs,
                        );
                        changed |= draw_act1_osc_selector(
                            ui,
                            "OSC2",
                            osc2,
                            &state.save_profile.unlocked_oscs,
                        );
                        ui.label(
                            RichText::new("MIX")
                                .font(FontId::monospace(9.0))
                                .color(TEXT_MUTED),
                        );
                        ui.spacing_mut().slider_width = 56.0;
                        changed |= ui
                            .add(Slider::new(&mut osc2.mix, 0.0..=1.2).show_value(false))
                            .changed();
                    });

                    ui.add_space(4.0);

                    // 8 Spacious Rotary Knobs in 2 clean rows of 4 (diameter = 36 px / radius = 18 px)
                    let knob_d = 36.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        changed |= rotary_knob(
                            ui,
                            ("daw_cut", slot),
                            "CUTOFF",
                            &mut filter.cutoff_hz,
                            80.0..=6000.0,
                            1600.0,
                            "Hz",
                            NEON_CYAN,
                            knob_d,
                            true,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_res", slot),
                            "RESO Q",
                            &mut filter.resonance_q,
                            0.0..=0.92,
                            0.45,
                            "",
                            ACID_MAGENTA,
                            knob_d,
                            false,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_det", slot),
                            "DETUNE",
                            &mut osc2.detune_cents,
                            -50.0..=50.0,
                            5.0,
                            "c",
                            SODIUM_AMBER,
                            knob_d,
                            false,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_lfo", slot),
                            "LFO AMT",
                            &mut lfo.depth,
                            0.0..=1.0,
                            0.15,
                            "%",
                            ACID_MAGENTA,
                            knob_d,
                            false,
                        )
                        .changed();

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("LFO TGT")
                                    .font(FontId::monospace(8.0))
                                    .color(TEXT_MUTED),
                            );
                            for (tgt, lbl) in [
                                (LfoTarget::FilterCutoff, "CUT"),
                                (LfoTarget::PulseWidth, "PWM"),
                                (LfoTarget::PitchCents, "PIT"),
                                (LfoTarget::Amp, "AMP"),
                            ] {
                                if ui
                                    .selectable_label(
                                        lfo.target == tgt,
                                        RichText::new(lbl).font(FontId::monospace(8.0)),
                                    )
                                    .clicked()
                                {
                                    lfo.target = tgt;
                                    changed = true;
                                }
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        changed |= rotary_knob(
                            ui,
                            ("daw_att", slot),
                            "ATTACK",
                            &mut envelope.attack_ms,
                            0.5..=320.0,
                            5.0,
                            "ms",
                            SODIUM_AMBER,
                            knob_d,
                            true,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_dec", slot),
                            "DECAY",
                            &mut envelope.decay_ms,
                            20.0..=800.0,
                            180.0,
                            "ms",
                            NEON_CYAN,
                            knob_d,
                            false,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_sus", slot),
                            "SUSTAIN",
                            &mut envelope.sustain_level,
                            0.0..=1.0,
                            0.25,
                            "%",
                            NEON_CYAN,
                            knob_d,
                            false,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_rel", slot),
                            "RELEASE",
                            &mut envelope.release_ms,
                            20.0..=2500.0,
                            65.0,
                            "ms",
                            NEON_CYAN,
                            knob_d,
                            true,
                        )
                        .changed();
                        changed |= rotary_knob(
                            ui,
                            ("daw_lfo_rate", slot),
                            "LFO RATE",
                            &mut lfo.rate_hz,
                            0.2..=12.0,
                            2.0,
                            "Hz",
                            ACID_MAGENTA,
                            knob_d,
                            true,
                        )
                        .changed();
                    });

                    ui.add_space(4.0);

                    // Live mini 4P Ladder Filter + ADSR curves side-by-side (~44 px tall)
                    let curve_w = ((ui.available_width() - 8.0) * 0.5).max(110.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        draw_filter_curve(ui, filter.cutoff_hz, filter.resonance_q, curve_w, 44.0);
                        draw_adsr_curve(ui, envelope, curve_w, 44.0);
                    });

                    ui.add_space(4.0);

                    // 4 Clean Combat Impact Bars: DAMAGE, RANGE, GATE /32, HEAT
                    let stats = CompiledPatchStats::compile_act1(&edited);
                    let bar_w = ((ui.available_width() - 10.0) * 0.5).max(110.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        draw_impact_bar(
                            ui,
                            bar_w,
                            "DAMAGE",
                            format!("{:.0}", stats.base_damage),
                            (stats.base_damage / 60.0).clamp(0.0, 1.0),
                            NEON_CYAN,
                        );
                        draw_impact_bar(
                            ui,
                            bar_w,
                            "RANGE",
                            format!("{:.1}m", stats.range),
                            (stats.range / 12.0).clamp(0.0, 1.0),
                            TEXT_LIGHT,
                        );
                    });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let gate_col = if stats.threshold_power >= 32.0 {
                            NEON_CYAN
                        } else {
                            SODIUM_AMBER
                        };
                        draw_impact_bar(
                            ui,
                            bar_w,
                            "GATE PWR",
                            format!("{:.0}/32", stats.threshold_power),
                            (stats.threshold_power / 48.0).clamp(0.0, 1.0),
                            gate_col,
                        );
                        draw_impact_bar(
                            ui,
                            bar_w,
                            "HEAT",
                            format!("{:.1}", stats.voice_heat_per_shot),
                            (stats.voice_heat_per_shot / 24.0).clamp(0.0, 1.0),
                            ACID_MAGENTA,
                        );
                    });
                });
        });
    });

    if changed {
        edited.strip_fx_for_act1();
        actions.push(UiAction::ApplyPatch(slot, Box::new(edited)));
    }
}

fn draw_impact_bar(
    ui: &mut Ui,
    width: f32,
    label: &str,
    value_str: String,
    frac: f32,
    color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(width, 16.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(1), BG_INK);
    let fill_w = rect.width() * frac.clamp(0.0, 1.0);
    if fill_w > 1.0 {
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.left() + fill_w, rect.max.y)),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 120),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(1),
        Stroke::new(0.8, PANEL_BORDER),
        StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.left() + 5.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(8.5),
        TEXT_MUTED,
    );
    painter.text(
        Pos2::new(rect.right() - 5.0, rect.center().y),
        Align2::RIGHT_CENTER,
        value_str,
        FontId::monospace(9.0),
        color,
    );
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
            .font(FontId::monospace(9.0))
            .strong()
            .color(SODIUM_AMBER),
    );
    ComboBox::from_id_salt(format!("daw_act1_osc_{label}"))
        .selected_text(
            RichText::new(cur_kind.name())
                .font(FontId::monospace(9.5))
                .color(NEON_CYAN),
        )
        .width(104.0)
        .show_ui(ui, |ui| {
            for kind in WaveformKind::ALL {
                let unlocked = unlocked_oscs.contains(&kind);
                let txt = if unlocked {
                    kind.name().to_string()
                } else {
                    format!("LOCKED · {}", kind.name())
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
