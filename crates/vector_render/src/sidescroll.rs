//! *Gris*-inspired 2.5D living musical side-scrolling renderer (`vello` + `kurbo`, zero raster textures).

use std::f64::consts::TAU;

use anim_rig::{compute_enemy_rig_pose, AoiRigPose};
use engine_core::world::{
    EnemySnapshot, HazardKind, PickupKind, RenderSnapshot, SideScrollSnapshot, SpectralMixState,
};
use game_data::{
    AoiAnimState, BeatPlatformKind, BeatSubdiv, DarkScale, EnemyKind, LevelDefinition, PadZoneKind,
    ParallaxTheme, PlatformKind, PlatformSpec, SpectrumBandTarget, Waveform,
};
use glam::{Vec2, Vec3};
use kurbo::{Affine, BezPath, Cap, Ellipse, Join, Line, Point, Rect, RoundedRect, Stroke};
use synth_dsp::telemetry::AudioTelemetry;
use vello::peniko::{Brush, Color, ColorStop, Fill, Gradient};

use crate::projection::{Projection25D, SideScroll25D};
use crate::scene_builder::{
    aoi_palette_colors, draw_aoi_arm, draw_aoi_leg, draw_enemy_at_ground,
    draw_slide_ribbon_points, draw_vector_text_centered, draw_waveform_attack_points, palette,
    stroke_verlet_ribbon,
};
use crate::svg_assets::SvgLibrary;
use crate::waveform::{construct_static_glitch_slices, construct_waveform_slash};

/// Visual-only runtime hints for 2.5D side-scrolling stage composition.
#[derive(Debug, Clone)]
pub struct SideScrollVisualState {
    /// Active Dark Scale for Pad Aurora & atmospheric tinting.
    pub scale: DarkScale,
    /// Optional explicit moving platform displacement overrides (meters) indexed by `level.platforms`.
    pub platform_offsets: Vec<Vec2>,
    /// Optional explicit beat-platform active states indexed by `level.beat_platforms`.
    pub beat_platform_active: Vec<bool>,
    /// Optional explicit KickPiston vertical lift offsets (meters) indexed by `level.beat_platforms`.
    pub beat_platform_lifts: Vec<f32>,
    /// Optional explicit spectrum gate breach progress (`0.0..=1.0`) indexed by `level.spectrum_gates`.
    pub gate_breach_progress: Vec<f32>,
    /// Optional explicit spectrum gate open flags indexed by `level.spectrum_gates`.
    pub gate_open: Vec<bool>,
    /// Whether Aoi is projecting the Bass Guard Sub-Harmonic Barrier.
    pub bass_guard_active: bool,
    /// Active Bass slot waveform controlling the Sub-Harmonic Barrier silhouette.
    pub bass_guard_waveform: Waveform,
    /// Intensity (`0.0..=1.0`) of the cyan/magenta double-jump or jump waveform arc trail.
    pub jump_trail_alpha: f32,
    /// Intensity (`0.0..=1.0`) of THE DROP vertical neon bass blast column.
    pub drop_blast_alpha: f32,
    /// Transient flash intensities (`[crash, snare, cowbell]`) for musical parallax accents.
    pub drum_flashes: [f32; 3],
    /// Optional active viewport content rect `[x0, y0, x1, y1]` in physical pixels
    /// (used by `level_editor` so the Anechoic Spectrum Wall centers inside the center canvas).
    pub content_rect_px: Option<[f32; 4]>,
    /// Elapsed visual seconds for rain, steam, and aurora animation.
    pub time_secs: f32,
}

impl Default for SideScrollVisualState {
    fn default() -> Self {
        Self {
            scale: DarkScale::Hirajoshi,
            platform_offsets: Vec::new(),
            beat_platform_active: Vec::new(),
            beat_platform_lifts: Vec::new(),
            gate_breach_progress: Vec::new(),
            gate_open: Vec::new(),
            bass_guard_active: false,
            bass_guard_waveform: Waveform::Sine,
            jump_trail_alpha: 0.0,
            drop_blast_alpha: 0.0,
            drum_flashes: [0.0; 3],
            content_rect_px: None,
            time_secs: 0.0,
        }
    }
}

/// Composes a complete 6-band *Gris*-inspired 2.5D side-scrolling Berlin scene (or Anechoic Chamber)
/// into `base` and `emissive` using purely analytical `vello`/`kurbo` paths.
#[allow(clippy::too_many_arguments)]
pub fn compose_sidescroll_scene(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    level: &LevelDefinition,
    snapshot: &RenderSnapshot,
    state: &SideScrollVisualState,
    aoi_pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    svg: &SvgLibrary,
) {
    let theme = snapshot
        .sidescroll
        .as_ref()
        .map(|s| s.parallax_theme)
        .unwrap_or(level.parallax_theme);
    compose_sidescroll_impl(
        base,
        emissive,
        theme,
        Some(level),
        snapshot.sidescroll.as_ref(),
        snapshot,
        state,
        aoi_pose,
        telemetry,
        viewport,
        cam,
        svg,
    );
}

/// Composes a live 2.5D side-scrolling scene directly from `RenderSnapshot` and its `SideScrollSnapshot`.
#[allow(clippy::too_many_arguments)]
pub fn compose_sidescroll_from_snapshot(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    ss: &SideScrollSnapshot,
    aoi_pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    svg: &SvgLibrary,
) {
    let state = SideScrollVisualState {
        scale: snapshot.zone.audio_profile().scale,
        bass_guard_active: ss.bass_guard_active,
        bass_guard_waveform: ss.bass_guard_waveform.default_waveform(),
        jump_trail_alpha: (ss.on_beat_jump_flash * 2.0).clamp(0.0, 1.0),
        drop_blast_alpha: ss.the_drop_flash,
        ..Default::default()
    };
    compose_sidescroll_impl(
        base,
        emissive,
        ss.parallax_theme,
        None,
        Some(ss),
        snapshot,
        &state,
        aoi_pose,
        telemetry,
        viewport,
        cam,
        svg,
    );
}

#[allow(clippy::too_many_arguments)]
fn compose_sidescroll_impl(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    theme: ParallaxTheme,
    level: Option<&LevelDefinition>,
    ss: Option<&SideScrollSnapshot>,
    snapshot: &RenderSnapshot,
    state: &SideScrollVisualState,
    aoi_pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    svg: &SvgLibrary,
) {
    let time_s = if state.time_secs > 0.0 {
        state.time_secs
    } else {
        snapshot.tick as f32 / 120.0
    };

    if theme == ParallaxTheme::AnechoicVoid {
        draw_anechoic_chamber_backdrop(
            base,
            emissive,
            snapshot,
            telemetry,
            viewport,
            cam,
            state.content_rect_px,
            time_s,
        );
    } else {
        // Band 1 (z = 7.0): Sky gradient, Crash skyline flash, & Live Pad Aurora Ribbons
        draw_band1_sky_and_aurora(
            base,
            emissive,
            theme,
            snapshot,
            state,
            telemetry,
            viewport,
            cam,
            time_s,
        );
        // Band 2 (z = 4.5): Distant Berlin monuments (Fernsehturm, Schöneberg Gasometer, towers)
        draw_band2_berlin_monuments(base, emissive, theme, telemetry, snapshot, viewport, cam);
        // Band 3 (z = 2.2): Midground U-Bahn viaducts, Altbau roofs & Equalizer towers
        draw_band3_viaducts_and_eq(
            base, emissive, theme, state, telemetry, snapshot, viewport, cam,
        );
        // Band 4 (z = 0.9): Near-background catenary trusses, streetlights, steam & rain
        draw_band4_catenary_lights_rain(
            base, emissive, theme, telemetry, snapshot, viewport, cam, time_s,
        );
    }

    // Band 5 (z = 0.0): Playable foreground platforms, ladders, beat platforms, pad zones, gates & actors
    draw_band5_foreground_level(
        base,
        emissive,
        level,
        ss,
        snapshot,
        state,
        aoi_pose,
        telemetry,
        viewport,
        cam,
        svg,
        time_s,
    );

    // Band 6 (z = -0.4): Foreground framing girders (sparse, unobtrusive silhouette beams)
    if theme != ParallaxTheme::AnechoicVoid {
        draw_band6_foreground_girders(base, viewport, cam);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_band1_sky_and_aurora(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    theme: ParallaxTheme,
    snapshot: &RenderSnapshot,
    state: &SideScrollVisualState,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    time_s: f32,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let (sky_top, sky_mid, sky_bot) = match theme {
        ParallaxTheme::BoilerFoundry => (
            Color::from_rgba8(13, 12, 20, 255),
            Color::from_rgba8(24, 21, 34, 255),
            Color::from_rgba8(44, 29, 32, 255),
        ),
        ParallaxTheme::SubstationOverdrive | ParallaxTheme::KottiClub => (
            Color::from_rgba8(11, 10, 22, 255),
            Color::from_rgba8(22, 18, 42, 255),
            Color::from_rgba8(42, 22, 52, 255),
        ),
        ParallaxTheme::UBahnTunnel => (
            Color::from_rgba8(9, 11, 18, 255),
            Color::from_rgba8(16, 20, 32, 255),
            Color::from_rgba8(22, 28, 44, 255),
        ),
        _ => (
            Color::from_rgba8(11, 13, 20, 255), // #0B0D14
            Color::from_rgba8(18, 23, 38, 255),
            Color::from_rgba8(28, 36, 58, 255), // #1C243A
        ),
    };

    let sky_grad = Gradient::new_linear((0.0, 0.0), (0.0, h)).with_stops([
        ColorStop::from((0.0, sky_top)),
        ColorStop::from((0.55, sky_mid)),
        ColorStop::from((1.0, sky_bot)),
    ]);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        &Brush::Gradient(sky_grad),
        None,
        &Rect::new(-16.0, -16.0, w + 16.0, h + 16.0),
    );

    // Subtle Crash Cymbal skyline backlight flash
    let crash_flash = state.drum_flashes[0]
        .max(telemetry.high_energy * telemetry.peak_transient * 0.65)
        .clamp(0.0, 1.0);
    if crash_flash > 0.04 {
        let flash_grad = Gradient::new_linear((0.0, 0.0), (0.0, h * 0.65)).with_stops([
            ColorStop::from((0.0, palette::with_alpha(palette::CRYO_ICE, crash_flash * 0.22))),
            ColorStop::from((1.0, palette::with_alpha(palette::NEON_CYAN_OSC, 0.0))),
        ]);
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            &Brush::Gradient(flash_grad),
            None,
            &Rect::new(0.0, 0.0, w, h * 0.65),
        );
    }

    // Live Translucent Pad Aurora Ribbons (z = 7.0)
    let pad_on = snapshot.spectrum.channel_active[2] || snapshot.spectrum.pad_release_tail_secs > 0.0;
    let pad_energy = (telemetry.pad_energy.max(snapshot.spectrum.mid * 0.65)
        + if pad_on { 0.35 } else { 0.06 })
    .clamp(0.08, 1.0);
    let aurora_alpha = if pad_on {
        (0.24 + pad_energy * 0.32).clamp(0.18, 0.58)
    } else {
        0.10
    };

    let (primary_col, secondary_col) = match state.scale {
        DarkScale::Phrygian | DarkScale::PhrygianDominant | DarkScale::Locrian | DarkScale::HarmonicMinor => {
            (palette::ACID_MAGENTA, palette::PHASE_VIOLET)
        }
        DarkScale::Aeolian | DarkScale::Dorian => {
            (palette::NEON_CYAN_OSC, Color::from_rgba8(90, 150, 255, 255))
        }
        DarkScale::Hirajoshi | DarkScale::MinorPentatonic | DarkScale::InSen => {
            (palette::NEON_CYAN_OSC, palette::PHASE_VIOLET)
        }
    };

    let pf = cam.parallax_factor(7.0) as f64;
    let scroll_x = -(cam.camera_world.x as f64) * cam.effective_scale(viewport) as f64 * pf;
    let ribbon_configs = [
        (0.20, 0.055, primary_col, secondary_col, 0.0_f64),
        (0.27, 0.045, secondary_col, primary_col, 1.7_f64),
    ];

    for (base_y_frac, thickness_frac, col_a, col_b, phase_off) in ribbon_configs {
        let base_y = h * base_y_frac;
        let band_h = h * thickness_frac * (0.85 + pad_energy as f64 * 0.45);
        let steps = 40usize;

        let mut top_pts = Vec::with_capacity(steps + 1);
        let mut bot_pts = Vec::with_capacity(steps + 1);

        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let sx = -24.0 + (w + 48.0) * t;
            let bin = telemetry.fft_bins[(i * 64 / (steps + 1)).min(63)] as f64;
            let wave_arg = t * TAU * 1.45 + scroll_x * 0.0028 + time_s as f64 * 0.45 + phase_off;
            let dy = wave_arg.sin() * (h * 0.065)
                + (wave_arg * 2.1 + 0.8).cos() * (h * 0.024)
                - bin * (h * 0.025) * pad_energy as f64;
            let local_thick = band_h * (0.7 + 0.5 * (t * TAU + phase_off).sin().abs());
            top_pts.push(Point::new(sx, base_y + dy - local_thick * 0.5));
            bot_pts.push(Point::new(sx, base_y + dy + local_thick * 0.5));
        }

        let mut ribbon = BezPath::new();
        ribbon.move_to(top_pts[0]);
        for pt in top_pts.iter().skip(1) {
            ribbon.line_to(*pt);
        }
        for pt in bot_pts.iter().rev() {
            ribbon.line_to(*pt);
        }
        ribbon.close_path();

        let grad = Gradient::new_linear((0.0, base_y - h * 0.12), (w, base_y + h * 0.12)).with_stops([
            ColorStop::from((0.0, palette::with_alpha(col_a, aurora_alpha * 0.25))),
            ColorStop::from((0.35, palette::with_alpha(col_a, aurora_alpha))),
            ColorStop::from((0.7, palette::with_alpha(col_b, aurora_alpha * 0.9))),
            ColorStop::from((1.0, palette::with_alpha(col_b, aurora_alpha * 0.2))),
        ]);
        base.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(grad), None, &ribbon);

        let mut crest = BezPath::new();
        crest.move_to(bot_pts[0]);
        for pt in bot_pts.iter().skip(1) {
            crest.line_to(*pt);
        }
        let crest_col = palette::with_alpha(col_a, (aurora_alpha * 1.35).min(0.85));
        base.stroke(&Stroke::new(2.0), Affine::IDENTITY, crest_col, None, &crest);
        emissive.stroke(
            &Stroke::new(3.2),
            Affine::IDENTITY,
            palette::with_alpha(col_a, aurora_alpha * 0.95),
            None,
            &crest,
        );
    }
}

