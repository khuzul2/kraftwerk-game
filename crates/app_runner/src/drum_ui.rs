//! 4-Bar × 16-Step (64-step) Berlin Drum Machine Console UI (`drum_ui.rs`).

use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use engine_core::RenderSnapshot;
use game_data::{
    BeatGrooveTier, BeatPattern, DrumInstrument, VisualPalette, BEAT_BARS, STEPS_PER_BAR,
};

use crate::ui::{
    ACID_MAGENTA, BG_INK, BG_SLATE, NEON_CYAN, PANEL_BORDER, SODIUM_AMBER, TEXT_LIGHT, TEXT_MUTED,
    UiAction,
};

/// Persistent UI state for the 4-bar Drum Machine console.
#[derive(Debug, Clone, Default)]
pub struct DrumUiState {
    pub selected_bar: usize,
}

fn drum_short_badge(inst: DrumInstrument) -> &'static str {
    match inst {
        DrumInstrument::Kick => "KICK",
        DrumInstrument::Snare => "SNR",
        DrumInstrument::ClosedHat => "CHH",
        DrumInstrument::OpenHat => "OHH",
        DrumInstrument::Rimshot => "RIM",
        DrumInstrument::Cowbell808 => "COWB",
        DrumInstrument::Clap909 => "CLAP",
        DrumInstrument::RideCymbal => "RIDE",
        DrumInstrument::CrashCymbal => "CRSH",
        DrumInstrument::MetallicClank => "CLNK",
        DrumInstrument::SubTom808 => "TOM",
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

fn drum_color(inst: DrumInstrument) -> Color32 {
    let [r, g, b, a] = VisualPalette::parse_hex_rgba(inst.color_hex());
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Renders the 4-Bar × 16-Step Berlin Drum Machine Console inside Studio Tab 1.
pub fn draw_drum_machine_panel(
    ui: &mut Ui,
    beat: &BeatPattern,
    drum_state: &mut DrumUiState,
    snapshot: &RenderSnapshot,
    unlocked_drums: &[DrumInstrument],
    selected_slot: usize,
    actions: &mut Vec<UiAction>,
) {
    drum_state.selected_bar = drum_state.selected_bar.min(BEAT_BARS - 1);
    let mut edited = beat.clone();
    let mut changed = false;

    // Top bar: Bar selectors + Preview + Utilities
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for bar in 0..BEAT_BARS {
            let active = drum_state.selected_bar == bar;
            let btn = Button::new(
                RichText::new(format!("BAR {}", bar + 1))
                    .font(FontId::monospace(10.5))
                    .strong()
                    .color(if active { BG_INK } else { TEXT_LIGHT }),
            )
            .fill(if active { NEON_CYAN } else { BG_SLATE })
            .min_size(Vec2::new(50.0, 22.0));
            if ui.add(btn).clicked() {
                drum_state.selected_bar = bar;
            }
        }

        ui.add_space(6.0);
        let preview_on = snapshot.studio_preview_playing;
        let preview_lbl = if preview_on {
            "■ STOP"
        } else {
            "▶ PLAY BEAT PREVIEW"
        };
        let preview_btn = Button::new(
            RichText::new(preview_lbl)
                .font(FontId::monospace(10.5))
                .strong()
                .color(BG_INK),
        )
        .fill(if preview_on { ACID_MAGENTA } else { NEON_CYAN })
        .min_size(Vec2::new(136.0, 22.0));
        if ui.add(preview_btn).clicked() {
            actions.push(UiAction::SetStudioPreview(!preview_on, selected_slot));
        }

        if ui
            .add(
                Button::new(
                    RichText::new("COPY BAR → ALL")
                        .font(FontId::monospace(10.0))
                        .color(SODIUM_AMBER),
                )
                .fill(BG_SLATE)
                .min_size(Vec2::new(102.0, 22.0)),
            )
            .clicked()
        {
            edited.copy_bar_to_all(drum_state.selected_bar);
            changed = true;
        }

        if ui
            .add(
                Button::new(
                    RichText::new("CLEAR")
                        .font(FontId::monospace(10.0))
                        .color(ACID_MAGENTA),
                )
                .fill(BG_SLATE)
                .min_size(Vec2::new(52.0, 22.0)),
            )
            .clicked()
        {
            edited.clear_all();
            changed = true;
        }
    });

    ui.add_space(4.0);
    // Starter Berlin groove presets + Beat Headroom meter
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("GROOVES:")
                .font(FontId::monospace(10.0))
                .color(TEXT_MUTED),
        );
        let presets = [
            ("Berlin 4x4", BeatPattern::starter_berlin_4x4()),
            ("Electro Sync", BeatPattern::starter_electro_syncopated()),
            ("Industrial", BeatPattern::starter_industrial_drive()),
        ];
        for (name, pat) in presets {
            let active = edited.name == pat.name;
            let btn = Button::new(
                RichText::new(name)
                    .font(FontId::monospace(10.0))
                    .color(if active { BG_INK } else { TEXT_LIGHT }),
            )
            .fill(if active { SODIUM_AMBER } else { BG_SLATE })
            .min_size(Vec2::new(82.0, 20.0));
            if ui.add(btn).clicked() {
                edited = pat;
                changed = true;
            }
        }
    });

    // Live Beat Headroom meter (0..100%)
    ui.add_space(4.0);
    let headroom_pct = edited.headroom_percent();
    let tier = edited.groove_tier();
    let (tier_col, tier_desc) = match tier {
        BeatGrooveTier::DeadAir => (SODIUM_AMBER, "DEAD AIR — 55% MOD"),
        BeatGrooveTier::LockedGroove => (NEON_CYAN, "LOCKED GROOVE — 100% BONUS"),
        BeatGrooveTier::ClippingMix => (ACID_MAGENTA, "CLIPPING MIX — 40% PENALTY"),
    };

    Frame::new()
        .fill(BG_INK)
        .stroke(Stroke::new(1.0, tier_col))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("BEAT HEADROOM {:.0}%", headroom_pct))
                        .font(FontId::monospace(10.5))
                        .strong()
                        .color(tier_col),
                );
                ui.separator();
                ui.label(
                    RichText::new(tier_desc)
                        .font(FontId::monospace(10.5))
                        .strong()
                        .color(tier_col),
                );
            });
            let bar_w = (ui.available_width() - 4.0).max(200.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 10.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(1), BG_SLATE);

            // Sweet spot zone (25%..90%) subtle guide
            let sweet_l = rect.left() + rect.width() * 0.25;
            let sweet_r = rect.left() + rect.width() * 0.90;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(sweet_l, rect.top()), Pos2::new(sweet_r, rect.bottom())),
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 245, 212, 22),
            );

            let fill_w = rect.width() * (headroom_pct / 100.0).clamp(0.0, 1.0);
            if fill_w > 1.0 {
                painter.rect_filled(
                    Rect::from_min_max(rect.min, Pos2::new(rect.left() + fill_w, rect.max.y)),
                    CornerRadius::same(1),
                    tier_col,
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(1),
                Stroke::new(1.0, PANEL_BORDER),
                StrokeKind::Inside,
            );
        });

    ui.add_space(6.0);

    // Determine active playing step if inside selected bar
    let active_step_in_bar = if snapshot.studio_preview_playing {
        let s64 = (snapshot.beat_modifiers.current_step_64 as usize) % (BEAT_BARS * STEPS_PER_BAR);
        let cur_bar = s64 / STEPS_PER_BAR;
        if cur_bar == drum_state.selected_bar {
            Some(s64 % STEPS_PER_BAR)
        } else {
            None
        }
    } else {
        None
    };

    let pad_w = 24.0;
    let pad_h = 20.0;
    let pad_gap = 2.0;

    // Step Header: 1 2 3 4 | 5 6 7 8 | 9 10 11 12 | 13 14 15 16
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = pad_gap;
        let (hdr_spacer, _) = ui.allocate_exact_size(Vec2::new(72.0, 14.0), Sense::hover());
        ui.painter().text(
            hdr_spacer.left_center(),
            Align2::LEFT_CENTER,
            format!("BAR {}/4", drum_state.selected_bar + 1),
            FontId::monospace(9.5),
            SODIUM_AMBER,
        );
        for step in 0..STEPS_PER_BAR {
            if step > 0 && step % 4 == 0 {
                ui.add_space(4.0);
            }
            let is_play = active_step_in_bar == Some(step);
            let is_beat = step % 4 == 0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(pad_w, 14.0), Sense::hover());
            if is_play {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(1), NEON_CYAN);
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("{}", step + 1),
                FontId::monospace(9.0),
                if is_play {
                    BG_INK
                } else if is_beat {
                    SODIUM_AMBER
                } else {
                    TEXT_MUTED
                },
            );
        }
    });

    ui.add_space(2.0);
    let bar_offset = drum_state.selected_bar * STEPS_PER_BAR;

    // All 11 DrumInstrument rows
    for inst in DrumInstrument::ALL {
        let unlocked = unlocked_drums.contains(&inst);
        let col = drum_color(inst);
        let fired_now =
            snapshot.studio_preview_playing && snapshot.beat_modifiers.last_fired_drums[inst.index()];

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = pad_gap;

            // Badge + hover tooltip
            let badge_col = if !unlocked {
                Color32::from_rgb(76, 84, 102)
            } else if fired_now {
                Color32::WHITE
            } else {
                col
            };
            let badge_resp = ui.add_sized(
                Vec2::new(46.0, pad_h),
                egui::Label::new(
                    RichText::new(drum_short_badge(inst))
                        .font(FontId::monospace(10.0))
                        .strong()
                        .color(badge_col),
                )
                .sense(Sense::hover()),
            );
            badge_resp.on_hover_text(format!("{}: {}", inst.name(), inst.gameplay_effect_desc()));

            if unlocked {
                // [M] clear lane button
                let m_btn = Button::new(
                    RichText::new("M")
                        .font(FontId::monospace(9.0))
                        .color(TEXT_MUTED),
                )
                .fill(BG_INK)
                .stroke(Stroke::new(1.0, PANEL_BORDER))
                .min_size(Vec2::new(22.0, pad_h));
                if ui
                    .add(m_btn)
                    .on_hover_text("Clear this drum lane across all 4 bars")
                    .clicked()
                {
                    edited.clear_lane(inst);
                    changed = true;
                }

                for step in 0..STEPS_PER_BAR {
                    if step > 0 && step % 4 == 0 {
                        ui.add_space(4.0);
                    }
                    let abs_step = bar_offset + step;
                    let on = edited.get(inst, abs_step);
                    let is_play = active_step_in_bar == Some(step);
                    let is_beat = step % 4 == 0;

                    let fill = if on {
                        if is_play {
                            Color32::WHITE
                        } else {
                            col
                        }
                    } else if is_play {
                        Color32::from_rgb(42, 62, 74)
                    } else if is_beat {
                        Color32::from_rgb(28, 34, 52)
                    } else {
                        Color32::from_rgb(20, 24, 38)
                    };

                    let stroke = if is_play {
                        Stroke::new(1.6, NEON_CYAN)
                    } else if on {
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110))
                    } else {
                        Stroke::new(0.8, PANEL_BORDER)
                    };

                    let pad_btn = Button::new("")
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(2))
                        .min_size(Vec2::new(pad_w, pad_h));
                    let resp = ui.add(pad_btn);
                    if resp.clicked() {
                        edited.toggle(inst, abs_step);
                        changed = true;
                    }
                }
            } else {
                // Dimmed locked row
                let req_stage = drum_unlock_stage(inst).unwrap_or(1);
                let row_w = 22.0 + pad_gap + (STEPS_PER_BAR as f32) * (pad_w + pad_gap) + 12.0;
                let (lock_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, pad_h), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(
                    lock_rect,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(16, 19, 30, 200),
                );
                painter.rect_stroke(
                    lock_rect,
                    CornerRadius::same(2),
                    Stroke::new(1.0, Color32::from_rgb(34, 40, 56)),
                    StrokeKind::Inside,
                );
                let locked_label = format!(
                    "LOCKED · CLEAR STAGE {} — {} (Hover for effect)",
                    req_stage,
                    inst.name()
                );
                painter.text(
                    Pos2::new(lock_rect.left() + 10.0, lock_rect.center().y),
                    Align2::LEFT_CENTER,
                    locked_label,
                    FontId::monospace(9.5),
                    Color32::from_rgb(112, 122, 144),
                );
            }
        });
    }

    if changed {
        actions.push(UiAction::SetBeatPattern(edited));
    }
}
