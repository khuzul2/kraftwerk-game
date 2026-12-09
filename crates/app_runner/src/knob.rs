//! Custom analytical Eurorack rotary potentiometers and DSP curve visualizers
//! rendered purely via `egui::Painter` (zero raster textures).

use std::collections::hash_map::DefaultHasher;
use std::f32::consts::TAU;
use std::hash::{Hash, Hasher};
use std::ops::RangeInclusive;

use egui::epaint::PathStroke;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use game_data::EnvelopeConfig;

const BG_INK: Color32 = Color32::from_rgb(11, 13, 20); // #0B0D14
const BG_PANEL: Color32 = Color32::from_rgb(18, 22, 36); // #121624
const CAP_FILL: Color32 = Color32::from_rgb(35, 41, 58); // #23293A
const CAP_RIM: Color32 = Color32::from_rgb(58, 67, 88); // #3A4358
const TICK_COLOR: Color32 = Color32::from_rgb(92, 106, 136);
const TEXT_LIGHT: Color32 = Color32::from_rgb(228, 234, 244);
const TEXT_MUTED: Color32 = Color32::from_rgb(138, 150, 174);
const NEON_CYAN: Color32 = Color32::from_rgb(0, 245, 212);
const SODIUM_AMBER: Color32 = Color32::from_rgb(255, 158, 44);
const GRID_LINE: Color32 = Color32::from_rgb(32, 39, 56);

/// Converts a knob value in `range` to normalized `[0.0, 1.0]`.
pub fn value_to_norm(value: f32, range: &RangeInclusive<f32>, logarithmic: bool) -> f32 {
    let min = *range.start();
    let max = *range.end();
    if !min.is_finite() || !max.is_finite() || max <= min {
        return 0.0;
    }
    let clamped = if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    };
    if logarithmic && min > 0.0 && max > min {
        let denom = (max / min).ln();
        if denom.abs() < 1e-6 {
            return 0.0;
        }
        ((clamped / min).ln() / denom).clamp(0.0, 1.0)
    } else {
        ((clamped - min) / (max - min)).clamp(0.0, 1.0)
    }
}

