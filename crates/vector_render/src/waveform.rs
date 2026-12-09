//! Pure procedural `kurbo::BezPath` generators for live audio waveforms, TB-303 slide ribbons,
//! isometric sub-bass / pad rings, and Static Glitch CRT scanline silhouettes.

use kurbo::{BezPath, Point, Vec2};
use std::f64::consts::TAU;

#[inline]
fn sanitize_sample(s: f32) -> f64 {
    if s.is_finite() {
        (s as f64).clamp(-1.5, 1.5)
    } else {
        0.0
    }
}

/// Constructs an endpoint-tapered oscilloscope attack waveform between `origin` and `target`.
///
/// The sinusoidal envelope tapers displacement smoothly to zero at both anchor points so
/// slashes attach cleanly to Aoi's synth emitter and target impacts.
pub fn construct_waveform_slash(
    origin: Point,
    target: Point,
    samples: &[f32],
    amplitude_scale: f64,
) -> BezPath {
    let mut path = BezPath::new();
    let segment_count = samples.len().min(64);
    if segment_count < 2
        || !origin.x.is_finite()
        || !origin.y.is_finite()
        || !target.x.is_finite()
        || !target.y.is_finite()
    {
        return path;
    }

    let safe_amp = if amplitude_scale.is_finite() {
        amplitude_scale
    } else {
        0.0
    };

    let delta = target - origin;
    let length = delta.hypot().max(1e-6);
    let normal = Vec2::new(-delta.y, delta.x) / length;

    path.move_to(origin);
    for (i, &sample) in samples.iter().take(segment_count).enumerate().skip(1) {
        let t = i as f64 / (segment_count - 1) as f64;
        let base_point = origin + delta * t;
        let env = (t * std::f64::consts::PI).sin();
        let displacement = sanitize_sample(sample) * safe_amp * env;
        path.line_to(base_point + normal * displacement);
    }
    path
}

/// Constructs a closed TB-303 portamento glowing ribbon connecting consecutive slide attacks.
pub fn construct_slide_ribbon(
    start: Point,
    end: Point,
    samples: &[f32],
    thickness: f64,
) -> BezPath {
    let mut path = BezPath::new();
    if !start.x.is_finite()
        || !start.y.is_finite()
        || !end.x.is_finite()
        || !end.y.is_finite()
    {
        return path;
    }

    let delta = end - start;
    let length = delta.hypot().max(1e-6);
    let normal = Vec2::new(-delta.y, delta.x) / length;
    let half_w = thickness.abs().max(1.0) * 0.5;
    let steps = 24usize;
    let arch = (length * 0.14).min(28.0);

    let mut upper = Vec::with_capacity(steps + 1);
    let mut lower = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let env = (t * std::f64::consts::PI).sin();
        let sample = if samples.is_empty() {
            0.0
        } else {
            let idx = (i * (samples.len() - 1)) / steps;
            sanitize_sample(samples[idx])
        };
        let center = start + delta * t + normal * (env * arch + sample * half_w * 0.65);
        let w = half_w * (0.25 + 0.85 * env);
        upper.push(center + normal * w);
        lower.push(center - normal * w);
    }

    path.move_to(upper[0]);
    for pt in upper.iter().skip(1) {
        path.line_to(*pt);
    }
    for pt in lower.iter().rev() {
        path.line_to(*pt);
    }
    path.close_path();
    path
}

