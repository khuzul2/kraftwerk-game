//! 4-Beat × 2-Octave Dark-Scale Piano Roll Arpeggiator UI (`piano_roll.rs`).

use egui::epaint::PathStroke;
use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use engine_core::RenderSnapshot;
use game_data::{Act1ZoneId, DarkScale, PatchCartridge, PianoRollPattern};

use crate::ui::{
    ACID_MAGENTA, BG_INK, BG_SLATE, NEON_CYAN, PANEL_BORDER, SODIUM_AMBER, TEXT_LIGHT, TEXT_MUTED,
    UiAction,
};

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Formats a MIDI note number (`0..=127`) as scientific pitch notation (e.g. `A3`, `C#4`).
pub fn format_midi_note(midi: u8) -> String {
    let name = NOTE_NAMES[(midi % 12) as usize];
    let octave = (midi as i32 / 12) - 1;
    format!("{name}{octave}")
}

/// Renders the 4-Beat × 2-Octave Dark-Scale Piano Roll below the rotary synth knobs.
pub fn draw_piano_roll_panel(
    ui: &mut Ui,
    slot: usize,
    patch: &PatchCartridge,
    upcoming_stage: Act1ZoneId,
    snapshot: &RenderSnapshot,
    actions: &mut Vec<UiAction>,
) {
    let profile = upcoming_stage.audio_profile();
    let scale = patch.sequencer.scale_override.unwrap_or(profile.scale);
    let intervals = scale.intervals();
    let oct_deg_count = intervals.len();
    // 2 full octaves in the locked Dark Scale (clamped to <= 16 degrees supported by PianoRollStep)
    let num_rows = (oct_deg_count * 2).min(16);

    let mut edited = patch.clone();
    let mut roll = edited.sequencer.effective_piano_roll(edited.slot_type);
    let mut changed = false;

    Frame::new()
        .fill(BG_INK)
        .stroke(Stroke::new(1.0, PANEL_BORDER))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            // Header + Quick pattern tools
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(format!(
                        "PIANO ROLL // {} · {:.0} BPM",
                        scale.name().to_uppercase(),
                        profile.bpm
                    ))
                    .font(FontId::monospace(9.5))
                    .strong()
                    .color(NEON_CYAN),
                );

                if ui
                    .add(
                        Button::new(
                            RichText::new("EUCLID")
                                .font(FontId::monospace(9.0))
                                .color(TEXT_LIGHT),
                        )
                        .fill(BG_SLATE),
                    )
                    .clicked()
                {
                    let euc = edited.sequencer.euclidean;
                    let pulses = euc.pulses.max(4);
                    roll = PianoRollPattern::from_euclidean_arp(
                        pulses,
                        euc.rotation,
                        edited.sequencer.arp_mode,
                        edited.sequencer.accent_mask,
                        edited.sequencer.slide_mask,
                    );
                    changed = true;
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new("ACID 303")
                                .font(FontId::monospace(9.0))
                                .color(SODIUM_AMBER),
                        )
                        .fill(BG_SLATE),
                    )
                    .clicked()
                {
                    roll = PianoRollPattern::acid_303_pattern();
                    changed = true;
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new("CLEAR")
                                .font(FontId::monospace(9.0))
                                .color(ACID_MAGENTA),
                        )
                        .fill(BG_SLATE),
                    )
                    .clicked()
                {
                    roll.clear();
                    changed = true;
                }

                let preview_on = snapshot.studio_preview_playing && snapshot.studio_preview_slot == slot;
                let prev_btn = Button::new(
                    RichText::new(if preview_on { "■ STOP" } else { "▶ PREVIEW" })
                        .font(FontId::monospace(9.0))
                        .strong()
                        .color(BG_INK),
                )
                .fill(if preview_on { ACID_MAGENTA } else { NEON_CYAN });
                if ui.add(prev_btn).clicked() {
                    actions.push(UiAction::SetStudioPreview(!preview_on, slot));
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new("TEST (T)")
                                .font(FontId::monospace(9.0))
                                .strong()
                                .color(BG_INK),
                        )
                        .fill(SODIUM_AMBER),
                    )
                    .clicked()
                {
                    actions.push(UiAction::FireSoundcheckSlot(slot));
                }

                ui.label(
                    RichText::new("LMB: Note · RMB: Accent · SLD: Glide")
                        .font(FontId::monospace(8.5))
                        .color(TEXT_MUTED),
                );
            });

            ui.add_space(2.0);

            // Beat header: 1 | 2 | 3 | 4
            let label_w = 34.0;
            let grid_w = (ui.available_width() - label_w - 8.0).clamp(260.0, 560.0);
            let col_w = grid_w / 16.0;
            let row_h = if num_rows <= 10 { 10.5 } else { 9.0 };
            let grid_h = row_h * num_rows as f32;

            let cur_step_16 = (snapshot.clock.sixteenth_index % 16) as usize;
            let show_playhead = snapshot.studio_preview_playing
                || snapshot.rack_slots[slot].last_step_idx != 0;

            let (hdr_rect, _) =
                ui.allocate_exact_size(Vec2::new(label_w + grid_w, 14.0), Sense::hover());
            let hdr_painter = ui.painter();
            hdr_painter.text(
                hdr_rect.left_center(),
                Align2::LEFT_CENTER,
                "NOTE",
                FontId::monospace(8.5),
                TEXT_MUTED,
            );
            for beat in 0..4 {
                let bx = hdr_rect.left() + label_w + (beat * 4) as f32 * col_w;
                hdr_painter.text(
                    Pos2::new(bx + 3.0, hdr_rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("BEAT {}", beat + 1),
                    FontId::monospace(8.5),
                    SODIUM_AMBER,
                );
            }

            // Main 16-column × 2-octave Dark Scale grid
            let (full_rect, resp) = ui.allocate_exact_size(
                Vec2::new(label_w + grid_w, grid_h),
                Sense::click(),
            );
            let grid_rect = Rect::from_min_max(
                Pos2::new(full_rect.left() + label_w, full_rect.top()),
                full_rect.max,
            );

            // Handle left-click paint/erase & right-click accent/slide cycle
            if resp.clicked() || resp.secondary_clicked() {
                if let Some(pointer) = resp.interact_pointer_pos() {
                    if grid_rect.contains(pointer) {
                        let col = (((pointer.x - grid_rect.left()) / col_w).floor() as usize).min(15);
                        let row_from_top =
                            (((pointer.y - grid_rect.top()) / row_h).floor() as usize).min(num_rows - 1);
                        let degree = (num_rows - 1 - row_from_top) as u8;

                        if resp.secondary_clicked() {
                            if roll.steps[col].degree.is_some() {
                                roll.steps[col].accent = !roll.steps[col].accent;
                                changed = true;
                            }
                        } else {
                            if roll.steps[col].degree == Some(degree) {
                                roll.steps[col].degree = None;
                                roll.steps[col].accent = false;
                                roll.steps[col].slide = false;
                            } else {
                                roll.steps[col].degree = Some(degree);
                            }
                            changed = true;
                        }
                    }
                }
            }

            // Draw grid background, rows, labels, notes, slide ribbons, and playhead
            let painter = ui.painter();
            painter.rect_filled(grid_rect, CornerRadius::same(1), Color32::from_rgb(13, 16, 26));

            for r in 0..num_rows {
                let deg = (num_rows - 1 - r) as i32;
                let is_root = (deg as usize).is_multiple_of(oct_deg_count);
                let y0 = grid_rect.top() + r as f32 * row_h;
                let row_rect = Rect::from_min_max(
                    Pos2::new(grid_rect.left(), y0),
                    Pos2::new(grid_rect.right(), y0 + row_h),
                );
                if is_root {
                    painter.rect_filled(
                        row_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(0, 245, 212, 22),
                    );
                } else if r % 2 == 1 {
                    painter.rect_filled(
                        row_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 5),
                    );
                }
                painter.line_segment(
                    [Pos2::new(grid_rect.left(), y0), Pos2::new(grid_rect.right(), y0)],
                    Stroke::new(0.6, Color32::from_rgb(28, 34, 50)),
                );

                let midi = scale.quantize_degree(
                    profile.root_midi,
                    deg,
                    edited.sequencer.octave_offset,
                );
                let note_lbl = format_midi_note(midi);
                painter.text(
                    Pos2::new(full_rect.left() + 2.0, y0 + row_h * 0.5),
                    Align2::LEFT_CENTER,
                    note_lbl,
                    FontId::monospace(8.5),
                    if is_root { NEON_CYAN } else { TEXT_MUTED },
                );
            }

            // Vertical column lines + beat dividers (1 | 2 | 3 | 4)
            for c in 0..=16 {
                let x = grid_rect.left() + c as f32 * col_w;
                let is_beat_line = c % 4 == 0;
                painter.line_segment(
                    [Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())],
                    Stroke::new(
                        if is_beat_line { 1.3 } else { 0.6 },
                        if is_beat_line {
                            Color32::from_rgb(64, 78, 104)
                        } else {
                            Color32::from_rgb(26, 32, 48)
                        },
                    ),
                );
            }

            // Slide portamento glide ribbons between consecutive active steps
            for c in 0..16 {
                let step = roll.steps[c];
                if !step.slide {
                    continue;
                }
                if let Some(d0) = step.degree {
                    let next_c = (c + 1) % 16;
                    if let Some(d1) = roll.steps[next_c].degree {
                        let d0_clamped = (d0 as usize).min(num_rows - 1);
                        let d1_clamped = (d1 as usize).min(num_rows - 1);
                        let r0 = num_rows - 1 - d0_clamped;
                        let r1 = num_rows - 1 - d1_clamped;
                        let p0 = Pos2::new(
                            grid_rect.left() + (c as f32 + 0.75) * col_w,
                            grid_rect.top() + (r0 as f32 + 0.5) * row_h,
                        );
                        let end_x = if next_c > c {
                            grid_rect.left() + (next_c as f32 + 0.25) * col_w
                        } else {
                            grid_rect.right()
                        };
                        let p1 = Pos2::new(end_x, grid_rect.top() + (r1 as f32 + 0.5) * row_h);
                        painter.line(
                            vec![p0, p1],
                            PathStroke::new(2.4, Color32::from_rgba_unmultiplied(0, 245, 212, 180)),
                        );
                    }
                }
            }

            // Active Note cells
            for (c, step) in roll.steps.iter().enumerate() {
                let Some(deg) = step.degree else {
                    continue;
                };
                let deg_clamped = (deg as usize).min(num_rows - 1);
                let r = num_rows - 1 - deg_clamped;
                let cell = Rect::from_min_max(
                    Pos2::new(grid_rect.left() + c as f32 * col_w + 1.5, grid_rect.top() + r as f32 * row_h + 1.5),
                    Pos2::new(grid_rect.left() + (c + 1) as f32 * col_w - 1.5, grid_rect.top() + (r + 1) as f32 * row_h - 1.5),
                );
                let fill = if step.accent {
                    ACID_MAGENTA
                } else if step.slide {
                    Color32::from_rgb(38, 224, 255)
                } else {
                    NEON_CYAN
                };
                if step.accent {
                    painter.rect_filled(
                        cell.expand(1.5),
                        CornerRadius::same(2),
                        Color32::from_rgba_unmultiplied(255, 42, 133, 60),
                    );
                }
                painter.rect_filled(cell, CornerRadius::same(2), fill);
                if step.slide {
                    painter.rect_stroke(
                        cell,
                        CornerRadius::same(2),
                        Stroke::new(1.2, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
            }

            // Live vertical cyan playhead
            if show_playhead {
                let px = grid_rect.left() + (cur_step_16 as f32 + 0.5) * col_w;
                painter.line_segment(
                    [Pos2::new(px, grid_rect.top()), Pos2::new(px, grid_rect.bottom())],
                    Stroke::new(2.0, Color32::from_rgba_unmultiplied(0, 245, 212, 220)),
                );
            }

            painter.rect_stroke(
                grid_rect,
                CornerRadius::same(1),
                Stroke::new(1.0, PANEL_BORDER),
                StrokeKind::Inside,
            );

            ui.add_space(3.0);

            // Compact ACC & SLD toggle strips right beneath the 16 columns
            for (tag, is_accent, col) in [
                ("ACC", true, ACID_MAGENTA),
                ("SLD", false, NEON_CYAN),
            ] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (lbl_r, _) = ui.allocate_exact_size(Vec2::new(label_w, 13.0), Sense::hover());
                    ui.painter().text(
                        lbl_r.left_center(),
                        Align2::LEFT_CENTER,
                        tag,
                        FontId::monospace(8.5),
                        col,
                    );
                    for step in &mut roll.steps {
                        let active_note = step.degree.is_some();
                        let on = if is_accent { step.accent } else { step.slide };
                        let btn_col = if on && active_note {
                            col
                        } else if active_note {
                            Color32::from_rgb(30, 38, 56)
                        } else {
                            Color32::from_rgb(16, 20, 30)
                        };
                        let (r, b_resp) =
                            ui.allocate_exact_size(Vec2::new(col_w, 13.0), Sense::click());
                        let inner = r.shrink(1.5);
                        ui.painter().rect_filled(inner, CornerRadius::same(1), btn_col);
                        ui.painter().rect_stroke(
                            inner,
                            CornerRadius::same(1),
                            Stroke::new(0.6, PANEL_BORDER),
                            StrokeKind::Inside,
                        );
                        if b_resp.clicked() && active_note {
                            if is_accent {
                                step.accent = !step.accent;
                            } else {
                                step.slide = !step.slide;
                            }
                            changed = true;
                        }
                    }
                });
            }
        });

    if changed {
        edited.sequencer.piano_roll = Some(roll);
        actions.push(UiAction::ApplyPatch(slot, Box::new(edited)));
    }
}

/// Helper to keep unused `DarkScale` import clean if needed elsewhere.
#[allow(dead_code)]
fn _scale_check(_s: DarkScale) {}