fn draw_band2_berlin_monuments(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    theme: ParallaxTheme,
    telemetry: &AudioTelemetry,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    cam: SideScroll25D,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let scale = cam.effective_scale(viewport) as f64;
    let pf = cam.parallax_factor(4.5) as f64;
    let stroke_w = 1.4 * cam.stroke_scale(4.5) as f64;

    // 4-8 px sub-bass / Kick bounce on distant monuments!
    let kick_bounce = (telemetry.sub_bass_energy.max(snapshot.clock.beat_pulse * 0.85)).clamp(0.0, 1.0)
        as f64
        * 6.5
        * (h / 720.0);

    let shift_x = -(cam.camera_world.x as f64) * scale * pf;
    let shift_y = (cam.camera_world.y as f64) * scale * pf;
    let horizon_y = h * 0.72 + shift_y * 0.35 - kick_bounce;

    let tower_fill = Color::from_rgba8(22, 27, 42, 245);
    let tower_edge = Color::from_rgba8(70, 88, 127, 235); // #46587F atmospheric rim highlight

    // Distant brutalist skyline silhouette blocks
    let block_specs = [
        (0.04, 0.08, 0.16),
        (0.11, 0.06, 0.11),
        (0.38, 0.09, 0.18),
        (0.49, 0.07, 0.13),
        (0.58, 0.08, 0.24),
        (0.70, 0.10, 0.15),
        (0.84, 0.09, 0.21),
    ];
    for (x_frac, bw_frac, bh_frac) in block_specs {
        let bx = (x_frac * w + shift_x * 0.7).rem_euclid(w + 180.0) - 90.0;
        let bw = bw_frac * w;
        let bh = bh_frac * h;
        let rect = Rect::new(bx, horizon_y - bh, bx + bw, horizon_y + h * 0.35);
        base.fill(Fill::NonZero, Affine::IDENTITY, tower_fill, None, &rect);
        base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, tower_edge, None, &rect);
    }

    // 1. Berlin Fernsehturm silhouette (left-of-center landmark matching 15_envref, top ~0.14*h)
    let turm_x = (w * 0.21 + shift_x * 0.85).rem_euclid(w + 200.0) - 100.0;
    let turm_base_y = horizon_y;
    let turm_h = h * 0.58;
    let turm_top_y = turm_base_y - turm_h;
    let sphere_y = turm_base_y - turm_h * 0.64;
    let sphere_r = (h * 0.034).max(12.0);

    let mut shaft = BezPath::new();
    shaft.move_to(Point::new(turm_x - sphere_r * 0.42, turm_base_y));
    shaft.line_to(Point::new(turm_x - sphere_r * 0.18, sphere_y));
    shaft.line_to(Point::new(turm_x + sphere_r * 0.18, sphere_y));
    shaft.line_to(Point::new(turm_x + sphere_r * 0.42, turm_base_y));
    shaft.close_path();
    base.fill(Fill::NonZero, Affine::IDENTITY, tower_fill, None, &shaft);
    base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, tower_edge, None, &shaft);

    let antenna = Line::new((turm_x, sphere_y - sphere_r * 0.8), (turm_x, turm_top_y));
    base.stroke(&Stroke::new(2.2 * (h / 720.0)), Affine::IDENTITY, tower_edge, None, &antenna);

    let sphere = Ellipse::new((turm_x, sphere_y), (sphere_r, sphere_r * 0.96), 0.0);
    base.fill(Fill::NonZero, Affine::IDENTITY, tower_fill, None, &sphere);
    base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, tower_edge, None, &sphere);

    let beacon_col = if matches!(
        theme,
        ParallaxTheme::SubstationOverdrive | ParallaxTheme::KottiClub
    ) {
        palette::ACID_MAGENTA
    } else {
        palette::SODIUM_AMBER
    };
    let beacon_a = 0.55 + 0.45 * snapshot.clock.beat_pulse.clamp(0.0, 1.0);
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(beacon_col, beacon_a),
        None,
        &Ellipse::new((turm_x, turm_top_y), (3.0, 3.0), 0.0),
    );

    // 2. Schöneberg Gasometer (iconic open cylindrical lattice frame, top ~0.32*h)
    let gaso_x = (w * 0.31 + shift_x * 0.9).rem_euclid(w + 220.0) - 110.0;
    let gaso_w = h * 0.135;
    let gaso_h = h * 0.36;
    let gaso_top = horizon_y - gaso_h - h * 0.04;
    let gaso_rect = Rect::new(gaso_x - gaso_w * 0.5, gaso_top, gaso_x + gaso_w * 0.5, horizon_y);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(tower_fill, 0.55),
        None,
        &gaso_rect,
    );
    base.stroke(&Stroke::new(stroke_w * 1.1), Affine::IDENTITY, tower_edge, None, &gaso_rect);
    for col_i in 1..6 {
        let lx = gaso_rect.x0 + gaso_w * (col_i as f64 / 6.0);
        base.stroke(
            &Stroke::new(stroke_w * 0.9),
            Affine::IDENTITY,
            tower_edge,
            None,
            &Line::new((lx, gaso_rect.y0), (lx, gaso_rect.y1)),
        );
    }
    for row_i in 1..6 {
        let ly = gaso_rect.y0 + gaso_h * (row_i as f64 / 6.0);
        base.stroke(
            &Stroke::new(stroke_w * 0.9),
            Affine::IDENTITY,
            tower_edge,
            None,
            &Line::new((gaso_rect.x0, ly), (gaso_rect.x1, ly)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_band3_viaducts_and_eq(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    theme: ParallaxTheme,
    state: &SideScrollVisualState,
    telemetry: &AudioTelemetry,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    cam: SideScroll25D,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let scale = cam.effective_scale(viewport) as f64;
    let pf = cam.parallax_factor(2.2) as f64;
    let stroke_w = 1.8 * cam.stroke_scale(2.2) as f64;

    let shift_x = -(cam.camera_world.x as f64) * scale * pf;
    let shift_y = (cam.camera_world.y as f64) * scale * pf;
    let deck_y = h * 0.54 + shift_y * 0.42;
    let pier_bottom = h + 24.0;

    let viaduct_fill = Color::from_rgba8(28, 34, 52, 250);
    let viaduct_top = Color::from_rgba8(40, 48, 72, 255);
    let arch_ink = palette::INK_PRIMARY;

    // Sweeping U-Bahn viaduct arch spans across the background
    let span = (h * 0.18).max(110.0);
    let first_x = (shift_x % span) - span;
    let count = ((w / span).ceil() as i32) + 3;

    // Viaduct top girder deck + #46587F atmospheric rim highlight
    let deck_rect = Rect::new(-16.0, deck_y - 14.0, w + 16.0, deck_y + 12.0);
    base.fill(Fill::NonZero, Affine::IDENTITY, viaduct_top, None, &deck_rect);
    base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, arch_ink, None, &deck_rect);
    base.stroke(
        &Stroke::new(1.5),
        Affine::IDENTITY,
        Color::from_rgba8(70, 88, 127, 225),
        None,
        &Line::new((-16.0, deck_y - 13.0), (w + 16.0, deck_y - 13.0)),
    );

    // Snare-reactive horizon wire (#FF2A85 on snares)
    let snare_flash = state.drum_flashes[1]
        .max((telemetry.peak_transient - 0.35).max(0.0) * 1.4)
        .clamp(0.0, 1.0);
    let wire_col = if snare_flash > 0.15 {
        palette::with_alpha(palette::ACID_MAGENTA, 0.35 + snare_flash * 0.6)
    } else {
        palette::with_alpha(Color::from_rgba8(72, 86, 124, 255), 0.55)
    };
    let wire = Line::new((0.0, deck_y - 16.0), (w, deck_y - 16.0));
    base.stroke(&Stroke::new(1.5), Affine::IDENTITY, wire_col, None, &wire);
    if snare_flash > 0.25 {
        emissive.stroke(
            &Stroke::new(2.2),
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, snare_flash * 0.75),
            None,
            &wire,
        );
    }

    for i in 0..count {
        let ax = first_x + i as f64 * span;
        let pier_w = span * 0.24;
        let arch_left = ax + pier_w;
        let arch_right = ax + span;
        let arch_r = (arch_right - arch_left) * 0.5;
        let arch_cx = (arch_left + arch_right) * 0.5;
        let arch_spring_y = deck_y + 42.0;

        // Pier pillar + spandrel top connecting arches
        let mut spandrel = BezPath::new();
        spandrel.move_to(Point::new(ax, deck_y + 12.0));
        spandrel.line_to(Point::new(ax + span + 1.0, deck_y + 12.0));
        spandrel.line_to(Point::new(ax + span + 1.0, pier_bottom));
        spandrel.line_to(Point::new(arch_right, pier_bottom));
        spandrel.line_to(Point::new(arch_right, arch_spring_y));
        for s in 0..=16 {
            let ang = (s as f64 / 16.0) * std::f64::consts::PI;
            let px = arch_cx + ang.cos() * arch_r;
            let py = arch_spring_y - ang.sin() * (arch_r * 0.72);
            spandrel.line_to(Point::new(px, py));
        }
        spandrel.line_to(Point::new(arch_left, pier_bottom));
        spandrel.line_to(Point::new(ax, pier_bottom));
        spandrel.close_path();

        base.fill(Fill::NonZero, Affine::IDENTITY, viaduct_fill, None, &spandrel);
        base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, arch_ink, None, &spandrel);
    }

    // Subtle midground Equalizer Towers & Cowbell warm amber Späti windows
    let cowbell_glow = state.drum_flashes[2]
        .max(telemetry.mid_energy * 0.75)
        .clamp(0.15, 1.0);
    let eq_anchors = [0.57, 0.78];
    for (idx, frac) in eq_anchors.iter().enumerate() {
        let tx = (w * frac + shift_x * 0.95).rem_euclid(w + 220.0) - 110.0;
        let tw = h * 0.085;
        let th = h * 0.27;
        let ty = deck_y + 38.0 - th;
        let tower = Rect::new(tx, ty, tx + tw, deck_y + 40.0);
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(24, 30, 46, 255),
            None,
            &tower,
        );
        base.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, arch_ink, None, &tower);

        // Warm amber Späti / tower windows pulsing gently on Cowbell / mid energy
        for row in 0..4 {
            for col in 0..3 {
                let bin = telemetry.fft_bins[(idx * 16 + row * 4 + col) % 64];
                let lit = bin > 0.35;
                let wx = tx + 8.0 + col as f64 * ((tw - 16.0) / 3.0);
                let wy = ty + 14.0 + row as f64 * 16.0;
                let win = Rect::new(wx, wy, wx + 8.0, wy + 7.0);
                let w_col = if lit {
                    let base_c = if matches!(theme, ParallaxTheme::KottiClub) && row % 2 == 1 {
                        palette::ACID_MAGENTA
                    } else {
                        palette::SODIUM_AMBER
                    };
                    palette::with_alpha(base_c, (0.35 + cowbell_glow * 0.55).min(0.95))
                } else {
                    Color::from_rgba8(16, 20, 32, 255)
                };
                base.fill(Fill::NonZero, Affine::IDENTITY, w_col, None, &win);
                if lit && snapshot.clock.beat_pulse > 0.25 {
                    emissive.fill(
                        Fill::NonZero,
                        Affine::IDENTITY,
                        palette::with_alpha(w_col, 0.45),
                        None,
                        &win,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_band4_catenary_lights_rain(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    theme: ParallaxTheme,
    telemetry: &AudioTelemetry,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    cam: SideScroll25D,
    time_s: f32,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let scale = cam.effective_scale(viewport) as f64;
    let pf = cam.parallax_factor(0.9) as f64;
    let shift_x = -(cam.camera_world.x as f64) * scale * pf;

    // Overhead catenary rail trusses
    let truss_y = h * 0.14;
    let truss_col = Color::from_rgba8(30, 37, 54, 195);
    base.stroke(
        &Stroke::new(2.0),
        Affine::IDENTITY,
        truss_col,
        None,
        &Line::new((0.0, truss_y), (w, truss_y)),
    );
    base.stroke(
        &Stroke::new(1.5),
        Affine::IDENTITY,
        truss_col,
        None,
        &Line::new((0.0, truss_y + 18.0), (w, truss_y + 18.0)),
    );
    let step = 42.0;
    let offset = shift_x.rem_euclid(step);
    let n_truss = ((w / step).ceil() as i32) + 2;
    for i in -1..n_truss {
        let x0 = offset + i as f64 * step;
        base.stroke(
            &Stroke::new(1.4),
            Affine::IDENTITY,
            truss_col,
            None,
            &Line::new((x0, truss_y), (x0 + step * 0.5, truss_y + 18.0)),
        );
        base.stroke(
            &Stroke::new(1.4),
            Affine::IDENTITY,
            truss_col,
            None,
            &Line::new((x0 + step * 0.5, truss_y + 18.0), (x0 + step, truss_y)),
        );
    }

    // Streetlight poles with soft triangular sodium-amber light cones (#FF9E2C)
    if theme != ParallaxTheme::UBahnTunnel {
        let lamp_world_xs = [-6.5_f32, 8.5, 22.0];
        for (idx, lx_w) in lamp_world_xs.iter().enumerate() {
            let p_base = cam.project_point(Vec3::new(*lx_w, -0.1, 0.35), viewport);
            if p_base.x < -140.0 || p_base.x > w + 140.0 {
                continue;
            }
            let pole_h = 132.0 * (h / 720.0) * cam.zoom as f64;
            let arm_dir = if idx % 2 == 0 { 1.0 } else { -1.0 };
            let pole_top = Point::new(p_base.x, p_base.y - pole_h);
            let bulb = Point::new(p_base.x + arm_dir * 26.0 * (h / 720.0), pole_top.y + 4.0);

            // Pole silhouette
            let mut pole_path = BezPath::new();
            pole_path.move_to(Point::new(p_base.x, p_base.y));
            pole_path.line_to(pole_top);
            pole_path.line_to(bulb);
            base.stroke(
                &Stroke::new(5.5 * (h / 720.0)).with_caps(Cap::Round).with_join(Join::Round),
                Affine::IDENTITY,
                palette::INK_PRIMARY,
                None,
                &pole_path,
            );
            base.stroke(
                &Stroke::new(3.0 * (h / 720.0)).with_caps(Cap::Round).with_join(Join::Round),
                Affine::IDENTITY,
                Color::from_rgba8(62, 72, 92, 255),
                None,
                &pole_path,
            );

            // Soft sodium-amber light cone
            let cone_w = 78.0 * (h / 720.0) * cam.zoom as f64;
            let mut cone = BezPath::new();
            cone.move_to(Point::new(bulb.x - 4.0, bulb.y + 2.0));
            cone.line_to(Point::new(bulb.x + 4.0, bulb.y + 2.0));
            cone.line_to(Point::new(bulb.x + cone_w, p_base.y + 4.0));
            cone.line_to(Point::new(bulb.x - cone_w, p_base.y + 4.0));
            cone.close_path();
            let cone_grad = Gradient::new_linear(bulb, (bulb.x, p_base.y + 4.0)).with_stops([
                ColorStop::from((0.0, palette::with_alpha(palette::SODIUM_AMBER, 0.44))),
                ColorStop::from((0.45, palette::with_alpha(palette::SODIUM_AMBER, 0.16))),
                ColorStop::from((1.0, palette::with_alpha(palette::SODIUM_AMBER, 0.0))),
            ]);
            base.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(cone_grad), None, &cone);
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::SODIUM_AMBER, 0.72),
                None,
                &Ellipse::new(bulb, (7.0, 4.0), 0.0),
            );
        }
    }

    // Open-Hat cyan steam plumes rising gently near deck joints
    let steam_alpha = (0.12 + telemetry.high_energy * 0.22).clamp(0.08, 0.36);
    for i in 0..4 {
        let sx = ((i as f64 * 0.28 + 0.14) * w + shift_x * 0.35).rem_euclid(w);
        let rise = ((time_s * 18.0 + i as f32 * 23.0) % 70.0) as f64;
        let sy = h * 0.78 - rise;
        let plume = Ellipse::new((sx, sy), (24.0 + rise * 0.25, 10.0), 0.0);
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, steam_alpha * (1.0 - (rise as f32 / 70.0))),
            None,
            &plume,
        );
    }

    // Closed-Hat strobed diagonal vector rain streaks
    let rain_alpha = if matches!(theme, ParallaxTheme::NeukoellnRain | ParallaxTheme::AltbauShaft) {
        0.26 + snapshot.clock.beat_pulse * 0.14
    } else {
        0.10
    };
    let drop_count = 46;
    for i in 0..drop_count {
        let seed = i as f64 * 73.13 + 17.7;
        let rx = (seed * 19.3 + time_s as f64 * 120.0).rem_euclid(w + 120.0) - 60.0;
        let ry = (seed * 41.9 + time_s as f64 * 540.0).rem_euclid(h + 80.0) - 40.0;
        let streak = Line::new((rx, ry), (rx - 12.0, ry + 34.0));
        let col = if i % 9 == 0 {
            palette::with_alpha(palette::SODIUM_AMBER, rain_alpha * 0.8)
        } else {
            palette::with_alpha(Color::from_rgba8(156, 188, 232, 255), rain_alpha)
        };
        base.stroke(&Stroke::new(1.2), Affine::IDENTITY, col, None, &streak);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_band5_foreground_level(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    level: Option<&LevelDefinition>,
    ss: Option<&SideScrollSnapshot>,
    snapshot: &RenderSnapshot,
    state: &SideScrollVisualState,
    aoi_pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    svg: &SvgLibrary,
    time_s: f32,
) {
    let scale = cam.effective_scale(viewport) as f64;
    let zoom = cam.zoom as f64;
    let ink_w = (2.8 * (viewport.y as f64 / 1080.0).clamp(0.55, 2.0) * zoom).max(1.6);

    // 1. Static / Moving / Brittle Platforms (z = 0.0)
    if let Some(ss_snap) = ss {
        for (idx, p) in ss_snap.platforms.iter().enumerate() {
            if p.broken {
                continue;
            }
            let end_offset = level
                .and_then(|l| l.platforms.get(idx))
                .map(|sp| sp.end_offset)
                .unwrap_or([0.0, 0.0]);
            let spec = PlatformSpec {
                rect: p.rect,
                kind: p.kind,
                depth_z: p.depth_z,
                end_offset,
                cycle_bars: 2,
            };
            draw_platform_spec(base, emissive, &spec, Vec2::ZERO, viewport, cam, ink_w, time_s);
        }
    } else if let Some(lvl) = level {
        for (idx, plat) in lvl.platforms.iter().enumerate() {
            let off = state.platform_offsets.get(idx).copied().unwrap_or(Vec2::ZERO);
            draw_platform_spec(base, emissive, plat, off, viewport, cam, ink_w, time_s);
        }
    }

    // 2. Beat-Synchronized Platforms (KickPiston / Alternating / Phasing)
    if let Some(ss_snap) = ss {
        for bp in &ss_snap.beat_platforms {
            let spec = game_data::BeatPlatformSpec {
                rect: bp.rect,
                kind: bp.kind,
                active_beats_mask: 0b0000_1111,
                subdivision: BeatSubdiv::Quarter,
                piston_lift: 0.0,
                one_way: bp.one_way,
            };
            draw_beat_platform_spec(
                base,
                emissive,
                &spec,
                bp.active,
                0.0,
                bp.frozen_by_mute,
                viewport,
                cam,
                ink_w,
            );
        }
    } else if let Some(lvl) = level {
        let beat_muted = !snapshot.spectrum.channel_active[3];
        for (idx, bp) in lvl.beat_platforms.iter().enumerate() {
            let active = state
                .beat_platform_active
                .get(idx)
                .copied()
                .unwrap_or_else(|| {
                    default_beat_platform_active(bp.kind, bp.active_beats_mask, bp.subdivision, snapshot)
                });
            let lift = state
                .beat_platform_lifts
                .get(idx)
                .copied()
                .unwrap_or_else(|| {
                    if bp.kind == BeatPlatformKind::KickPiston {
                        bp.piston_lift * snapshot.clock.beat_pulse.clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                });
            draw_beat_platform_spec(
                base, emissive, bp, active, lift, beat_muted, viewport, cam, ink_w,
            );
        }
    }

    // 3. Ladders
    if let Some(ss_snap) = ss {
        for ladder in &ss_snap.ladders {
            draw_ladder_spec(base, emissive, ladder, viewport, cam, ink_w);
        }
    } else if let Some(lvl) = level {
        for ladder in &lvl.ladders {
            draw_ladder_spec(base, emissive, ladder, viewport, cam, ink_w);
        }
    }

    // 4. Pad Acoustic Zones (HarmonicBridge / ThermalUpdraft / SkyStep / LowGravityAura)
    if let Some(ss_snap) = ss {
        for pz in &ss_snap.pad_zones {
            draw_pad_zone_spec(
                base,
                emissive,
                pz.rect,
                pz.kind,
                pz.active,
                pz.tail_alpha,
                telemetry,
                viewport,
                cam,
                time_s,
            );
        }
    } else if let Some(lvl) = level {
        let pad_active = snapshot.spectrum.channel_active[2];
        let pad_tail_alpha = if pad_active {
            1.0
        } else if snapshot.spectrum.pad_release_tail_secs > 0.0 {
            (snapshot.spectrum.pad_release_tail_secs / 2.5).clamp(0.18, 0.95)
        } else {
            0.14
        };
        for pz in &lvl.pad_zones {
            draw_pad_zone_spec(
                base,
                emissive,
                pz.rect,
                pz.kind,
                pad_active,
                pad_tail_alpha,
                telemetry,
                viewport,
                cam,
                time_s,
            );
        }
    }

    // 5. Spectrum Gates
    if let Some(ss_snap) = ss {
        for gate in &ss_snap.spectrum_gates {
            draw_spectrum_gate_spec(
                base,
                emissive,
                gate.rect,
                gate.target_band,
                gate.breach_progress,
                gate.is_open,
                &gate.label,
                viewport,
                cam,
                ink_w,
            );
        }
    } else if let Some(lvl) = level {
        for (idx, gate) in lvl.spectrum_gates.iter().enumerate() {
            let progress = state
                .gate_breach_progress
                .get(idx)
                .copied()
                .unwrap_or_else(|| estimate_gate_progress(gate.target_band, gate.min_threshold, snapshot));
            let is_open = state
                .gate_open
                .get(idx)
                .copied()
                .unwrap_or(progress >= 0.99);
            draw_spectrum_gate_spec(
                base,
                emissive,
                gate.rect,
                gate.target_band,
                progress,
                is_open,
                &gate.label,
                viewport,
                cam,
                ink_w,
            );
        }
    }

    // 5b. Exit Portal, Voltage Pylons & Supply Crates on z = 0.0
    if let Some(portal_pos) = snapshot.portal_pos {
        let p_bot = cam.project_ground(portal_pos, viewport);
        let p_top = cam.project_ground(portal_pos + Vec2::new(0.0, 2.2), viewport);
        let arch_w = 24.0 * zoom;
        let arch = RoundedRect::new(p_top.x - arch_w, p_top.y, p_bot.x + arch_w, p_bot.y, arch_w * 0.5);
        let portal_col = if snapshot.portal_open {
            palette::NEON_CYAN_OSC
        } else {
            palette::SODIUM_AMBER
        };
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(portal_col, if snapshot.portal_open { 0.28 } else { 0.10 }),
            None,
            &arch,
        );
        base.stroke(&Stroke::new(2.4 * zoom), Affine::IDENTITY, portal_col, None, &arch);
        emissive.stroke(
            &Stroke::new(3.2 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(portal_col, if snapshot.portal_open { 0.85 } else { 0.35 }),
            None,
            &arch,
        );
    }
    for pylon in &snapshot.pylons {
        let pt = cam.project_ground(pylon.pos + Vec2::new(0.0, 0.7), viewport);
        let r = 13.0 * zoom;
        let col = if pylon.charge >= 1.0 {
            palette::NEON_CYAN_OSC
        } else {
            palette::SODIUM_AMBER
        };
        let ell = Ellipse::new(pt, (r, r * 1.4), 0.0);
        base.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(24, 30, 44, 255), None, &ell);
        base.stroke(&Stroke::new(2.2 * zoom), Affine::IDENTITY, col, None, &ell);
        emissive.stroke(&Stroke::new(2.6 * zoom), Affine::IDENTITY, palette::with_alpha(col, 0.7), None, &ell);
    }
    for cr in &snapshot.crates {
        let pt = cam.project_ground(cr.pos + Vec2::new(0.0, 0.45), viewport);
        let half = 15.0 * zoom;
        let r = Rect::new(pt.x - half, pt.y - half, pt.x + half, pt.y + half);
        base.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(54, 42, 32, 255), None, &r);
        base.stroke(&Stroke::new(2.0 * zoom), Affine::IDENTITY, palette::SODIUM_AMBER, None, &r);
    }

    // 6. Pickups on z = 0.0 plane
    for pickup in &snapshot.pickups {
        let bob = (time_s * 4.2).sin() * 0.14 + 0.45;
        let pt = cam.project_ground(pickup.pos + Vec2::new(0.0, bob), viewport);
        match pickup.kind {
            PickupKind::SignalShards(_) => {
                let mut diamond = BezPath::new();
                diamond.move_to(Point::new(pt.x, pt.y - 10.0 * zoom));
                diamond.line_to(Point::new(pt.x + 8.0 * zoom, pt.y));
                diamond.line_to(Point::new(pt.x, pt.y + 10.0 * zoom));
                diamond.line_to(Point::new(pt.x - 8.0 * zoom, pt.y));
                diamond.close_path();
                base.fill(Fill::NonZero, Affine::IDENTITY, palette::SODIUM_AMBER, None, &diamond);
                base.stroke(&Stroke::new(2.0 * zoom), Affine::IDENTITY, palette::INK_PRIMARY, None, &diamond);
                emissive.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::SODIUM_AMBER, 0.8),
                    None,
                    &diamond,
                );
            }
            _ => {
                let orb = Ellipse::new(pt, (8.0 * zoom, 8.0 * zoom), 0.0);
                base.fill(Fill::NonZero, Affine::IDENTITY, palette::BATTERY_GREEN, None, &orb);
                emissive.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.75),
                    None,
                    &orb,
                );
            }
        }
    }

    // 7. Enemies on z = 0.0 plane (reusing all 11 SVG + procedural rigs)
    let enemy_zoom = (scale / 48.0).clamp(0.45, 2.5);
    for enemy in &snapshot.enemies {
        draw_enemy_sidescroll(base, emissive, enemy, snapshot, telemetry, viewport, cam, enemy_zoom, svg);
    }

    // 8. Player waveform attack beams & slide ribbons layered behind Aoi (starting >= 0.65 m forward)
    for ribbon in &snapshot.slide_ribbons {
        let a = cam.project_ground(ribbon.start + Vec2::new(0.0, 0.85), viewport);
        let b = cam.project_ground(ribbon.end + Vec2::new(0.0, 0.85), viewport);
        draw_slide_ribbon_points(base, emissive, ribbon, telemetry, a, b, enemy_zoom);
    }
    for attack in &snapshot.attacks {
        let delta = attack.pos - attack.origin;
        let len = delta.length();
        let dir = if len > 1e-4 {
            delta / len
        } else {
            snapshot.player.aim_dir.normalize_or_zero()
        };
        let forward = 0.65_f32;
        let start_w = attack.origin + dir * forward;
        let end_w = if len > forward + 0.25 {
            attack.pos
        } else {
            attack.origin + dir * (forward + 0.35)
        };
        let a = cam.project_ground(start_w + Vec2::new(0.0, 0.9), viewport);
        let b = cam.project_ground(end_w + Vec2::new(0.0, 0.9), viewport);
        draw_waveform_attack_points(base, emissive, attack, telemetry, a, b, enemy_zoom);
    }

    // 9. Aoi on z = 0.0 plane + On-Beat Air Ring + double-jump trail + Bass Guard Barrier + THE DROP
    draw_aoi_sidescroll(
        base, emissive, snapshot, state, aoi_pose, telemetry, viewport, cam, svg, time_s,
    );

    // 10. Enemy hazards projected on z = 0.0
    for hazard in &snapshot.hazards {
        let p = cam.project_ground(hazard.pos + Vec2::new(0.0, 0.6), viewport);
        let col = if hazard.parried {
            palette::NEON_CYAN_OSC
        } else if matches!(hazard.kind, HazardKind::SineRing | HazardKind::SteamWave) {
            palette::SODIUM_AMBER
        } else {
            palette::ACID_MAGENTA
        };
        let r = (hazard.radius as f64 * scale).max(8.0);
        let circ = Ellipse::new(p, (r, r), 0.0);
        base.stroke(&Stroke::new(2.4 * zoom), Affine::IDENTITY, col, None, &circ);
        emissive.stroke(
            &Stroke::new(3.0 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(col, 0.78),
            None,
            &circ,
        );
    }

    // 10. Floating combat texts
    for ft in &snapshot.floating_texts {
        if ft.alpha > 0.02 && !ft.text.is_empty() {
            let anchor = cam.project_ground(ft.pos + Vec2::new(0.0, 1.8), viewport);
            let rise = (1.0 - ft.alpha.clamp(0.0, 1.0)) as f64 * 42.0 * zoom;
            let c = Point::new(anchor.x, anchor.y - rise);
            let col = palette::with_alpha(palette::rgba(ft.color), ft.alpha);
            draw_vector_text_centered(
                base,
                Some(emissive),
                &ft.text,
                c,
                zoom,
                col,
                Some(palette::INK_PRIMARY),
                ft.alpha * 0.7,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_platform_spec(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    plat: &game_data::PlatformSpec,
    offset: Vec2,
    viewport: Vec2,
    cam: SideScroll25D,
    ink_w: f64,
    time_s: f32,
) {
    let min_w = Vec2::new(plat.rect.min[0], plat.rect.min[1]) + offset;
    let max_w = Vec2::new(plat.rect.max[0], plat.rect.max[1]) + offset;

    // MovingRail track guide behind platform
    if plat.kind == PlatformKind::MovingRail && (plat.end_offset[0].abs() > 0.05 || plat.end_offset[1].abs() > 0.05) {
        let p_a = cam.project_ground(
            Vec2::new(plat.rect.center()[0], plat.rect.center()[1]),
            viewport,
        );
        let p_b = cam.project_ground(
            Vec2::new(
                plat.rect.center()[0] + plat.end_offset[0],
                plat.rect.center()[1] + plat.end_offset[1],
            ),
            viewport,
        );
        let rail = Line::new(p_a, p_b);
        base.stroke(
            &Stroke::new(3.0),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &rail,
        );
        base.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.65),
            None,
            &rail,
        );
    }

    let tl = cam.project_ground(Vec2::new(min_w.x, max_w.y), viewport);
    let tr = cam.project_ground(Vec2::new(max_w.x, max_w.y), viewport);
    let br = cam.project_ground(Vec2::new(max_w.x, min_w.y), viewport);
    let bl = cam.project_ground(Vec2::new(min_w.x, min_w.y), viewport);

    if matches!(plat.kind, PlatformKind::OneWayLedge) {
        let deck_rect = Rect::new(tl.x, tl.y, br.x, (tl.y + 10.0 * cam.zoom as f64).min(br.y));
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(34, 42, 60, 255),
            None,
            &deck_rect,
        );
        base.stroke(
            &Stroke::new(ink_w * 0.85),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &deck_rect,
        );
        let top_lip = Line::new(tl, tr);
        base.stroke(
            &Stroke::new(2.2 * cam.zoom as f64),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.72),
            None,
            &top_lip,
        );
        emissive.stroke(
            &Stroke::new(2.6 * cam.zoom as f64),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.45),
            None,
            &top_lip,
        );
        return;
    }

    // 2.5D Oblique top & side concrete depth bevel (keeps front z=0 collision edges exact!)
    let depth = plat.depth_z.max(0.45);
    let bev = cam.bevel_offset(depth, viewport);
    let bx = bev.x as f64;
    let by = bev.y as f64;

    let mut top_cap = BezPath::new();
    top_cap.move_to(tl);
    top_cap.line_to(Point::new(tl.x + bx, tl.y + by));
    top_cap.line_to(Point::new(tr.x + bx, tr.y + by));
    top_cap.line_to(tr);
    top_cap.close_path();

    let mut side_cap = BezPath::new();
    side_cap.move_to(tr);
    side_cap.line_to(Point::new(tr.x + bx, tr.y + by));
    side_cap.line_to(Point::new(br.x + bx, br.y + by));
    side_cap.line_to(br);
    side_cap.close_path();

    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(46, 55, 79, 255), // #2E374F walkway cap
        None,
        &top_cap,
    );
    base.stroke(&Stroke::new(ink_w * 0.85), Affine::IDENTITY, palette::INK_PRIMARY, None, &top_cap);

    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(22, 27, 40, 255), // #161B28 side shadow
        None,
        &side_cap,
    );
    base.stroke(&Stroke::new(ink_w * 0.85), Affine::IDENTITY, palette::INK_PRIMARY, None, &side_cap);

    // Front cel-shaded brutalist concrete face
    let front = Rect::new(tl.x, tl.y, br.x, br.y);
    let front_col = if plat.kind == PlatformKind::BrittleGrate {
        Color::from_rgba8(36, 34, 44, 255)
    } else {
        Color::from_rgba8(26, 32, 48, 255) // #1A2030
    };
    base.fill(Fill::NonZero, Affine::IDENTITY, front_col, None, &front);

    // Subtle two-tone upper concrete lip band
    let lip_h = (front.height() * 0.22).clamp(4.0, 14.0);
    let lip = Rect::new(front.x0, front.y0, front.x1, front.y0 + lip_h);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(34, 41, 60, 255), // #22293C
        None,
        &lip,
    );

    // Architectural panel seams inside large concrete blocks
    let panel_step = (44.0 * cam.zoom as f64).max(24.0);
    if front.width() > panel_step * 1.4 {
        let mut sx = front.x0 + panel_step;
        while sx < front.x1 - 12.0 {
            base.stroke(
                &Stroke::new(1.1),
                Affine::IDENTITY,
                palette::with_alpha(palette::INK_PRIMARY, 0.55),
                None,
                &Line::new((sx, front.y0 + lip_h), (sx, front.y1)),
            );
            sx += panel_step;
        }
    }

    // BrittleGrate glowing amber seismic fractures
    if plat.kind == PlatformKind::BrittleGrate {
        let pulse = 0.65 + 0.35 * (time_s * 6.0).sin().abs();
        let mut crack = BezPath::new();
        crack.move_to(Point::new(front.x0 + front.width() * 0.15, front.y0 + 3.0));
        crack.line_to(Point::new(front.x0 + front.width() * 0.42, front.y0 + front.height() * 0.55));
        crack.line_to(Point::new(front.x0 + front.width() * 0.68, front.y0 + front.height() * 0.38));
        crack.line_to(Point::new(front.x0 + front.width() * 0.85, front.y1 - 3.0));
        base.stroke(
            &Stroke::new(2.2),
            Affine::IDENTITY,
            palette::with_alpha(palette::SODIUM_AMBER, pulse),
            None,
            &crack,
        );
        emissive.stroke(
            &Stroke::new(2.8),
            Affine::IDENTITY,
            palette::with_alpha(palette::SODIUM_AMBER, pulse * 0.85),
            None,
            &crack,
        );
    }

    base.stroke(&Stroke::new(ink_w), Affine::IDENTITY, palette::INK_PRIMARY, None, &front);
    // Unused bl/tr explicit anchor warning suppression
    let _ = (bl, tr);
}