/// Constructs a closed 2:1 isometric ellipse (`rx`, `ry`) modulated radially by live audio samples.
pub fn construct_iso_ring(
    center: Point,
    rx: f64,
    ry: f64,
    samples: &[f32],
    amp: f64,
) -> BezPath {
    let mut path = BezPath::new();
    if !center.x.is_finite() || !center.y.is_finite() || rx <= 0.0 || ry <= 0.0 {
        return path;
    }
    let safe_amp = if amp.is_finite() { amp } else { 0.0 };
    let segments = 64usize;

    for i in 0..segments {
        let t = i as f64 / segments as f64;
        let theta = t * TAU;
        let sample = if samples.is_empty() {
            0.0
        } else {
            let idx = (i * samples.len()) / segments;
            sanitize_sample(samples[idx])
        };
        let radial = 1.0 + sample * safe_amp;
        let pt = Point::new(
            center.x + theta.cos() * rx * radial,
            center.y + theta.sin() * ry * radial,
        );
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path.close_path();
    path
}

/// Generates purely procedural `#FF2A85` magenta CRT scanline slices and sharp triangular
/// noise shards for the **Static Glitch** enemy archetype (`05_ModelSheet_Enemy`).
pub fn construct_static_glitch_slices(
    center: Point,
    height: f64,
    width: f64,
    seed_tick: u64,
    beat_pulse: f32,
) -> Vec<BezPath> {
    let mut paths = Vec::with_capacity(18);
    if !center.x.is_finite() || !center.y.is_finite() || height <= 0.0 || width <= 0.0 {
        return paths;
    }

    let pulse = if beat_pulse.is_finite() {
        beat_pulse.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };

    // Quantize jitter every 3 ticks (40 Hz CRT stutter) for crisp analog glitch feel
    let phase_seed = seed_tick / 3;
    let slice_count = 12usize;
    let slice_h = height / slice_count as f64;

    // Humanoid silhouette profile multipliers from head (0) down to feet (11)
    let profile: [f64; 12] = [
        0.38, 0.44, 0.30, 0.85, 0.92, 0.78, 0.62, 0.58, 0.54, 0.46, 0.40, 0.32,
    ];

    for (i, &w_mult) in profile.iter().enumerate() {
        let h_hash = splitmix64(phase_seed ^ ((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let jitter_norm = ((h_hash & 0xFFFF) as f64 / 32767.5) - 1.0;
        let skew_norm = (((h_hash >> 16) & 0xFFFF) as f64 / 32767.5) - 1.0;

        let dx = jitter_norm * width * (0.24 + pulse * 0.22);
        let half_w = (width * 0.5 * w_mult) * (0.85 + (((h_hash >> 32) & 0xFF) as f64 / 255.0) * 0.35);
        let y0 = center.y - height + (i as f64) * slice_h;
        let y1 = y0 + slice_h * 0.72;
        let skew = skew_norm * 5.0;

        let mut slice = BezPath::new();
        slice.move_to(Point::new(center.x + dx - half_w, y0));
        slice.line_to(Point::new(center.x + dx + half_w, y0));
        slice.line_to(Point::new(center.x + dx + half_w + skew, y1));
        slice.line_to(Point::new(center.x + dx - half_w + skew, y1));
        slice.close_path();
        paths.push(slice);
    }

    // 5 orbiting triangular CRT noise shards
    for shard_idx in 0..5usize {
        let s_hash = splitmix64(phase_seed.wrapping_add(100 + shard_idx as u64));
        let u0 = ((s_hash & 0xFFFF) as f64 / 65535.0) * 2.0 - 1.0;
        let u1 = (((s_hash >> 16) & 0xFFFF) as f64 / 65535.0) * 2.0 - 1.0;
        let angle = (((s_hash >> 32) & 0xFFFF) as f64 / 65535.0) * TAU;

        let ox = center.x + u0 * width * (0.75 + pulse * 0.35);
        let oy = center.y - height * (0.15 + (u1 * 0.5 + 0.5) * 0.8);
        let sz = 5.0 + pulse * 4.5;

        let mut tri = BezPath::new();
        tri.move_to(Point::new(ox + angle.cos() * sz * 1.4, oy + angle.sin() * sz));
        tri.line_to(Point::new(
            ox + (angle + 2.3).cos() * sz * 0.8,
            oy + (angle + 2.3).sin() * sz * 0.6,
        ));
        tri.line_to(Point::new(
            ox + (angle - 2.3).cos() * sz * 0.8,
            oy + (angle - 2.3).sin() * sz * 0.6,
        ));
        tri.close_path();
        paths.push(tri);
    }

    paths
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
