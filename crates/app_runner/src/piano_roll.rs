//! Spacious 4-Beat × 2-Octave Dark-Scale Piano Roll Arpeggiator UI (`piano_roll.rs`).

use egui::epaint::PathStroke;
use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use engine_core::RenderSnapshot;
use game_data::{DarkScale, PatchCartridge, PianoRollPattern};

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

/// Persistent drag-painting state for the Piano Roll grid.
#[derive(Debug, Clone, Default)]
pub struct PianoRollUiState {
    /// `Some(Some(deg))` = painting notes; `Some(None)` = erasing notes while LMB held.
    drag_paint_degree: Option<Option<u8>>,
    last_drag_col: Option<usize>,
}

/// Renders the spacious Bitwig-style 4-Beat × 2-Octave Dark-Scale Piano Roll
/// with clickable scale-key audition strip and click-and-drag note painting.
#[allow(clippy::too_many_arguments)]
pub fn draw_piano_roll_panel(
    ui: &mut Ui,
    roll_state: &mut PianoRollUiState,
    slot: usize,
    patch: &PatchCartridge,
    root_midi: u8,
    active_scale: DarkScale,
    snapshot: &RenderSnapshot,
    actions: &mut Vec<UiAction>,
) {
    let scale = patch.sequencer.scale_override.unwrap_or(active_scale);
    let intervals = scale.intervals();
    let oct_deg_count = intervals.len();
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
            // Compact top bar: Title + [EUCLID] + PULSES [- N +] + [ACID 303] + [CLEAR] + 3-chip legend
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(format!(
                        "ROLL · {} · {:.0}",
                        scale.name().to_uppercase(),
                        snapshot.clock.bpm
                    ))
                    .font(FontId::monospace(9.5))
                    .strong()
                    .color(NEON_CYAN),
                );

                let pulses = edited.sequencer.euclidean.pulses.clamp(1, 16);
                if ui
                    .add(
                        Button::new(
                            RichText::new("EUCLID")
                                .font(FontId::monospace(9.0))
                                .color(TEXT_LIGHT),
                        )
                        .fill(BG_SLATE)
                        .min_size(Vec2::new(48.0, 20.0)),
                    )
                    .on_hover_text("Generate Euclidean arpeggio with current PULSES")
                    .clicked()
                {
                    edited.sequencer.euclidean.pulses = pulses;
                    roll = PianoRollPattern::from_euclidean_arp(
                        pulses,
                        edited.sequencer.euclidean.rotation,
                        edited.sequencer.arp_mode,
                        edited.sequencer.accent_mask,
                        edited.sequencer.slide_mask,
                    );
                    changed = true;
                }

                // Compact PULSES (- / N / +) stepper
                if ui
                    .add(
                        Button::new(RichText::new("-").font(FontId::monospace(9.0)).color(TEXT_LIGHT))
                            .fill(BG_SLATE)
                            .min_size(Vec2::new(16.0, 20.0)),
                    )
                    .on_hover_text("Decrease Euclidean pulses")
                    .clicked()
                {
                    let next_p = pulses.saturating_sub(1).max(1);
                    edited.sequencer.euclidean.pulses = next_p;
                    roll = PianoRollPattern::from_euclidean_arp(
                        next_p,
                        edited.sequencer.euclidean.rotation,
                        edited.sequencer.arp_mode,
                        edited.sequencer.accent_mask,
                        edited.sequencer.slide_mask,
                    );
                    changed = true;
                }
                ui.label(
                    RichText::new(format!("P{pulses}"))
                        .font(FontId::monospace(9.0))
                        .strong()
                        .color(SODIUM_AMBER),
                )
                .on_hover_text("Euclidean pulses (1..16)");
                if ui
                    .add(
                        Button::new(RichText::new("+").font(FontId::monospace(9.0)).color(TEXT_LIGHT))
                            .fill(BG_SLATE)
                            .min_size(Vec2::new(16.0, 20.0)),
                    )
                    .on_hover_text("Increase Euclidean pulses")
                    .clicked()
                {
                    let next_p = (pulses + 1).min(16);
                    edited.sequencer.euclidean.pulses = next_p;
                    roll = PianoRollPattern::from_euclidean_arp(
                        next_p,
                        edited.sequencer.euclidean.rotation,
                        edited.sequencer.arp_mode,
                        edited.sequencer.accent_mask,
                        edited.sequencer.slide_mask,
                    );
                    changed = true;
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new("303")
                                .font(FontId::monospace(9.0))
                                .color(SODIUM_AMBER),
                        )
                        .fill(BG_SLATE)
                        .min_size(Vec2::new(34.0, 20.0)),
                    )
                    .on_hover_text("Load Acid 303 pattern")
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
                        .fill(BG_SLATE)
                        .min_size(Vec2::new(42.0, 20.0)),
                    )
                    .on_hover_text("Clear all Piano Roll notes")
                    .clicked()
                {
                    roll.clear();
                    changed = true;
                }

                // 3-chip legend: Note / Accent / Slide
                if ui.available_width() > 120.0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        draw_legend_chip(ui, "Slide", Color32::from_rgb(38, 224, 255), true);
                        draw_legend_chip(ui, "Accent", ACID_MAGENTA, false);
                        draw_legend_chip(ui, "Note", NEON_CYAN, false);
                    });
                }
            });

            ui.add_space(4.0);

            let key_w = 48.0;
            let avail_w = (ui.available_width() - 4.0).max(260.0);
            let grid_w = (avail_w - key_w).max(200.0);
            let col_w = grid_w / 16.0;

            let avail_h = (ui.available_height() - 36.0).max(150.0);
            let row_h = (avail_h / num_rows as f32).clamp(11.0, 24.0);
            let grid_h = row_h * num_rows as f32;

            let cur_step_16 = (snapshot.clock.sixteenth_index % 16) as usize;
            let sub_step_frac = (snapshot.clock.beat_phase * 4.0).fract() as f32;
            let show_playhead =
                snapshot.studio_preview_playing || snapshot.rack_slots[slot].last_step_idx != 0;

            // Beat ruler: BEAT 1 | BEAT 2 | BEAT 3 | BEAT 4
            let (hdr_rect, _) =
                ui.allocate_exact_size(Vec2::new(key_w + grid_w, 15.0), Sense::hover());
            let hdr_painter = ui.painter();
            hdr_painter.text(
                hdr_rect.left_center(),
                Align2::LEFT_CENTER,
                "KEY",
                FontId::monospace(8.5),
                TEXT_MUTED,
            );
            for beat in 0..4 {
                let bx = hdr_rect.left() + key_w + (beat * 4) as f32 * col_w;
                let bw = 4.0 * col_w;
                let beat_bg = if beat % 2 == 0 {
                    Color32::from_rgb(24, 30, 46)
                } else {
                    Color32::from_rgb(16, 20, 32)
                };
                hdr_painter.rect_filled(
                    Rect::from_min_size(Pos2::new(bx, hdr_rect.top()), Vec2::new(bw, 14.0)),
                    CornerRadius::ZERO,
                    beat_bg,
                );
                hdr_painter.text(
                    Pos2::new(bx + 5.0, hdr_rect.center().y),
                    Align2::LEFT_CENTER,
                    format!("BEAT {}", beat + 1),
                    FontId::monospace(9.0),
                    SODIUM_AMBER,
                );
            }

            // Main Piano Roll area: left clickable key strip + right 16-col grid
            let (full_rect, resp) = ui.allocate_exact_size(
                Vec2::new(key_w + grid_w, grid_h),
                Sense::click_and_drag(),
            );
            let keys_rect = Rect::from_min_max(
                full_rect.min,
                Pos2::new(full_rect.left() + key_w - 2.0, full_rect.bottom()),
            );
            let grid_rect = Rect::from_min_max(
                Pos2::new(full_rect.left() + key_w, full_rect.top()),
                full_rect.max,
            );

            // Handle key audition click + grid LMB click-and-drag painting + Shift+LMB accent + RMB erase
            let pointer_pos = ui.input(|i| i.pointer.interact_pos());
            let lmb_just = ui.input(|i| i.pointer.primary_pressed());
            let lmb_down = ui.input(|i| i.pointer.primary_down());
            let rmb_just = ui.input(|i| i.pointer.secondary_pressed());
            let rmb_down = ui.input(|i| i.pointer.secondary_down());
            let shift_held = ui.input(|i| i.modifiers.shift);

            if !lmb_down && !rmb_down {
                roll_state.drag_paint_degree = None;
                roll_state.last_drag_col = None;
            }

            if let Some(pos) = pointer_pos {
                if lmb_just && keys_rect.contains(pos) {
                    let r = (((pos.y - keys_rect.top()) / row_h).floor() as usize).min(num_rows - 1);
                    let deg = (num_rows - 1 - r) as i32;
                    let midi = scale.quantize_degree(
                        root_midi,
                        deg,
                        edited.sequencer.octave_offset,
                    );
                    actions.push(UiAction::AuditionSynthNote {
                        slot,
                        midi_note: midi,
                    });
                }

                if grid_rect.contains(pos)
                    && (resp.hovered() || resp.dragged() || lmb_just || rmb_just || rmb_down)
                {
                    let col = (((pos.x - grid_rect.left()) / col_w).floor() as usize).min(15);
                    let row_from_top =
                        (((pos.y - grid_rect.top()) / row_h).floor() as usize).min(num_rows - 1);
                    let degree = (num_rows - 1 - row_from_top) as u8;

                    if rmb_just || rmb_down {
                        let start_c = if rmb_just {
                            col
                        } else {
                            roll_state.last_drag_col.unwrap_or(col)
                        };
                        let (c0, c1) = if start_c <= col {
                            (start_c, col)
                        } else {
                            (col, start_c)
                        };
                        for step in &mut roll.steps[c0..=c1] {
                            if step.degree.is_some() || step.accent || step.slide {
                                step.degree = None;
                                step.accent = false;
                                step.slide = false;
                                changed = true;
                            }
                        }
                        roll_state.drag_paint_degree = None;
                        roll_state.last_drag_col = Some(col);
                    } else if lmb_just {
                        if shift_held {
                            if roll.steps[col].degree.is_some() {
                                roll.steps[col].accent = !roll.steps[col].accent;
                            } else {
                                roll.steps[col].degree = Some(degree);
                                roll.steps[col].accent = true;
                                let midi = scale.quantize_degree(
                                    root_midi,
                                    degree as i32,
                                    edited.sequencer.octave_offset,
                                );
                                actions.push(UiAction::AuditionSynthNote {
                                    slot,
                                    midi_note: midi,
                                });
                            }
                            roll_state.drag_paint_degree = None;
                            roll_state.last_drag_col = None;
                            changed = true;
                        } else {
                            let target = if roll.steps[col].degree == Some(degree) {
                                roll.steps[col].degree = None;
                                roll.steps[col].accent = false;
                                roll.steps[col].slide = false;
                                None
                            } else {
                                roll.steps[col].degree = Some(degree);
                                let midi = scale.quantize_degree(
                                    root_midi,
                                    degree as i32,
                                    edited.sequencer.octave_offset,
                                );
                                actions.push(UiAction::AuditionSynthNote {
                                    slot,
                                    midi_note: midi,
                                });
                                Some(degree)
                            };
                            roll_state.drag_paint_degree = Some(target);
                            roll_state.last_drag_col = Some(col);
                            changed = true;
                        }
                    } else if lmb_down {
                        if let Some(target) = roll_state.drag_paint_degree {
                            let start_c = roll_state.last_drag_col.unwrap_or(col);
                            let (c0, c1) = if start_c <= col {
                                (start_c, col)
                            } else {
                                (col, start_c)
                            };
                            for step in &mut roll.steps[c0..=c1] {
                                let paint_deg = target.map(|_| degree);
                                if step.degree != paint_deg {
                                    step.degree = paint_deg;
                                    if paint_deg.is_none() {
                                        step.accent = false;
                                        step.slide = false;
                                    }
                                    changed = true;
                                }
                            }
                            roll_state.last_drag_col = Some(col);
                        }
                    }
                }
            }

            let painter = ui.painter();
            painter.rect_filled(grid_rect, CornerRadius::same(1), Color32::from_rgb(13, 16, 26));

            // Alternating Bitwig/Ableton beat column shading (Beats 1&3 lighter, 2&4 darker)
            for beat in 0..4 {
                let bx = grid_rect.left() + (beat * 4) as f32 * col_w;
                let beat_rect = Rect::from_min_size(Pos2::new(bx, grid_rect.top()), Vec2::new(4.0 * col_w, grid_h));
                let shade = if beat % 2 == 0 {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 8)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 26)
                };
                painter.rect_filled(beat_rect, CornerRadius::ZERO, shade);
            }

            // Left clickable scale keys & horizontal pitch rows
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
                        Color32::from_rgba_unmultiplied(255, 255, 255, 4),
                    );
                }
                painter.line_segment(
                    [Pos2::new(grid_rect.left(), y0), Pos2::new(grid_rect.right(), y0)],
                    Stroke::new(0.6, Color32::from_rgb(28, 34, 50)),
                );

                let key_cell = Rect::from_min_max(
                    Pos2::new(keys_rect.left(), y0 + 0.5),
                    Pos2::new(keys_rect.right(), y0 + row_h - 0.5),
                );
                let key_hovered = pointer_pos.is_some_and(|p| key_cell.contains(p));
                let key_fill = if key_hovered {
                    Color32::from_rgb(26, 68, 76)
                } else if is_root {
                    Color32::from_rgb(22, 34, 48)
                } else {
                    Color32::from_rgb(18, 22, 34)
                };
                painter.rect_filled(key_cell, CornerRadius::same(1), key_fill);
                painter.rect_stroke(
                    key_cell,
                    CornerRadius::same(1),
                    Stroke::new(0.6, if key_hovered { NEON_CYAN } else { PANEL_BORDER }),
                    StrokeKind::Inside,
                );

                let midi = scale.quantize_degree(
                    root_midi,
                    deg,
                    edited.sequencer.octave_offset,
                );
                let note_lbl = format_midi_note(midi);
                painter.text(
                    Pos2::new(key_cell.left() + 5.0, key_cell.center().y),
                    Align2::LEFT_CENTER,
                    note_lbl,
                    FontId::monospace(9.0),
                    if key_hovered || is_root {
                        NEON_CYAN
                    } else {
                        TEXT_LIGHT
                    },
                );
            }

            // Vertical column lines + beat dividers (1 | 2 | 3 | 4)
            for c in 0..=16 {
                let x = grid_rect.left() + c as f32 * col_w;
                let is_beat_line = c % 4 == 0;
                painter.line_segment(
                    [Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())],
                    Stroke::new(
                        if is_beat_line { 1.4 } else { 0.6 },
                        if is_beat_line {
                            Color32::from_rgb(66, 80, 108)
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
                            PathStroke::new(2.6, Color32::from_rgba_unmultiplied(0, 245, 212, 190)),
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
                    Pos2::new(
                        grid_rect.left() + c as f32 * col_w + 1.5,
                        grid_rect.top() + r as f32 * row_h + 1.5,
                    ),
                    Pos2::new(
                        grid_rect.left() + (c + 1) as f32 * col_w - 1.5,
                        grid_rect.top() + (r + 1) as f32 * row_h - 1.5,
                    ),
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

            // Smooth continuous glowing vertical playhead
            if show_playhead {
                let px = grid_rect.left() + (cur_step_16 as f32 + sub_step_frac) * col_w;
                painter.line_segment(
                    [Pos2::new(px, grid_rect.top()), Pos2::new(px, grid_rect.bottom())],
                    Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 245, 212, 55)),
                );
                painter.line_segment(
                    [Pos2::new(px, grid_rect.top()), Pos2::new(px, grid_rect.bottom())],
                    Stroke::new(1.8, NEON_CYAN),
                );
            }

            painter.rect_stroke(
                grid_rect,
                CornerRadius::same(1),
                Stroke::new(1.0, PANEL_BORDER),
                StrokeKind::Inside,
            );

            ui.add_space(3.0);

            // Bottom Slide (SLD) toggle strip aligned under the 16 columns
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (lbl_r, _) = ui.allocate_exact_size(Vec2::new(key_w, 15.0), Sense::hover());
                ui.painter().text(
                    Pos2::new(lbl_r.left() + 4.0, lbl_r.center().y),
                    Align2::LEFT_CENTER,
                    "SLIDE",
                    FontId::monospace(8.5),
                    NEON_CYAN,
                );
                for step in &mut roll.steps {
                    let active_note = step.degree.is_some();
                    let on = step.slide;
                    let btn_col = if on && active_note {
                        NEON_CYAN
                    } else if active_note {
                        Color32::from_rgb(30, 38, 56)
                    } else {
                        Color32::from_rgb(16, 20, 30)
                    };
                    let (r, b_resp) =
                        ui.allocate_exact_size(Vec2::new(col_w, 15.0), Sense::click());
                    let inner = r.shrink(1.5);
                    ui.painter().rect_filled(inner, CornerRadius::same(1), btn_col);
                    ui.painter().rect_stroke(
                        inner,
                        CornerRadius::same(1),
                        Stroke::new(0.6, PANEL_BORDER),
                        StrokeKind::Inside,
                    );
                    if b_resp.clicked() && active_note {
                        step.slide = !step.slide;
                        changed = true;
                    }
                }
            });
            resp.on_hover_text("LMB: Paint/Toggle Note · Shift+LMB: Toggle Accent · RMB: Erase");
        });

    if changed {
        edited.sequencer.piano_roll = Some(roll);
        actions.push(UiAction::ApplyPatch(slot, Box::new(edited)));
    }
}

fn draw_legend_chip(ui: &mut Ui, label: &str, color: Color32, white_outline: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let (box_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
        let p = ui.painter();
        if white_outline {
            p.rect_stroke(
                box_r,
                CornerRadius::same(1),
                Stroke::new(1.1, Color32::WHITE),
                StrokeKind::Inside,
            );
            p.rect_filled(box_r.shrink(1.5), CornerRadius::ZERO, color);
        } else {
            p.rect_filled(box_r, CornerRadius::same(1), color);
        }
        ui.label(
            RichText::new(label)
                .font(FontId::monospace(8.0))
                .color(TEXT_MUTED),
        );
    });
}

#[allow(dead_code)]
fn _scale_check(_s: DarkScale) {}