/// Converts a normalized `[0.0, 1.0]` position back to a clamped value in `range`.
pub fn norm_to_value(norm: f32, range: &RangeInclusive<f32>, logarithmic: bool) -> f32 {
    let min = *range.start();
    let max = *range.end();
    if !min.is_finite() || !max.is_finite() || max <= min {
        return min;
    }
    let t = if norm.is_finite() {
        norm.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if logarithmic && min > 0.0 && max > min {
        (min * (max / min).powf(t)).clamp(min, max)
    } else {
        (min + (max - min) * t).clamp(min, max)
    }
}

/// Applies vertical drag pixels (up = positive) and scroll delta to a knob value.
pub fn apply_knob_delta(
    value: f32,
    range: &RangeInclusive<f32>,
    logarithmic: bool,
    drag_up_px: f32,
    wheel_steps: f32,
    fine_precision: bool,
) -> f32 {
    let mult = if fine_precision { 0.2 } else { 1.0 };
    let norm = value_to_norm(value, range, logarithmic);
    let delta_norm = (drag_up_px / 140.0 + wheel_steps * 0.03) * mult;
    norm_to_value(norm + delta_norm, range, logarithmic)
}

/// Formats a knob readout cleanly with its engineering unit.
pub fn format_knob_value(value: f32, unit: &str) -> String {
    let v = if value.is_finite() { value } else { 0.0 };
    match unit {
        "Hz" => {
            if v >= 100.0 {
                format!("{:.0} Hz", v)
            } else {
                format!("{:.1} Hz", v)
            }
        }
        "ms" => {
            if v >= 100.0 {
                format!("{:.0} ms", v)
            } else {
                format!("{:.1} ms", v)
            }
        }
        "%" => format!("{:.0}%", v * 100.0),
        "c" => format!("{:+.0} c", v),
        "x" => format!("{:.2}x", v),
        "" => format!("{:.2}", v),
        other => format!("{:.2} {other}", v),
    }
}

#[inline]
fn knob_angle_vec(deg_from_up: f32) -> Vec2 {
    let rad = deg_from_up.to_radians();
    Vec2::new(rad.sin(), -rad.cos())
}

/// Draws a hardware Eurorack rotary potentiometer purely via `egui::Painter`.
///
/// Ergonomics:
/// - Vertical drag (up increases, down decreases)
/// - `Shift` = 5x fine precision
/// - Mouse wheel nudge when hovered
/// - Double-click resets to `default_val`
#[allow(clippy::too_many_arguments)]
pub fn rotary_knob(
    ui: &mut Ui,
    id_salt: impl Hash,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    default_val: f32,
    unit: &str,
    accent: Color32,
    diameter: f32,
    logarithmic: bool,
) -> Response {
    let mut hasher = DefaultHasher::new();
    id_salt.hash(&mut hasher);
    let salt_u64 = hasher.finish();
    ui.push_id(salt_u64, |ui| {
        let min = *range.start();
        let max = *range.end();
        if !value.is_finite() {
            *value = default_val.clamp(min, max);
        } else {
            *value = value.clamp(min, max);
        }

        let d = diameter.max(24.0);
        let col_w = (d + 16.0).max(46.0);
        let label_h = 11.0;
        let val_h = 11.0;
        let total_size = Vec2::new(col_w, label_h + d + 4.0 + val_h);

        let (outer_rect, mut response) = ui.allocate_exact_size(total_size, Sense::click_and_drag());

        let old_val = *value;
        let fine = ui.input(|i| i.modifiers.shift);

        if response.double_clicked() {
            *value = default_val.clamp(min, max);
        } else {
            let drag_up = if response.dragged() {
                -response.drag_delta().y
            } else {
                0.0
            };
            let wheel = if response.hovered() {
                let sy = ui.input(|i| i.smooth_scroll_delta.y);
                if sy.abs() > 0.01 {
                    ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
                    sy / 40.0
                } else {
                    0.0
                }
            } else {
                0.0
            };
            if drag_up.abs() > 1e-4 || wheel.abs() > 1e-4 {
                *value = apply_knob_delta(*value, &range, logarithmic, drag_up, wheel, fine);
            }
        }

        if (*value - old_val).abs() > 1e-6 {
            response.mark_changed();
        }

        if ui.is_rect_visible(outer_rect) {
            let painter = ui.painter();
            let center = Pos2::new(
                outer_rect.center().x,
                outer_rect.top() + label_h + 2.0 + d * 0.5,
            );
            let radius = d * 0.5;

            // Label above knob
            painter.text(
                Pos2::new(outer_rect.center().x, outer_rect.top() + label_h * 0.5),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(8.5),
                if response.hovered() || response.dragged() {
                    accent
                } else {
                    TEXT_MUTED
                },
            );

            // Recessed bezel
            let bezel_r = radius;
            painter.circle_filled(center, bezel_r, BG_INK);
            let bezel_ring_col = if response.dragged() {
                accent
            } else if response.hovered() {
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 190)
            } else {
                Color32::from_rgb(36, 44, 62)
            };
            painter.circle_stroke(
                center,
                bezel_r,
                Stroke::new(
                    if response.hovered() || response.dragged() {
                        1.4
                    } else {
                        1.0
                    },
                    bezel_ring_col,
                ),
            );

            // 11 crisp calibration tick marks across -135° .. +135°
            let tick_inner = radius * 0.80;
            let tick_outer = radius * 0.94;
            for i in 0..11 {
                let t = i as f32 / 10.0;
                let deg = -135.0 + t * 270.0;
                let dir = knob_angle_vec(deg);
                let p0 = center + dir * tick_inner;
                let p1 = center + dir * tick_outer;
                let is_major = i == 0 || i == 5 || i == 10;
                painter.line_segment(
                    [p0, p1],
                    Stroke::new(if is_major { 1.2 } else { 0.8 }, TICK_COLOR),
                );
            }

            // LED Arc from -135° to current angle
            let norm = value_to_norm(*value, &range, logarithmic);
            let cur_deg = -135.0 + norm * 270.0;
            let arc_r = radius * 0.72;

            // Dim background track
            let track_pts: Vec<Pos2> = (0..=28)
                .map(|i| {
                    let deg = -135.0 + (i as f32 / 28.0) * 270.0;
                    center + knob_angle_vec(deg) * arc_r
                })
                .collect();
            painter.line(
                track_pts,
                PathStroke::new(2.0, Color32::from_rgb(24, 30, 44)),
            );

            // Active glowing LED arc
            if norm > 0.005 {
                let segs = ((norm * 32.0).ceil() as usize).max(2);
                let active_pts: Vec<Pos2> = (0..=segs)
                    .map(|i| {
                        let deg = -135.0 + (i as f32 / segs as f32) * (cur_deg + 135.0);
                        center + knob_angle_vec(deg) * arc_r
                    })
                    .collect();
                let halo =
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
                painter.line(active_pts.clone(), PathStroke::new(4.5, halo));
                painter.line(active_pts, PathStroke::new(2.2, accent));
            }

            // Machined slate cap + bevel rim
            let cap_r = radius * 0.58;
            painter.circle_filled(center, cap_r, CAP_FILL);
            painter.circle_stroke(center, cap_r, Stroke::new(1.1, CAP_RIM));

            // Pointer notch from inner radius to rim
            let ptr_dir = knob_angle_vec(cur_deg);
            let ptr_start = center + ptr_dir * (cap_r * 0.24);
            let ptr_end = center + ptr_dir * (cap_r * 0.92);
            painter.line_segment([ptr_start, ptr_end], Stroke::new(2.0, Color32::WHITE));
            painter.circle_filled(ptr_end, 1.2, accent);

            // Formatted readout below
            let readout = format_knob_value(*value, unit);
            painter.text(
                Pos2::new(outer_rect.center().x, outer_rect.bottom() - val_h * 0.5),
                Align2::CENTER_CENTER,
                readout,
                FontId::monospace(8.5),
                TEXT_LIGHT,
            );
        }

        response
    })
    .inner
}