fn draw_ladder_spec(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    ladder: &game_data::LadderSpec,
    viewport: Vec2,
    cam: SideScroll25D,
    ink_w: f64,
) {
    let half_w = ladder.width.max(0.55) * 0.5;
    let l_bot = cam.project_ground(Vec2::new(ladder.x - half_w, ladder.y_min), viewport);
    let l_top = cam.project_ground(Vec2::new(ladder.x - half_w, ladder.y_max), viewport);
    let r_bot = cam.project_ground(Vec2::new(ladder.x + half_w, ladder.y_min), viewport);
    let r_top = cam.project_ground(Vec2::new(ladder.x + half_w, ladder.y_max), viewport);

    let rail_col = Color::from_rgba8(68, 78, 102, 255);
    for (a, b) in [(l_bot, l_top), (r_bot, r_top)] {
        let rail = Line::new(a, b);
        base.stroke(
            &Stroke::new(ink_w * 1.45).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &rail,
        );
        base.stroke(
            &Stroke::new(ink_w * 0.75).with_caps(Cap::Round),
            Affine::IDENTITY,
            rail_col,
            None,
            &rail,
        );
    }

    let step_m = 0.42_f32;
    let mut y = ladder.y_min + 0.25;
    while y <= ladder.y_max - 0.15 {
        let p0 = cam.project_ground(Vec2::new(ladder.x - half_w, y), viewport);
        let p1 = cam.project_ground(Vec2::new(ladder.x + half_w, y), viewport);
        let rung = Line::new(p0, p1);
        let is_top = y + step_m > ladder.y_max - 0.15;
        let rung_col = if is_top {
            palette::NEON_CYAN_OSC
        } else {
            Color::from_rgba8(96, 108, 134, 255)
        };
        base.stroke(&Stroke::new(ink_w * 1.1), Affine::IDENTITY, palette::INK_PRIMARY, None, &rung);
        base.stroke(&Stroke::new(ink_w * 0.55), Affine::IDENTITY, rung_col, None, &rung);
        if is_top {
            emissive.stroke(
                &Stroke::new(ink_w * 0.8),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.7),
                None,
                &rung,
            );
        }
        y += step_m;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_beat_platform_spec(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    bp: &game_data::BeatPlatformSpec,
    active: bool,
    lift_m: f32,
    beat_muted: bool,
    viewport: Vec2,
    cam: SideScroll25D,
    ink_w: f64,
) {
    let min_w = Vec2::new(bp.rect.min[0], bp.rect.min[1] + lift_m);
    let max_w = Vec2::new(bp.rect.max[0], bp.rect.max[1] + lift_m);
    let tl = cam.project_ground(Vec2::new(min_w.x, max_w.y), viewport);
    let br = cam.project_ground(Vec2::new(max_w.x, min_w.y), viewport);
    let rect = Rect::new(tl.x, tl.y, br.x, br.y);

    // KickPiston hydraulic cylinder shaft underneath
    if bp.kind == BeatPlatformKind::KickPiston {
        let base_p = cam.project_ground(Vec2::new(bp.rect.center()[0], bp.rect.min[1] - 1.2), viewport);
        let top_p = cam.project_ground(Vec2::new(bp.rect.center()[0], min_w.y), viewport);
        let shaft = Line::new(base_p, top_p);
        base.stroke(&Stroke::new(14.0 * cam.zoom as f64), Affine::IDENTITY, palette::INK_PRIMARY, None, &shaft);
        base.stroke(
            &Stroke::new(8.5 * cam.zoom as f64),
            Affine::IDENTITY,
            Color::from_rgba8(64, 72, 92, 255),
            None,
            &shaft,
        );
    }

    let accent = match bp.kind {
        BeatPlatformKind::KickPiston | BeatPlatformKind::Phasing => palette::SODIUM_AMBER,
        BeatPlatformKind::ClankAlternatingA => palette::NEON_CYAN_OSC,
        BeatPlatformKind::ClankAlternatingB => palette::ACID_MAGENTA,
    };

    if active {
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            Color::from_rgba8(32, 38, 56, 255),
            None,
            &rect,
        );
        let trim = Rect::new(rect.x0, rect.y0, rect.x1, (rect.y0 + 5.0 * cam.zoom as f64).min(rect.y1));
        base.fill(Fill::NonZero, Affine::IDENTITY, accent, None, &trim);
        base.stroke(&Stroke::new(ink_w), Affine::IDENTITY, palette::INK_PRIMARY, None, &rect);
        emissive.stroke(
            &Stroke::new(2.2 * cam.zoom as f64),
            Affine::IDENTITY,
            palette::with_alpha(accent, 0.8),
            None,
            &rect,
        );
    } else {
        // Dashed translucent wireframe ghost when inactive
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(accent, 0.08),
            None,
            &rect,
        );
        let dash_stroke = Stroke::new(1.8 * cam.zoom as f64).with_dashes(0.0, [8.0, 6.0]);
        base.stroke(
            &dash_stroke,
            Affine::IDENTITY,
            palette::with_alpha(accent, 0.55),
            None,
            &rect,
        );
    }

    // Amber [LOCKED] corner brackets when Channel 4 (Beat) is muted
    if beat_muted {
        let len = (rect.width().min(rect.height()) * 0.4).clamp(6.0, 14.0);
        let corners = [
            ((rect.x0, rect.y0 + len), (rect.x0, rect.y0), (rect.x0 + len, rect.y0)),
            ((rect.x1 - len, rect.y0), (rect.x1, rect.y0), (rect.x1, rect.y0 + len)),
            ((rect.x0, rect.y1 - len), (rect.x0, rect.y1), (rect.x0 + len, rect.y1)),
            ((rect.x1 - len, rect.y1), (rect.x1, rect.y1), (rect.x1, rect.y1 - len)),
        ];
        for (a, b, c) in corners {
            let mut p = BezPath::new();
            p.move_to(Point::new(a.0, a.1));
            p.line_to(Point::new(b.0, b.1));
            p.line_to(Point::new(c.0, c.1));
            base.stroke(&Stroke::new(2.4), Affine::IDENTITY, palette::SODIUM_AMBER, None, &p);
            emissive.stroke(&Stroke::new(2.6), Affine::IDENTITY, palette::SODIUM_AMBER, None, &p);
        }
        draw_vector_text_centered(
            base,
            Some(emissive),
            "[LOCKED]",
            Point::new((rect.x0 + rect.x1) * 0.5, rect.y0 - 12.0),
            cam.zoom as f64 * 0.65,
            palette::SODIUM_AMBER,
            Some(palette::INK_PRIMARY),
            0.75,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pad_zone_spec(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    rect_w: game_data::WorldRect,
    kind: PadZoneKind,
    pad_active: bool,
    alpha_scale: f32,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    time_s: f32,
) {
    let tl = cam.project_ground(Vec2::new(rect_w.min[0], rect_w.max[1]), viewport);
    let br = cam.project_ground(Vec2::new(rect_w.max[0], rect_w.min[1]), viewport);
    let rect = Rect::new(tl.x, tl.y, br.x, br.y);
    let z = cam.zoom as f64;
    let pulse = 0.72 + telemetry.pad_energy.clamp(0.0, 1.0) * 0.28;
    let a = (alpha_scale * pulse).clamp(0.1, 1.0);

    match kind {
        PadZoneKind::HarmonicBridge | PadZoneKind::SkyStep => {
            // Luminous translucent cyan holographic bridge matching 15_envref!
            let deck_grad = Gradient::new_linear((rect.x0, rect.y0), (rect.x1, rect.y1)).with_stops([
                ColorStop::from((0.0, palette::with_alpha(palette::NEON_CYAN_OSC, 0.36 * a))),
                ColorStop::from((0.5, palette::with_alpha(palette::CRYO_ICE, 0.22 * a))),
                ColorStop::from((1.0, palette::with_alpha(palette::NEON_CYAN_OSC, 0.38 * a))),
            ]);
            base.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(deck_grad), None, &rect);
            base.stroke(
                &Stroke::new(2.4 * z),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.9 * a),
                None,
                &rect,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.25 * a),
                None,
                &rect,
            );
            emissive.stroke(
                &Stroke::new(3.2 * z),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.85 * a),
                None,
                &rect,
            );

            // Inner horizontal circuit bars & stepped hologram lines
            let mid_y = (rect.y0 + rect.y1) * 0.5;
            let mut circuit = BezPath::new();
            circuit.move_to(Point::new(rect.x0 + 12.0 * z, mid_y));
            circuit.line_to(Point::new(rect.x0 + rect.width() * 0.32, mid_y));
            circuit.line_to(Point::new(rect.x0 + rect.width() * 0.38, mid_y - 4.0 * z));
            circuit.line_to(Point::new(rect.x0 + rect.width() * 0.65, mid_y - 4.0 * z));
            circuit.line_to(Point::new(rect.x0 + rect.width() * 0.72, mid_y));
            circuit.line_to(Point::new(rect.x1 - 12.0 * z, mid_y));
            base.stroke(
                &Stroke::new(1.8 * z),
                Affine::IDENTITY,
                palette::with_alpha(palette::WHITE, 0.72 * a),
                None,
                &circuit,
            );

            // Glowing anchor brackets on left/right ledges
            for ax in [rect.x0, rect.x1 - 8.0 * z] {
                let clamp_rect = Rect::new(ax, rect.y0 - 4.0 * z, ax + 8.0 * z, rect.y1 + 4.0 * z);
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    Color::from_rgba8(24, 34, 48, 255),
                    None,
                    &clamp_rect,
                );
                base.stroke(
                    &Stroke::new(1.8 * z),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.9 * a),
                    None,
                    &clamp_rect,
                );
            }
        }
        PadZoneKind::ThermalUpdraft => {
            let updraft_grad = Gradient::new_linear((rect.x0, rect.y1), (rect.x0, rect.y0)).with_stops([
                ColorStop::from((0.0, palette::with_alpha(palette::NEON_CYAN_OSC, 0.24 * a))),
                ColorStop::from((1.0, palette::with_alpha(palette::PHASE_VIOLET, 0.04 * a))),
            ]);
            base.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(updraft_grad), None, &rect);

            // Rising cyan chevron air-current ribbons
            let cx = (rect.x0 + rect.x1) * 0.5;
            let chev_w = (rect.width() * 0.34).clamp(10.0, 34.0);
            let h = rect.height().max(24.0);
            for i in 0..4 {
                let phase = ((time_s * 0.8 + i as f32 * 0.25) % 1.0) as f64;
                let cy = rect.y1 - phase * h;
                let chev_a = ((1.0 - (phase - 0.5).abs() * 2.0) as f32).clamp(0.0, 1.0) * a;
                let mut chev = BezPath::new();
                chev.move_to(Point::new(cx - chev_w, cy + 9.0 * z));
                chev.line_to(Point::new(cx, cy));
                chev.line_to(Point::new(cx + chev_w, cy + 9.0 * z));
                base.stroke(
                    &Stroke::new(2.2 * z).with_caps(Cap::Round),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, chev_a),
                    None,
                    &chev,
                );
                if pad_active {
                    emissive.stroke(
                        &Stroke::new(2.6 * z).with_caps(Cap::Round),
                        Affine::IDENTITY,
                        palette::with_alpha(palette::NEON_CYAN_OSC, chev_a * 0.8),
                        None,
                        &chev,
                    );
                }
            }
        }
        PadZoneKind::LowGravityAura => {
            let center = Point::new((rect.x0 + rect.x1) * 0.5, (rect.y0 + rect.y1) * 0.5);
            let ell = Ellipse::new(center, (rect.width() * 0.5, rect.height() * 0.5), 0.0);
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::PHASE_VIOLET, 0.14 * a),
                None,
                &ell,
            );
            emissive.stroke(
                &Stroke::new(2.4 * z),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.65 * a),
                None,
                &ell,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_spectrum_gate_spec(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    rect_w: game_data::WorldRect,
    target_band: SpectrumBandTarget,
    progress: f32,
    is_open: bool,
    label: &str,
    viewport: Vec2,
    cam: SideScroll25D,
    ink_w: f64,
) {
    let tl = cam.project_ground(Vec2::new(rect_w.min[0], rect_w.max[1]), viewport);
    let br = cam.project_ground(Vec2::new(rect_w.max[0], rect_w.min[1]), viewport);
    let rect = Rect::new(tl.x, tl.y, br.x, br.y);
    let z = cam.zoom as f64;

    let gate_col = match target_band {
        SpectrumBandTarget::Low => palette::SODIUM_AMBER,
        SpectrumBandTarget::Mid => palette::PHASE_VIOLET,
        SpectrumBandTarget::High => palette::NEON_CYAN_OSC,
        SpectrumBandTarget::TotalEnergy | SpectrumBandTarget::MasteredFlow => palette::ACID_MAGENTA,
    };

    // Industrial emitter top/bottom housing clamps
    let cap_h = 12.0 * z;
    let top_cap = Rect::new(rect.x0 - 4.0 * z, rect.y0 - cap_h, rect.x1 + 4.0 * z, rect.y0);
    let bot_cap = Rect::new(rect.x0 - 4.0 * z, rect.y1, rect.x1 + 4.0 * z, rect.y1 + cap_h);
    for cap in [top_cap, bot_cap] {
        base.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(32, 38, 54, 255), None, &cap);
        base.stroke(&Stroke::new(ink_w), Affine::IDENTITY, palette::INK_PRIMARY, None, &cap);
    }

    if !is_open {
        // Active laser barrier
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(gate_col, 0.22),
            None,
            &rect,
        );
        let cx = (rect.x0 + rect.x1) * 0.5;
        let beam = Line::new((cx, rect.y0), (cx, rect.y1));
        base.stroke(&Stroke::new(4.0 * z), Affine::IDENTITY, gate_col, None, &beam);
        base.stroke(&Stroke::new(1.5 * z), Affine::IDENTITY, palette::WHITE, None, &beam);
        emissive.stroke(&Stroke::new(5.5 * z), Affine::IDENTITY, gate_col, None, &beam);
    } else {
        let open_beam = Line::new(((rect.x0 + rect.x1) * 0.5, rect.y0), ((rect.x0 + rect.x1) * 0.5, rect.y1));
        base.stroke(
            &Stroke::new(1.5 * z).with_dashes(0.0, [5.0, 5.0]),
            Affine::IDENTITY,
            palette::with_alpha(palette::BATTERY_GREEN, 0.45),
            None,
            &open_beam,
        );
    }

    // Crisp breach-progress bar above top emitter clamp
    let bw = 44.0 * z;
    let bh = 6.0 * z;
    let bx0 = (rect.x0 + rect.x1) * 0.5 - bw * 0.5;
    let by0 = top_cap.y0 - 12.0 * z;
    let bar_bg = Rect::new(bx0, by0, bx0 + bw, by0 + bh);
    base.fill(Fill::NonZero, Affine::IDENTITY, palette::INK_PRIMARY, None, &bar_bg);
    let fill_w = bw * progress.clamp(0.0, 1.0) as f64;
    if fill_w > 0.5 {
        let bar_fill = Rect::new(bx0, by0, bx0 + fill_w, by0 + bh);
        let fill_col = if is_open { palette::BATTERY_GREEN } else { gate_col };
        base.fill(Fill::NonZero, Affine::IDENTITY, fill_col, None, &bar_fill);
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(fill_col, 0.75),
            None,
            &bar_fill,
        );
    }
    if !label.is_empty() {
        draw_vector_text_centered(
            base,
            None,
            label,
            Point::new((rect.x0 + rect.x1) * 0.5, by0 - 10.0 * z),
            z * 0.65,
            gate_col,
            Some(palette::INK_PRIMARY),
            0.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_enemy_sidescroll(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    enemy: &EnemySnapshot,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    zoom: f64,
    svg: &SvgLibrary,
) {
    let ground = cam.project_ground(enemy.pos, viewport);
    let glitch_paths = if enemy.kind == EnemyKind::StaticGlitch {
        let rig_pose = compute_enemy_rig_pose(
            enemy.kind,
            snapshot.tick,
            enemy.telegraph_ratio,
            enemy.hit_flash,
            enemy.staggered,
            enemy.gate_breached,
            enemy.boss_phase,
            snapshot.clock.beat_pulse,
        );
        let c = Point::new(
            ground.x + rig_pose.offset.x as f64 * zoom,
            ground.y + rig_pose.offset.y as f64 * zoom,
        );
        Some(construct_static_glitch_slices(
            c,
            78.0 * zoom,
            46.0 * zoom,
            snapshot.tick,
            snapshot.clock.beat_pulse,
        ))
    } else {
        None
    };

    draw_enemy_at_ground(
        base,
        emissive,
        enemy,
        glitch_paths.as_deref(),
        snapshot,
        telemetry,
        ground,
        zoom,
        svg,
    );
}

/// Renders Aoi Takahashi on the `z = 0.0` side-scrolling plane, including her jump/double-jump
/// cyan-magenta waveform trail, Bass Guard Sub-Harmonic Barrier, and THE DROP bass column.
#[allow(clippy::too_many_arguments)]
pub fn draw_aoi_sidescroll(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    state: &SideScrollVisualState,
    pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    svg: &SvgLibrary,
    time_s: f32,
) {
    let ground = cam.project_ground(snapshot.player.pos, viewport);
    let scale = cam.effective_scale(viewport) as f64;
    let rig_scale = (scale / 58.0).clamp(0.45, 3.2);
    let rig_xform = Affine::translate((ground.x, ground.y)) * Affine::scale(rig_scale);
    let pal = aoi_palette_colors(snapshot.player.palette);

    let to_screen = |v: Vec2| -> Point {
        Point::new(
            ground.x + v.x as f64 * rig_scale,
            ground.y + v.y as f64 * rig_scale,
        )
    };

    // 0a. Subtle pulsing cyan On-Beat Air Ring under Aoi's boots while airborne during beat window
    if let Some(ss) = snapshot.sidescroll.as_ref() {
        let phase = snapshot.clock.beat_phase as f32;
        let dist_to_beat = phase.min(1.0 - phase);
        if !ss.player_grounded && !ss.player_on_ladder && dist_to_beat <= 0.24 {
            let beat_strength = (1.0 - dist_to_beat / 0.24).clamp(0.25, 1.0);
            let ring_rx = (22.0 + beat_strength * 5.0) as f64 * rig_scale;
            let ring_ry = 6.5 * rig_scale;
            let ring = Ellipse::new((ground.x, ground.y + 4.0 * rig_scale), (ring_rx, ring_ry), 0.0);
            base.stroke(
                &Stroke::new(2.0 * rig_scale),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.45 + 0.45 * beat_strength),
                None,
                &ring,
            );
            emissive.stroke(
                &Stroke::new(2.8 * rig_scale),
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.55 * beat_strength),
                None,
                &ring,
            );
        }
    }

    // 0. Cyan/Magenta Double-Jump or Jump Waveform Arc Trail (matching 15_envref!)
    let jump_trail = state.jump_trail_alpha.max(
        if matches!(
            pose.anim_state,
            AoiAnimState::JumpAscend | AoiAnimState::DoubleJumpSpin | AoiAnimState::AirDash
        ) {
            0.88
        } else {
            0.0
        },
    );
    if jump_trail > 0.05 {
        let f = pose.facing_sign as f64;
        let p_hip = to_screen(pose.pelvis);
        let tail_start = Point::new(p_hip.x - f * 240.0 * rig_scale, p_hip.y + 82.0 * rig_scale);
        let tail_mid = Point::new(p_hip.x - f * 120.0 * rig_scale, p_hip.y + 38.0 * rig_scale);
        let arc_a = construct_waveform_slash(tail_start, tail_mid, &telemetry.waveform[0..28], 18.0 * rig_scale);
        let arc_b = construct_waveform_slash(tail_mid, p_hip, &telemetry.waveform[28..64], 24.0 * rig_scale);
        for (arc, col_a, col_b) in [
            (&arc_a, palette::NEON_CYAN_OSC, palette::ACID_MAGENTA),
            (&arc_b, palette::ACID_MAGENTA, palette::NEON_CYAN_OSC),
        ] {
            base.stroke(
                &Stroke::new(3.2 * rig_scale).with_caps(Cap::Round),
                Affine::IDENTITY,
                palette::with_alpha(col_a, jump_trail * 0.85),
                None,
                arc,
            );
            emissive.stroke(
                &Stroke::new(4.2 * rig_scale).with_caps(Cap::Round),
                Affine::IDENTITY,
                palette::with_alpha(col_b, jump_trail * 0.9),
                None,
                arc,
            );
        }
    }

    // 1. THE DROP vertical neon bass blast column
    let drop_a = state.drop_blast_alpha.max(
        if snapshot.spectrum.drop_burst_timer > 0.0 {
            (snapshot.spectrum.drop_burst_timer / 0.8).clamp(0.2, 1.0)
        } else {
            0.0
        },
    );
    if drop_a > 0.02 {
        let col_w = 56.0 * rig_scale * (0.8 + 0.35 * (time_s * 18.0).sin().abs() as f64);
        let beam_rect = Rect::new(ground.x - col_w * 0.5, 0.0, ground.x + col_w * 0.5, viewport.y as f64);
        let col_grad = Gradient::new_linear((beam_rect.x0, 0.0), (beam_rect.x1, 0.0)).with_stops([
            ColorStop::from((0.0, palette::with_alpha(palette::ACID_MAGENTA, 0.0))),
            ColorStop::from((0.25, palette::with_alpha(palette::NEON_CYAN_OSC, 0.45 * drop_a))),
            ColorStop::from((0.5, palette::with_alpha(palette::WHITE, 0.72 * drop_a))),
            ColorStop::from((0.75, palette::with_alpha(palette::NEON_CYAN_OSC, 0.45 * drop_a))),
            ColorStop::from((1.0, palette::with_alpha(palette::ACID_MAGENTA, 0.0))),
        ]);
        base.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(col_grad), None, &beam_rect);
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.48 * drop_a),
            None,
            &beam_rect,
        );
    }

    // 2. Dash afterimage silhouette (subtle translucent ghost behind Aoi, never solid blob)
    if pose.dash_afterimage_alpha > 0.01 {
        let ghost_off = -pose.facing_sign as f64 * 46.0 * rig_scale;
        let ghost_mid = to_screen((pose.pelvis + pose.torso_top) * 0.5);
        let ghost_body = Ellipse::new(
            (ghost_mid.x + ghost_off, ghost_mid.y),
            (18.0 * rig_scale, 36.0 * rig_scale),
            pose.torso_tilt_rad as f64,
        );
        let g_col = palette::with_alpha(pal.afterimage, pose.dash_afterimage_alpha * 0.24);
        base.fill(Fill::NonZero, Affine::IDENTITY, g_col, None, &ghost_body);
        emissive.stroke(
            &Stroke::new(1.8 * rig_scale),
            Affine::IDENTITY,
            palette::with_alpha(pal.afterimage, pose.dash_afterimage_alpha * 0.35),
            None,
            &ghost_body,
        );
    }

    let (far_leg, near_leg) = if pose.facing_sign >= 0.0 {
        (&pose.left_leg, &pose.right_leg)
    } else {
        (&pose.right_leg, &pose.left_leg)
    };
    let (far_arm, near_arm) = if pose.facing_sign >= 0.0 {
        (&pose.left_arm, &pose.right_arm)
    } else {
        (&pose.right_arm, &pose.left_arm)
    };

    // 3. Hair tail & MA-1 jacket tail
    stroke_verlet_ribbon(
        base,
        &pose.hair_paths[1],
        rig_xform,
        8.5 * rig_scale,
        palette::AOI_HAIR_INDIGO,
        palette::INK_PRIMARY,
    );
    stroke_verlet_ribbon(
        base,
        &pose.jacket_tail_path,
        rig_xform,
        10.5 * rig_scale,
        pal.sleeve_shadow,
        palette::INK_PRIMARY,
    );

    // 4. Far leg, far arm, side bob
    draw_aoi_leg(base, emissive, far_leg, to_screen, rig_scale, pose.facing_sign as f64, true, &pal);
    draw_aoi_arm(base, emissive, far_arm, to_screen, rig_scale, true, telemetry, &pal);
    stroke_verlet_ribbon(
        base,
        &pose.hair_paths[2],
        rig_xform,
        4.2 * rig_scale,
        palette::AOI_HAIR_INDIGO,
        palette::INK_PRIMARY,
    );

    // 5. Torso & custom jacket tint
    let torso_mid = to_screen((pose.pelvis + pose.torso_top) * 0.5);
    let torso_xform = Affine::translate((torso_mid.x, torso_mid.y))
        * Affine::rotate(pose.torso_tilt_rad as f64)
        * Affine::scale_non_uniform(
            pose.facing_sign as f64 * rig_scale * 0.85 * pose.squash_scale.x as f64,
            rig_scale * 0.85 * pose.squash_scale.y as f64,
        );
    base.append(&svg.torso_jacket.scene, Some(torso_xform));
    if pal.is_custom_tint {
        let jacket_rect = Rect::new(-22.0, -22.0, 22.0, 20.0);
        base.fill(
            Fill::NonZero,
            torso_xform,
            palette::with_alpha(pal.sleeve_lit, 0.72),
            None,
            &jacket_rect,
        );
    }

    // 6. Patch cables & Near leg
    for (idx, cable) in pose.cable_paths.iter().enumerate() {
        let c_col = if idx == 0 { palette::ACID_MAGENTA } else { pal.accent };
        stroke_verlet_ribbon(base, cable, rig_xform, 2.4 * rig_scale, c_col, palette::INK_PRIMARY);
    }
    draw_aoi_leg(base, emissive, near_leg, to_screen, rig_scale, pose.facing_sign as f64, false, &pal);

    // 7. Side bang & SVG Head
    let side_bang_xform = rig_xform * Affine::translate((pose.facing_sign as f64 * -9.0, 0.0));
    stroke_verlet_ribbon(
        base,
        &pose.hair_paths[0],
        side_bang_xform,
        3.6 * rig_scale,
        palette::AOI_HAIR_INDIGO,
        palette::INK_PRIMARY,
    );
    let head_screen = to_screen(pose.head_pos);
    let head_xform = Affine::translate((head_screen.x, head_screen.y))
        * Affine::rotate(pose.head_tilt_rad as f64)
        * Affine::scale_non_uniform(
            pose.facing_sign as f64 * rig_scale * 0.72 * pose.squash_scale.x as f64,
            rig_scale * 0.72 * pose.squash_scale.y as f64,
        );
    base.append(&svg.head_for_expression(pose.expression).scene, Some(head_xform));

    // 8. Headphone cord & Near arm
    stroke_verlet_ribbon(
        base,
        &pose.headphone_path,
        rig_xform,
        2.0 * rig_scale,
        palette::INK_SECONDARY,
        palette::INK_PRIMARY,
    );
    draw_aoi_arm(base, emissive, near_arm, to_screen, rig_scale, false, telemetry, &pal);

    // 9. Bass Guard Sub-Harmonic Barrier (Sine dome / Square concrete slab / Sawtooth reflector)
    if state.bass_guard_active || pose.anim_state == AoiAnimState::BassGuard {
        let guard_c = to_screen(pose.synth_emitter_pos);
        let f = pose.facing_sign as f64;
        let shield_x = guard_c.x + f * 18.0 * rig_scale;
        let shield_y = guard_c.y - 4.0 * rig_scale;

        match state.bass_guard_waveform {
            Waveform::Square { .. } | Waveform::PwmSquare { .. } => {
                // Square concrete brutalist acoustic slab
                let slab = RoundedRect::new(
                    shield_x - 8.0 * rig_scale,
                    shield_y - 46.0 * rig_scale,
                    shield_x + 12.0 * rig_scale,
                    shield_y + 46.0 * rig_scale,
                    3.0 * rig_scale,
                );
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::SODIUM_AMBER, 0.24),
                    None,
                    &slab,
                );
                base.stroke(
                    &Stroke::new(3.2 * rig_scale),
                    Affine::IDENTITY,
                    palette::SODIUM_AMBER,
                    None,
                    &slab,
                );
                emissive.stroke(
                    &Stroke::new(4.2 * rig_scale),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::SODIUM_AMBER, 0.85),
                    None,
                    &slab,
                );
            }
            Waveform::Sawtooth | Waveform::SuperSaw { .. } | Waveform::HardSyncAcid { .. } => {
                // Sawtooth serrated reflector shield
                let mut saw = BezPath::new();
                saw.move_to(Point::new(shield_x, shield_y - 48.0 * rig_scale));
                for t_idx in 0..5 {
                    let y0 = shield_y - 48.0 * rig_scale + t_idx as f64 * 19.2 * rig_scale;
                    saw.line_to(Point::new(shield_x + f * 18.0 * rig_scale, y0 + 9.6 * rig_scale));
                    saw.line_to(Point::new(shield_x, y0 + 19.2 * rig_scale));
                }
                base.stroke(
                    &Stroke::new(3.2 * rig_scale).with_join(Join::Miter),
                    Affine::IDENTITY,
                    palette::ACID_MAGENTA,
                    None,
                    &saw,
                );
                emissive.stroke(
                    &Stroke::new(4.2 * rig_scale).with_join(Join::Miter),
                    Affine::IDENTITY,
                    palette::ACID_MAGENTA,
                    None,
                    &saw,
                );
            }
            _ => {
                // Sine smooth sub-harmonic dome
                let dome = Ellipse::new(
                    (shield_x, shield_y),
                    (22.0 * rig_scale, 46.0 * rig_scale),
                    0.0,
                );
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.16),
                    None,
                    &dome,
                );
                base.stroke(
                    &Stroke::new(3.0 * rig_scale),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &dome,
                );
                emissive.stroke(
                    &Stroke::new(4.0 * rig_scale),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.85),
                    None,
                    &dome,
                );
            }
        }
    }
}