/// Draws an analytical 4-pole ladder low-pass frequency response curve (`20 Hz .. 20 kHz`).
pub fn draw_filter_curve(ui: &mut Ui, cutoff_hz: f32, resonance_q: f32, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), BG_INK);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, Color32::from_rgb(42, 48, 64)),
        StrokeKind::Inside,
    );

    let pad_x = 6.0;
    let pad_y = 6.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
        Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
    );
    let f_min = 20.0_f32;
    let f_max = 20_000.0_f32;
    let fc = cutoff_hz.clamp(40.0, 16_000.0);
    let q = resonance_q.clamp(0.0, 0.95);

    // Subtle log frequency grid lines (100 Hz, 1 kHz, 10 kHz) and 0 dB line
    for freq in [100.0_f32, 1000.0, 10_000.0] {
        let tx = (freq / f_min).ln() / (f_max / f_min).ln();
        let x = plot.left() + tx * plot.width();
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0, GRID_LINE),
        );
    }
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db + 36.0) / 50.0).clamp(0.0, 1.0);
        plot.bottom() - norm * plot.height()
    };
    let y_0db = db_to_y(0.0);
    painter.line_segment(
        [Pos2::new(plot.left(), y_0db), Pos2::new(plot.right(), y_0db)],
        Stroke::new(1.0, GRID_LINE),
    );

    let samples = 64usize;
    let mut pts = Vec::with_capacity(samples);
    for i in 0..samples {
        let tx = i as f32 / (samples - 1) as f32;
        let freq = f_min * (f_max / f_min).powf(tx);
        let ratio = freq / fc;
        // 4-pole LP slope (-24 dB/oct) + resonant peak around ratio == 1.0
        let base_mag = 1.0 / (1.0 + ratio.powi(4)).sqrt();
        let res_peak = (q * 4.2) * (-(ratio.ln() / 0.24).powi(2)).exp();
        let mag = (base_mag + res_peak).max(1e-4);
        let db = 20.0 * mag.log10();
        let x = plot.left() + tx * plot.width();
        let y = db_to_y(db);
        pts.push(Pos2::new(x, y));
    }

    // Translucent cyan area under curve
    for i in 0..pts.len() - 1 {
        let p0 = pts[i];
        let p1 = pts[i + 1];
        let mut poly = egui::epaint::PathShape::convex_polygon(
            vec![
                Pos2::new(p0.x, plot.bottom()),
                p0,
                p1,
                Pos2::new(p1.x, plot.bottom()),
            ],
            Color32::from_rgba_unmultiplied(0, 245, 212, 24),
            Stroke::NONE,
        );
        poly.fill = Color32::from_rgba_unmultiplied(0, 245, 212, 22);
        painter.add(poly);
    }

    painter.line(
        pts.clone(),
        PathStroke::new(4.0, Color32::from_rgba_unmultiplied(0, 245, 212, 55)),
    );
    painter.line(pts, PathStroke::new(1.8, NEON_CYAN));

    // Cutoff marker dot
    let fc_tx = ((fc / f_min).ln() / (f_max / f_min).ln()).clamp(0.0, 1.0);
    let fc_x = plot.left() + fc_tx * plot.width();
    let peak_mag = 1.0 / 2.0_f32.sqrt() + q * 4.2;
    let fc_y = db_to_y(20.0 * peak_mag.log10());
    painter.circle_filled(Pos2::new(fc_x, fc_y), 3.2, Color32::WHITE);
    painter.circle_stroke(Pos2::new(fc_x, fc_y), 4.5, Stroke::new(1.0, NEON_CYAN));

    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        format!("4P LADDER  {:.0}Hz  Q{:.2}", fc, q),
        FontId::monospace(8.5),
        TEXT_MUTED,
    );
}

/// Draws a glowing cyan/amber ADSR envelope visualizer.
pub fn draw_adsr_curve(ui: &mut Ui, env: &EnvelopeConfig, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), BG_INK);
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, Color32::from_rgb(42, 48, 64)),
        StrokeKind::Inside,
    );

    let pad_x = 8.0;
    let pad_y = 8.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_x, rect.top() + pad_y + 4.0),
        Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
    );

    let a_w = (env.attack_ms.clamp(0.5, 400.0) / 400.0).sqrt() * 0.26 + 0.04;
    let d_w = (env.decay_ms.clamp(10.0, 800.0) / 800.0).sqrt() * 0.26 + 0.06;
    let s_lvl = env.sustain_level.clamp(0.0, 1.0);
    let r_w = (env.release_ms.clamp(10.0, 600.0) / 600.0).sqrt() * 0.26 + 0.06;
    let s_w = (1.0 - (a_w + d_w + r_w)).max(0.14);
    let total = a_w + d_w + s_w + r_w;

    let x0 = plot.left();
    let x1 = x0 + (a_w / total) * plot.width();
    let x2 = x1 + (d_w / total) * plot.width();
    let x3 = x2 + (s_w / total) * plot.width();
    let x4 = plot.right();

    let y_bot = plot.bottom();
    let y_top = plot.top();
    let y_sus = y_bot - s_lvl * plot.height();

    // Baseline
    painter.line_segment(
        [Pos2::new(x0, y_bot), Pos2::new(x4, y_bot)],
        Stroke::new(1.0, GRID_LINE),
    );

    // Subtle shaded segments
    let pts = [
        Pos2::new(x0, y_bot),
        Pos2::new(x1, y_top),
        Pos2::new(x2, y_sus),
        Pos2::new(x3, y_sus),
        Pos2::new(x4, y_bot),
    ];

    for i in 0..pts.len() - 1 {
        let p0 = pts[i];
        let p1 = pts[i + 1];
        let shade = if i == 0 {
            Color32::from_rgba_unmultiplied(255, 158, 44, 28)
        } else {
            Color32::from_rgba_unmultiplied(0, 245, 212, 22)
        };
        let poly = egui::epaint::PathShape::convex_polygon(
            vec![Pos2::new(p0.x, y_bot), p0, p1, Pos2::new(p1.x, y_bot)],
            shade,
            Stroke::NONE,
        );
        painter.add(poly);
    }

    // Attack in amber, D/S/R in cyan
    painter.line_segment(
        [pts[0], pts[1]],
        Stroke::new(4.0, Color32::from_rgba_unmultiplied(255, 158, 44, 65)),
    );
    painter.line_segment([pts[0], pts[1]], Stroke::new(2.0, SODIUM_AMBER));

    let dsr = vec![pts[1], pts[2], pts[3], pts[4]];
    painter.line(
        dsr.clone(),
        PathStroke::new(4.0, Color32::from_rgba_unmultiplied(0, 245, 212, 55)),
    );
    painter.line(dsr, PathStroke::new(1.8, NEON_CYAN));

    for (idx, pt) in pts.iter().enumerate() {
        let col = if idx <= 1 { SODIUM_AMBER } else { NEON_CYAN };
        painter.circle_filled(*pt, 2.4, col);
    }

    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 3.0),
        Align2::LEFT_TOP,
        format!(
            "ADSR  A{:.0} D{:.0} S{:.0}% R{:.0}",
            env.attack_ms,
            env.decay_ms,
            s_lvl * 100.0,
            env.release_ms
        ),
        FontId::monospace(8.5),
        TEXT_MUTED,
    );

    // Keep TAU referenced cleanly in case clippy checks unused imports
    let _ = TAU;
    let _ = BG_PANEL;
}