fn draw_band6_foreground_girders(base: &mut vello::Scene, viewport: Vec2, cam: SideScroll25D) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let scale = cam.effective_scale(viewport) as f64;
    let pf = cam.parallax_factor(-0.4) as f64;
    let shift_x = -(cam.camera_world.x as f64) * scale * pf;

    let girder_col = Color::from_rgba8(9, 11, 17, 175);
    let span = 620.0;
    let first_x = (shift_x % span) - span;
    let count = ((w / span).ceil() as i32) + 2;

    for i in 0..count {
        let gx = first_x + i as f64 * span;
        // Thin vertical silhouette truss near edges (only top/bottom corner braces so center sightlines stay clear)
        let top_brace = Rect::new(gx, 0.0, gx + 18.0, h * 0.14);
        let bot_brace = Rect::new(gx, h * 0.90, gx + 22.0, h);
        base.fill(Fill::NonZero, Affine::IDENTITY, girder_col, None, &top_brace);
        base.fill(Fill::NonZero, Affine::IDENTITY, girder_col, None, &bot_brace);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_anechoic_chamber_backdrop(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    cam: SideScroll25D,
    content_rect_px: Option<[f32; 4]>,
    _time_s: f32,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let bg = Rect::new(-8.0, -8.0, w + 8.0, h + 8.0);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(14, 17, 26, 255),
        None,
        &bg,
    );

    // Fine cyan measurement meter grid
    let scale = cam.effective_scale(viewport) as f64;
    let cx = w * 0.5 - cam.camera_world.x as f64 * scale;
    let cy = h * 0.5 + cam.camera_world.y as f64 * scale;
    let grid_col = palette::with_alpha(palette::NEON_CYAN_OSC, 0.10);
    let mut gx = cx.rem_euclid(scale);
    while gx < w {
        base.stroke(&Stroke::new(1.0), Affine::IDENTITY, grid_col, None, &Line::new((gx, 0.0), (gx, h)));
        gx += scale;
    }
    let mut gy = cy.rem_euclid(scale);
    while gy < h {
        base.stroke(&Stroke::new(1.0), Affine::IDENTITY, grid_col, None, &Line::new((0.0, gy), (w, gy)));
        gy += scale;
    }

    // Acoustic foam wedges lining ceiling & left/right walls (#151926 + #242B3E facet highlights)
    let wedge_base = Color::from_rgba8(21, 25, 38, 255); // #151926
    let wedge_lit = Color::from_rgba8(36, 43, 62, 255); // #242B3E
    let wedge_size = (32.0 * cam.zoom as f64).max(18.0);
    let top_count = (w / wedge_size).ceil() as usize + 1;
    for i in 0..top_count {
        let x0 = i as f64 * wedge_size;
        let tip = Point::new(x0 + wedge_size * 0.5, wedge_size * 1.15);
        let mut left_f = BezPath::new();
        left_f.move_to(Point::new(x0, 0.0));
        left_f.line_to(Point::new(x0 + wedge_size * 0.5, 0.0));
        left_f.line_to(tip);
        left_f.close_path();
        let mut right_f = BezPath::new();
        right_f.move_to(Point::new(x0 + wedge_size * 0.5, 0.0));
        right_f.line_to(Point::new(x0 + wedge_size, 0.0));
        right_f.line_to(tip);
        right_f.close_path();
        base.fill(Fill::NonZero, Affine::IDENTITY, wedge_lit, None, &left_f);
        base.fill(Fill::NonZero, Affine::IDENTITY, wedge_base, None, &right_f);
        base.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::INK_PRIMARY, None, &left_f);
        base.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::INK_PRIMARY, None, &right_f);
    }
    let side_count = (h / wedge_size).ceil() as usize + 1;
    for i in 0..side_count {
        let y0 = i as f64 * wedge_size;
        for (is_left, x_wall, dir) in [(true, 0.0, 1.0), (false, w, -1.0)] {
            let tip = Point::new(x_wall + dir * wedge_size * 1.1, y0 + wedge_size * 0.5);
            let mut tri = BezPath::new();
            tri.move_to(Point::new(x_wall, y0));
            tri.line_to(Point::new(x_wall, y0 + wedge_size));
            tri.line_to(tip);
            tri.close_path();
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                if is_left { wedge_lit } else { wedge_base },
                None,
                &tri,
            );
            base.stroke(&Stroke::new(1.5), Affine::IDENTITY, palette::INK_PRIMARY, None, &tri);
        }
    }

    // Towering Background 3-Band Live Vector Spectrum Wall (LOW | MID | HIGH)
    let (view_x0, view_y0, view_w, view_h) = if let Some([cx0, cy0, cx1, cy1]) = content_rect_px {
        (
            cx0 as f64,
            cy0 as f64,
            (cx1 - cx0).max(200.0) as f64,
            (cy1 - cy0).max(200.0) as f64,
        )
    } else {
        (0.0, 0.0, w, h)
    };
    let wall_w = (view_w * 0.62).min(760.0);
    let wall_h = (view_h * 0.30).min(216.0);
    let wall_x0 = view_x0 + (view_w - wall_w) * 0.5;
    let wall_y0 = view_y0 + view_h * 0.08;
    let wall_rect = RoundedRect::new(wall_x0, wall_y0, wall_x0 + wall_w, wall_y0 + wall_h, 8.0);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(12, 15, 24, 220),
        None,
        &wall_rect,
    );
    base.stroke(
        &Stroke::new(2.0),
        Affine::IDENTITY,
        Color::from_rgba8(44, 54, 80, 255),
        None,
        &wall_rect,
    );

    let plot_x0 = wall_x0 + 28.0;
    let plot_w = wall_w - 56.0;
    let plot_y0 = wall_y0 + 30.0;
    let plot_h = wall_h - 68.0;
    let plot_y1 = plot_y0 + plot_h;

    // 85% Mastered Flow & 100% Clip horizontal reference lines
    let flow_y = plot_y1 - plot_h * 0.85;
    let clip_y = plot_y0;
    let flow_line = Line::new((plot_x0, flow_y), (plot_x0 + plot_w, flow_y));
    let clip_line = Line::new((plot_x0, clip_y), (plot_x0 + plot_w, clip_y));
    base.stroke(
        &Stroke::new(1.5).with_dashes(0.0, [8.0, 5.0]),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.72),
        None,
        &flow_line,
    );
    base.stroke(
        &Stroke::new(1.5).with_dashes(0.0, [6.0, 5.0]),
        Affine::IDENTITY,
        palette::with_alpha(palette::ACID_MAGENTA, 0.78),
        None,
        &clip_line,
    );
    draw_vector_text_centered(
        base,
        None,
        "85% FLOW",
        Point::new(plot_x0 + plot_w - 42.0, flow_y - 10.0),
        0.7,
        palette::NEON_CYAN_OSC,
        None,
        0.0,
    );
    draw_vector_text_centered(
        base,
        None,
        "100% CLIP",
        Point::new(plot_x0 + plot_w - 44.0, clip_y - 10.0),
        0.7,
        palette::ACID_MAGENTA,
        None,
        0.0,
    );

    // 3 Bands: LOW = Amber | MID = Cyan | HIGH = Acid Magenta
    let bands = [
        ("LOW", snapshot.spectrum.low.max(telemetry.sub_bass_energy), palette::SODIUM_AMBER, 0),
        ("MID", snapshot.spectrum.mid.max(telemetry.mid_energy), palette::NEON_CYAN_OSC, 1),
        ("HIGH", snapshot.spectrum.high.max(telemetry.high_energy), palette::ACID_MAGENTA, 2),
    ];
    let band_w = plot_w / 3.0;
    for (idx, (label, band_energy, col, _)) in bands.iter().enumerate() {
        let bx0 = plot_x0 + idx as f64 * band_w + 10.0;
        let bw = band_w - 20.0;
        let sub_bars = 8usize;
        let bar_gap = 4.0;
        let single_w = (bw - bar_gap * (sub_bars as f64 - 1.0)) / sub_bars as f64;
        for s in 0..sub_bars {
            let bin_i = (idx * 20 + s * 2).min(63);
            let fft = telemetry.fft_bins[bin_i];
            let mag = (band_energy * 0.68 + fft * 0.42).clamp(0.06, 1.0) as f64;
            let bar_h = mag * plot_h;
            let rx = bx0 + s as f64 * (single_w + bar_gap);
            let bar = RoundedRect::new(rx, plot_y1 - bar_h, rx + single_w, plot_y1, 2.0);
            base.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(*col, 0.85), None, &bar);
            emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(*col, 0.68), None, &bar);
        }
        draw_vector_text_centered(
            base,
            Some(emissive),
            label,
            Point::new(bx0 + bw * 0.5, plot_y1 + 18.0),
            0.9,
            *col,
            None,
            0.6,
        );
    }

    // Mix State badge at top-left of Spectrum Wall
    let mix_label = match snapshot.spectrum.mix_state {
        SpectralMixState::MasteredFlow => "MASTERED FLOW",
        SpectralMixState::LowMudClip => "LOW MUD CLIP",
        SpectralMixState::MidBoxyClip => "MID BOXY CLIP",
        SpectralMixState::HighShrillClip => "HIGH SHRILL CLIP",
        SpectralMixState::MasterOverload => "OVERLOAD",
        SpectralMixState::BreakdownStealth => "BREAKDOWN STEALTH",
    };
    draw_vector_text_centered(
        base,
        None,
        mix_label,
        Point::new(wall_x0 + 96.0, wall_y0 + 16.0),
        0.72,
        palette::NEON_CYAN_OSC,
        None,
        0.0,
    );
}

fn default_beat_platform_active(
    kind: BeatPlatformKind,
    mask: u8,
    subdiv: BeatSubdiv,
    snapshot: &RenderSnapshot,
) -> bool {
    let beat = snapshot.clock.beat_in_bar;
    let step = match subdiv {
        BeatSubdiv::Quarter => beat % 4,
        BeatSubdiv::Eighth => ((snapshot.clock.sixteenth_index / 2) % 4) as u8,
    };
    let mask_ok = ((mask >> step) & 1) == 1;
    match kind {
        BeatPlatformKind::ClankAlternatingA => beat.is_multiple_of(2) && mask_ok,
        BeatPlatformKind::ClankAlternatingB => (beat % 2) == 1 && mask_ok,
        BeatPlatformKind::KickPiston | BeatPlatformKind::Phasing => mask_ok,
    }
}

fn estimate_gate_progress(target: SpectrumBandTarget, min_thresh: f32, snapshot: &RenderSnapshot) -> f32 {
    let val = match target {
        SpectrumBandTarget::Low => snapshot.spectrum.low,
        SpectrumBandTarget::Mid => snapshot.spectrum.mid,
        SpectrumBandTarget::High => snapshot.spectrum.high,
        SpectrumBandTarget::TotalEnergy => snapshot.spectrum.total_energy,
        SpectrumBandTarget::MasteredFlow => {
            if snapshot.spectrum.mix_state == SpectralMixState::MasteredFlow {
                1.0
            } else {
                snapshot.spectrum.total_energy * 0.7
            }
        }
    };
    (val / min_thresh.max(0.05)).clamp(0.0, 1.0)
}
