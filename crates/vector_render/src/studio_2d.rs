//! Fixed 2D illustrated Neukölln WG Studio Hub matching `16_studioref_act1_2d_fixed_room_menu.jpg`
//! in pure analytical `vello` + `kurbo` vector geometry (zero raster textures).

use std::f32::consts::TAU;

use game_data::AoiPaletteId;
use glam::Vec2;
use kurbo::{Affine, BezPath, Cap, Ellipse, Join, Line, Point, Rect, RoundedRect, Stroke};
use synth_dsp::telemetry::AudioTelemetry;
use vello::peniko::{Brush, Color, ColorStop, Fill, Gradient};

use crate::scene_builder::{aoi_palette_colors, draw_vector_text_centered, palette};

/// Interactive studio hardware & room hotspots in the Fixed 2D Hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StudioHotspotId {
    AnechoicDoor,
    StageCorkboard,
    DrumMachine,
    LeadSynth,
    BassSynth,
    PadSynth,
    ReservedRacks,
    StudioMonitors,
    UpgradesRack,
}

/// Resolution-independent normalized hotspot rectangle (`[x0, y0, x1, y1]` in `0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudioHotspot {
    pub id: StudioHotspotId,
    pub norm_rect: [f32; 4],
    pub label: &'static str,
    pub subtitle: &'static str,
}

const STUDIO_HOTSPOTS: [StudioHotspot; 9] = [
    StudioHotspot {
        id: StudioHotspotId::AnechoicDoor,
        norm_rect: [0.045, 0.12, 0.225, 0.94],
        label: "ANECHOIC CHAMBER",
        subtitle: "Enter 2.5D acoustic calibration & Soundcheck range",
    },
    StudioHotspot {
        id: StudioHotspotId::StageCorkboard,
        norm_rect: [0.255, 0.28, 0.465, 0.54],
        label: "BERLIN U-BAHN STAGE MAP",
        subtitle: "Select Act I district route & inspect eviction notice",
    },
    StudioHotspot {
        id: StudioHotspotId::StudioMonitors,
        norm_rect: [0.240, 0.560, 0.355, 0.770],
        label: "STUDIO MONITORS",
        subtitle: "Toggle master mix preview & check 3-band headroom",
    },
    StudioHotspot {
        id: StudioHotspotId::DrumMachine,
        norm_rect: [0.385, 0.700, 0.500, 0.775],
        label: "CH4 · 4-BAR DRUM MACHINE",
        subtitle: "Edit Kick / Snare / Hats / Cowbell & mute channel",
    },
    StudioHotspot {
        id: StudioHotspotId::LeadSynth,
        norm_rect: [0.508, 0.700, 0.705, 0.780],
        label: "CH1 · LEAD SYNTH",
        subtitle: "Patch oscillators, Dark Scale arp & Euclidean firing",
    },
    StudioHotspot {
        id: StudioHotspotId::BassSynth,
        norm_rect: [0.665, 0.605, 0.770, 0.695],
        label: "CH2 · BASS SYNTH",
        subtitle: "Tune Sub-Harmonic Barrier & Slam overdrive",
    },
    StudioHotspot {
        id: StudioHotspotId::PadSynth,
        norm_rect: [0.728, 0.698, 0.855, 0.775],
        label: "CH3 · PAD SYNTH",
        subtitle: "Shape slow-fall resonance & harmonic bridge tail",
    },
    StudioHotspot {
        id: StudioHotspotId::ReservedRacks,
        norm_rect: [0.775, 0.595, 0.858, 0.695],
        label: "SLOTS 5-8 · ACTS II-V",
        subtitle: "Reserved modular expansion bays for later acts",
    },
    StudioHotspot {
        id: StudioHotspotId::UpgradesRack,
        norm_rect: [0.815, 0.360, 0.970, 0.545],
        label: "PATCH CABLES & UPGRADES",
        subtitle: "Spend Signal Shards on heatsinks, PSU & jacket palettes",
    },
];

const SECONDARY_MONITOR_RECT: [f32; 4] = [0.858, 0.560, 0.968, 0.770];

/// Returns all 9 resolution-independent Fixed 2D Studio hotspots (`0..1` viewport coordinates).
pub fn studio_2d_hotspots() -> &'static [StudioHotspot] {
    &STUDIO_HOTSPOTS
}

/// Hit-tests a normalized `[0..1]` cursor position against all studio furniture hotspots
/// (including the mirrored right-hand studio monitor), returning both the hotspot ID and
/// the actually hovered normalized rect.
pub fn hit_test_studio_hotspot(norm_pos: Vec2) -> Option<(StudioHotspotId, [f32; 4])> {
    if norm_pos.x >= SECONDARY_MONITOR_RECT[0]
        && norm_pos.x <= SECONDARY_MONITOR_RECT[2]
        && norm_pos.y >= SECONDARY_MONITOR_RECT[1]
        && norm_pos.y <= SECONDARY_MONITOR_RECT[3]
    {
        return Some((StudioHotspotId::StudioMonitors, SECONDARY_MONITOR_RECT));
    }
    STUDIO_HOTSPOTS.iter().find_map(|hs| {
        let r = hs.norm_rect;
        if norm_pos.x >= r[0] && norm_pos.x <= r[2] && norm_pos.y >= r[1] && norm_pos.y <= r[3] {
            Some((hs.id, r))
        } else {
            None
        }
    })
}

#[inline]
fn rect_from_norm(r: [f32; 4], w: f64, h: f64) -> Rect {
    Rect::new(
        r[0] as f64 * w,
        r[1] as f64 * h,
        r[2] as f64 * w,
        r[3] as f64 * h,
    )
}

#[inline]
fn hotspot_rect(id: StudioHotspotId) -> [f32; 4] {
    STUDIO_HOTSPOTS
        .iter()
        .find(|hs| hs.id == id)
        .map(|hs| hs.norm_rect)
        .unwrap_or([0.0; 4])
}

/// Composes the Fixed 2D Illustrated Act I Neukölln Studio Hub (`16_studioref`).
#[allow(clippy::too_many_arguments)]
pub fn compose_fixed_2d_studio(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    viewport: Vec2,
    act_id: u8,
    hovered_hotspot: Option<StudioHotspotId>,
    selected_hotspot: Option<StudioHotspotId>,
    active_channels: [bool; 8],
    telemetry: &AudioTelemetry,
    clock_phase: f32,
    time_secs: f32,
    aoi_palette: AoiPaletteId,
) {
    let w = viewport.x.max(64.0) as f64;
    let h = viewport.y.max(64.0) as f64;
    let s = (h / 720.0).clamp(0.45, 3.0);
    let ink = (2.4 * s).max(1.4);

    // 1. Back Wall, Ceiling Molding, Baseboard & Wood Floor
    draw_room_shell(scene, w, h, s, ink);

    // 2. Left Wall: Anechoic Chamber Door + "CHAMBER" Lightbox + Corkboard
    draw_anechoic_door(scene, emissive, w, h, s, ink, time_secs);
    draw_stage_corkboard(scene, w, h, s, ink, act_id);

    // 3. Upper Right Wall: Rainy Berlin Altbau Double Window, Radiator, & Patch Cable/Upgrades Rack
    draw_berlin_window(scene, emissive, w, h, s, ink, time_secs);
    draw_radiator(scene, w, h, s, ink);
    draw_upgrades_rack(scene, w, h, s, ink);

    // 4. Desk Under-Cables, Desk Chair, & Stylized 2D Front-Facing Aoi (nodding to clock_phase)
    draw_desk_chair_and_aoi(
        scene,
        emissive,
        w,
        h,
        s,
        ink,
        clock_phase,
        aoi_palette,
    );

    // 5. Studio Desk Tabletop + Articulated Warm Desk Lamp Cone + Interactive Synth Hardware
    draw_desk_and_hardware(
        scene,
        emissive,
        w,
        h,
        s,
        ink,
        active_channels,
        telemetry,
        clock_phase,
    );

    // 6. Hover & Selection Outlines in Base + Emissive Bloom
    if let Some(sel_id) = selected_hotspot {
        draw_hotspot_highlight(scene, emissive, sel_id, w, h, s, palette::SODIUM_AMBER, true);
    }
    if let Some(hov_id) = hovered_hotspot {
        let col = if Some(hov_id) == selected_hotspot {
            palette::WHITE
        } else {
            palette::NEON_CYAN_OSC
        };
        draw_hotspot_highlight(scene, emissive, hov_id, w, h, s, col, false);
    }
}

fn draw_room_shell(scene: &mut vello::Scene, w: f64, h: f64, s: f64, ink: f64) {
    // Wall gradient
    let wall_grad = Gradient::new_linear((0.0, 0.0), (0.0, h * 0.90)).with_stops([
        ColorStop::from((0.0, Color::from_rgba8(54, 62, 86, 255))),
        ColorStop::from((0.55, Color::from_rgba8(42, 49, 70, 255))),
        ColorStop::from((1.0, Color::from_rgba8(31, 36, 54, 255))),
    ]);
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        &Brush::Gradient(wall_grad),
        None,
        &Rect::new(0.0, 0.0, w, h * 0.91),
    );

    // Ceiling trim
    let ceil = Rect::new(0.0, 0.0, w, h * 0.045);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(30, 35, 50, 255), None, &ceil);
    scene.stroke(
        &Stroke::new(ink),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &Line::new((0.0, ceil.y1), (w, ceil.y1)),
    );
    scene.stroke(
        &Stroke::new(1.5 * s),
        Affine::IDENTITY,
        Color::from_rgba8(72, 82, 110, 180),
        None,
        &Line::new((0.0, ceil.y1 + 8.0 * s), (w, ceil.y1 + 8.0 * s)),
    );

    // Baseboard & warm wooden floor
    let base_y0 = h * 0.875;
    let floor_y0 = h * 0.915;
    let baseboard = Rect::new(0.0, base_y0, w, floor_y0);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(32, 37, 52, 255), None, &baseboard);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &baseboard);

    let floor = Rect::new(0.0, floor_y0, w, h);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(78, 56, 44, 255), None, &floor);
    scene.stroke(
        &Stroke::new(ink),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &Line::new((0.0, floor_y0), (w, floor_y0)),
    );
    for i in 1..6 {
        let px = w * (i as f64 / 6.0);
        scene.stroke(
            &Stroke::new(1.5 * s),
            Affine::IDENTITY,
            Color::from_rgba8(44, 31, 24, 210),
            None,
            &Line::new((px, floor_y0), (px - 22.0 * s, h)),
        );
    }
}

fn draw_anechoic_door(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    w: f64,
    h: f64,
    s: f64,
    ink: f64,
    time_secs: f32,
) {
    // "CHAMBER" glowing cyan lightbox sign above door
    let sign_r = Rect::new(w * 0.068, h * 0.125, w * 0.202, h * 0.180);
    let sign_rect = RoundedRect::from_rect(sign_r, 5.0 * s);
    let flicker = 0.88 + 0.12 * (time_secs * 2.5).sin();
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(14, 22, 30, 255),
        None,
        &sign_rect,
    );
    let glow_rect = RoundedRect::new(
        sign_r.x0 + 4.0 * s,
        sign_r.y0 + 4.0 * s,
        sign_r.x1 - 4.0 * s,
        sign_r.y1 - 4.0 * s,
        3.0 * s,
    );
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.28 * flicker),
        None,
        &glow_rect,
    );
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &sign_rect);
    scene.stroke(
        &Stroke::new(2.0 * s),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.9 * flicker),
        None,
        &glow_rect,
    );
    emissive.stroke(
        &Stroke::new(3.2 * s),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.85 * flicker),
        None,
        &glow_rect,
    );
    draw_vector_text_centered(
        scene,
        Some(emissive),
        "CHAMBER",
        Point::new((sign_r.x0 + sign_r.x1) * 0.5, (sign_r.y0 + sign_r.y1) * 0.5),
        1.05 * s,
        palette::NEON_CYAN_OSC,
        Some(palette::INK_PRIMARY),
        0.75 * flicker,
    );

    // Industrial steel door frame + inner door slab
    let frame = Rect::new(w * 0.048, h * 0.205, w * 0.222, h * 0.925);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(44, 50, 66, 255), None, &frame);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &frame);

    let slab = Rect::new(w * 0.064, h * 0.228, w * 0.206, h * 0.915);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(32, 37, 50, 255), None, &slab);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &slab);

    // 2x5 checkerboard acoustic foam wedge tiles
    let pad = 8.0 * s;
    let inner = Rect::new(slab.x0 + pad, slab.y0 + pad, slab.x1 - pad, slab.y1 - pad);
    let cw = inner.width() / 2.0;
    let ch = inner.height() / 5.0;
    for row in 0..5 {
        for col in 0..2 {
            let tx = inner.x0 + col as f64 * cw;
            let ty = inner.y0 + row as f64 * ch;
            let tile = Rect::new(tx + 2.0 * s, ty + 2.0 * s, tx + cw - 2.0 * s, ty + ch - 2.0 * s);
            scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(38, 44, 58, 255), None, &tile);
            scene.stroke(&Stroke::new(1.5 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &tile);
            let horizontal = (row + col) % 2 == 0;
            for k in 1..4 {
                let frac = k as f64 / 4.0;
                let line = if horizontal {
                    Line::new((tile.x0, tile.y0 + tile.height() * frac), (tile.x1, tile.y0 + tile.height() * frac))
                } else {
                    Line::new((tile.x0 + tile.width() * frac, tile.y0), (tile.x0 + tile.width() * frac, tile.y1))
                };
                scene.stroke(&Stroke::new(1.4 * s), Affine::IDENTITY, Color::from_rgba8(62, 70, 90, 255), None, &line);
            }
        }
    }

    // Silver door handle plate on right side
    let plate = RoundedRect::new(w * 0.168, h * 0.545, w * 0.196, h * 0.635, 3.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(116, 126, 146, 255), None, &plate);
    scene.stroke(&Stroke::new(ink * 0.8), Affine::IDENTITY, palette::INK_PRIMARY, None, &plate);
    let lever = RoundedRect::new(w * 0.148, h * 0.562, w * 0.186, h * 0.576, 3.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(168, 178, 196, 255), None, &lever);
    scene.stroke(&Stroke::new(ink * 0.75), Affine::IDENTITY, palette::INK_PRIMARY, None, &lever);
}

fn draw_stage_corkboard(
    scene: &mut vello::Scene,
    w: f64,
    h: f64,
    s: f64,
    ink: f64,
    act_id: u8,
) {
    let outer = Rect::new(w * 0.258, h * 0.285, w * 0.462, h * 0.535);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(102, 74, 52, 255), None, &outer);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &outer);

    let cork = Rect::new(
        outer.x0 + 8.0 * s,
        outer.y0 + 8.0 * s,
        outer.x1 - 8.0 * s,
        outer.y1 - 8.0 * s,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(146, 108, 76, 255), None, &cork);
    scene.stroke(&Stroke::new(1.5 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &cork);

    // Berlin U-Bahn transit map cream paper sheet
    let map_r = Rect::new(
        cork.x0 + 14.0 * s,
        cork.y0 + 14.0 * s,
        cork.x0 + cork.width() * 0.74,
        cork.y1 - 12.0 * s,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(216, 212, 204, 255), None, &map_r);
    scene.stroke(&Stroke::new(1.8 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &map_r);

    // Transit lines inside map
    let line_colors = [
        (palette::NEON_CYAN_OSC, 0.22, 0.78, 0.78, 0.25),
        (palette::SODIUM_AMBER, 0.14, 0.44, 0.88, 0.48),
        (palette::ACID_MAGENTA, 0.30, 0.15, 0.68, 0.85),
        (palette::PHASE_VIOLET, 0.18, 0.65, 0.84, 0.62),
    ];
    for (idx, (col, x0, y0, x1, y1)) in line_colors.iter().enumerate() {
        let p0 = Point::new(map_r.x0 + map_r.width() * x0, map_r.y0 + map_r.height() * y0);
        let pm = Point::new(map_r.x0 + map_r.width() * 0.5, map_r.y0 + map_r.height() * ((y0 + y1) * 0.5));
        let p1 = Point::new(map_r.x0 + map_r.width() * x1, map_r.y0 + map_r.height() * y1);
        let mut route = BezPath::new();
        route.move_to(p0);
        route.line_to(pm);
        route.line_to(p1);
        scene.stroke(&Stroke::new(2.2 * s), Affine::IDENTITY, *col, None, &route);
        if idx + 1 == act_id as usize {
            scene.fill(Fill::NonZero, Affine::IDENTITY, palette::INK_PRIMARY, None, &Ellipse::new(pm, (4.0 * s, 4.0 * s), 0.0));
        }
    }

    // Red Eviction Notice pinned upper-right
    let notice = Rect::new(
        cork.x0 + cork.width() * 0.70,
        cork.y0 + 10.0 * s,
        cork.x1 - 12.0 * s,
        cork.y0 + cork.height() * 0.62,
    );
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(217, 59, 78, 255), None, &notice);
    scene.stroke(&Stroke::new(1.6 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &notice);
    for l_i in 0..4 {
        let ly = notice.y0 + (12.0 + l_i as f64 * 8.0) * s;
        scene.stroke(
            &Stroke::new(1.4 * s),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &Line::new((notice.x0 + 6.0 * s, ly), (notice.x1 - 6.0 * s, ly)),
        );
    }
    let pin = Ellipse::new(((notice.x0 + notice.x1) * 0.5, notice.y0 + 4.0 * s), (3.2 * s, 3.2 * s), 0.0);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::SODIUM_AMBER, None, &pin);
}

fn draw_berlin_window(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    w: f64,
    h: f64,
    s: f64,
    ink: f64,
    time_secs: f32,
) {
    let win_outer = Rect::new(w * 0.585, h * 0.130, w * 0.805, h * 0.635);
    let glass = Rect::new(
        win_outer.x0 + 12.0 * s,
        win_outer.y0 + 12.0 * s,
        win_outer.x1 - 12.0 * s,
        win_outer.y1 - 14.0 * s,
    );

    // Outer frame
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(54, 62, 82, 255), None, &win_outer);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &win_outer);

    // Night Berlin sky inside glass
    let sky = Gradient::new_linear((0.0, glass.y0), (0.0, glass.y1)).with_stops([
        ColorStop::from((0.0, Color::from_rgba8(14, 18, 34, 255))),
        ColorStop::from((0.65, Color::from_rgba8(24, 33, 60, 255))),
        ColorStop::from((1.0, Color::from_rgba8(34, 46, 80, 255))),
    ]);
    scene.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(sky), None, &glass);

    // Clip outside details cleanly to glass bounds
    scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &glass);

    // Distant Fernsehturm silhouette on right pane
    let turm_x = glass.x0 + glass.width() * 0.74;
    let turm_bot = glass.y1;
    let turm_top = glass.y0 + glass.height() * 0.16;
    let sphere_y = glass.y0 + glass.height() * 0.42;
    scene.stroke(
        &Stroke::new(4.2 * s),
        Affine::IDENTITY,
        Color::from_rgba8(24, 31, 54, 255),
        None,
        &Line::new((turm_x, turm_bot), (turm_x, turm_top)),
    );
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(24, 31, 54, 255),
        None,
        &Ellipse::new((turm_x, sphere_y), (11.0 * s, 11.0 * s), 0.0),
    );
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(palette::ACID_MAGENTA, 0.75),
        None,
        &Ellipse::new((turm_x, turm_top), (2.2 * s, 2.2 * s), 0.0),
    );

    // Altbau silhouettes + neon Späti shopfront below
    let b_left = Rect::new(glass.x0, glass.y1 - glass.height() * 0.34, glass.x0 + glass.width() * 0.36, glass.y1);
    let b_right = Rect::new(glass.x0 + glass.width() * 0.56, glass.y1 - glass.height() * 0.28, glass.x1, glass.y1);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(26, 33, 52, 255), None, &b_left);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(26, 33, 52, 255), None, &b_right);

    let spati_cyan = Rect::new(b_right.x0 + 16.0 * s, glass.y1 - 24.0 * s, b_right.x0 + 38.0 * s, glass.y1 - 12.0 * s);
    let spati_mag = Rect::new(b_right.x0 + 44.0 * s, glass.y1 - 24.0 * s, b_right.x0 + 64.0 * s, glass.y1 - 12.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::NEON_CYAN_OSC, None, &spati_cyan);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::ACID_MAGENTA, None, &spati_mag);
    emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(palette::NEON_CYAN_OSC, 0.75), None, &spati_cyan);
    emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(palette::ACID_MAGENTA, 0.75), None, &spati_mag);

    // Sodium-amber streetlamp cone on left pane
    let lamp_p = Point::new(glass.x0 + glass.width() * 0.30, glass.y0 + glass.height() * 0.62);
    let mut cone = BezPath::new();
    cone.move_to(lamp_p);
    cone.line_to(Point::new(lamp_p.x + 36.0 * s, glass.y1));
    cone.line_to(Point::new(lamp_p.x - 36.0 * s, glass.y1));
    cone.close_path();
    let cone_grad = Gradient::new_linear(lamp_p, (lamp_p.x, glass.y1)).with_stops([
        ColorStop::from((0.0, palette::with_alpha(palette::SODIUM_AMBER, 0.62))),
        ColorStop::from((1.0, palette::with_alpha(palette::SODIUM_AMBER, 0.04))),
    ]);
    scene.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(cone_grad), None, &cone);
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::SODIUM_AMBER,
        None,
        &Ellipse::new(lamp_p, (4.5 * s, 3.0 * s), 0.0),
    );

    // Animated diagonal rain streaks
    for i in 0..22 {
        let seed = i as f64 * 41.3 + 7.1;
        let rx = glass.x0 + (seed * 17.7 + time_secs as f64 * 40.0).rem_euclid(glass.width());
        let ry = glass.y0 + (seed * 31.1 + time_secs as f64 * 260.0).rem_euclid(glass.height());
        scene.stroke(
            &Stroke::new(1.1 * s),
            Affine::IDENTITY,
            palette::with_alpha(palette::CRYO_ICE, 0.35),
            None,
            &Line::new((rx, ry), (rx - 7.0 * s, ry + 18.0 * s)),
        );
    }

    scene.pop_layer();

    // Window wooden mullions (4-pane cross) + sill
    let mid_x = (glass.x0 + glass.x1) * 0.5;
    let mid_y = glass.y0 + glass.height() * 0.42;
    let v_mul = Rect::new(mid_x - 4.0 * s, glass.y0, mid_x + 4.0 * s, glass.y1);
    let h_mul = Rect::new(glass.x0, mid_y - 4.0 * s, glass.x1, mid_y + 4.0 * s);
    for mul in [v_mul, h_mul] {
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(62, 70, 92, 255), None, &mul);
        scene.stroke(&Stroke::new(ink * 0.8), Affine::IDENTITY, palette::INK_PRIMARY, None, &mul);
    }
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &glass);

    let sill = Rect::new(win_outer.x0 - 8.0 * s, win_outer.y1 - 8.0 * s, win_outer.x1 + 8.0 * s, win_outer.y1 + 6.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(72, 82, 106, 255), None, &sill);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &sill);
}

fn draw_radiator(scene: &mut vello::Scene, w: f64, h: f64, s: f64, ink: f64) {
    let rad = Rect::new(w * 0.605, h * 0.665, w * 0.785, h * 0.870);
    let ribs = 11;
    let rib_w = rad.width() / ribs as f64;
    for i in 0..ribs {
        let rx = rad.x0 + i as f64 * rib_w;
        let rib = RoundedRect::new(rx + 1.5 * s, rad.y0, rx + rib_w - 1.5 * s, rad.y1, 3.0 * s);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(54, 62, 80, 255), None, &rib);
        scene.stroke(&Stroke::new(ink * 0.7), Affine::IDENTITY, palette::INK_PRIMARY, None, &rib);
    }
}

fn draw_upgrades_rack(scene: &mut vello::Scene, w: f64, h: f64, s: f64, ink: f64) {
    let bar_r = Rect::new(w * 0.822, h * 0.375, w * 0.962, h * 0.398);
    let bar = RoundedRect::from_rect(bar_r, 3.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(64, 72, 92, 255), None, &bar);
    scene.stroke(&Stroke::new(ink * 0.8), Affine::IDENTITY, palette::INK_PRIMARY, None, &bar);

    let cable_cols = [
        palette::ACID_MAGENTA,
        palette::NEON_CYAN_OSC,
        palette::SODIUM_AMBER,
        palette::PHASE_VIOLET,
    ];
    for (i, col) in cable_cols.iter().enumerate() {
        let px = bar_r.x0 + (16.0 + i as f64 * 28.0) * s;
        let py = bar_r.y1;
        let loop_r_x = 11.0 * s;
        let loop_r_y = 32.0 * s;
        let ell = Ellipse::new((px, py + loop_r_y * 0.85), (loop_r_x, loop_r_y), 0.0);
        scene.stroke(&Stroke::new(3.8 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &ell);
        scene.stroke(&Stroke::new(2.2 * s), Affine::IDENTITY, *col, None, &ell);
        // Peg knob
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(140, 150, 170, 255), None, &Ellipse::new((px, py - 5.0 * s), (3.5 * s, 3.5 * s), 0.0));
    }

    // Hanging studio headphones on right hook
    let hx = bar_r.x1 - 22.0 * s;
    let hy = bar_r.y1 + 26.0 * s;
    let band = Ellipse::new((hx, hy), (15.0 * s, 22.0 * s), 0.0);
    scene.stroke(&Stroke::new(4.0 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &band);
    scene.stroke(&Stroke::new(2.2 * s), Affine::IDENTITY, Color::from_rgba8(68, 76, 98, 255), None, &band);
    for side in [-1.0, 1.0] {
        let cup = Ellipse::new((hx + side * 14.0 * s, hy + 14.0 * s), (5.5 * s, 8.5 * s), 0.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(32, 38, 52, 255), None, &cup);
        scene.stroke(&Stroke::new(1.8 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &cup);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_desk_chair_and_aoi(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    w: f64,
    h: f64,
    s: f64,
    ink: f64,
    clock_phase: f32,
    aoi_palette: AoiPaletteId,
) {
    let pal = aoi_palette_colors(aoi_palette);
    let cx = w * 0.545;
    let nod = ((clock_phase * TAU).sin() as f64) * 3.2 * s;
    let sway = ((clock_phase * std::f32::consts::PI).cos() as f64) * 2.0 * s;

    // Chair backrest behind Aoi
    let chair_back = RoundedRect::new(cx - 56.0 * s, h * 0.565, cx + 22.0 * s, h * 0.755, 10.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(34, 40, 54, 255), None, &chair_back);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &chair_back);

    // Chair stem & legs under desk
    let stem = Rect::new(cx - 8.0 * s, h * 0.78, cx + 8.0 * s, h * 0.93);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(24, 28, 38, 255), None, &stem);

    // Seated Aoi thighs/legs visible below desk front rail
    for dx in [-18.0 * s, 14.0 * s] {
        let leg = RoundedRect::new(cx + dx - 12.0 * s, h * 0.77, cx + dx + 12.0 * s, h * 0.93, 6.0 * s);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(24, 29, 44, 255), None, &leg);
        scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &leg);
    }

    // Aoi Torso (olive MA-1 jacket or unlocked cosmetic palette)
    let shoulder_y = h * 0.595 + nod * 0.35;
    let mut torso = BezPath::new();
    torso.move_to(Point::new(cx - 48.0 * s, h * 0.735));
    torso.line_to(Point::new(cx - 40.0 * s, shoulder_y));
    torso.line_to(Point::new(cx + 40.0 * s, shoulder_y));
    torso.line_to(Point::new(cx + 48.0 * s, h * 0.735));
    torso.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, pal.sleeve_lit, None, &torso);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &torso);

    // Dark inner shirt V-neck & jacket collar
    let mut tee = BezPath::new();
    tee.move_to(Point::new(cx - 17.0 * s, shoulder_y));
    tee.line_to(Point::new(cx + 17.0 * s, shoulder_y));
    tee.line_to(Point::new(cx + 15.0 * s, h * 0.735));
    tee.line_to(Point::new(cx - 15.0 * s, h * 0.735));
    tee.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::INK_SECONDARY, None, &tee);

    // Headphones resting around Aoi's neck
    for side in [-1.0, 1.0] {
        let cup = Ellipse::new((cx + side * 21.0 * s, shoulder_y + 7.0 * s), (8.0 * s, 11.0 * s), 0.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(44, 52, 70, 255), None, &cup);
        scene.stroke(&Stroke::new(ink * 0.8), Affine::IDENTITY, palette::INK_PRIMARY, None, &cup);
        emissive.stroke(
            &Stroke::new(1.6 * s),
            Affine::IDENTITY,
            palette::with_alpha(pal.accent, 0.7),
            None,
            &Ellipse::new((cx + side * 21.0 * s, shoulder_y + 7.0 * s), (4.5 * s, 6.5 * s), 0.0),
        );
    }

    // Neck + Head + Asymmetrical Dark Indigo Bob + Smiling Anime Face
    let head_c = Point::new(cx + sway * 0.4, h * 0.556 + nod);
    let neck = Rect::new(head_c.x - 6.5 * s, head_c.y + 12.0 * s, head_c.x + 6.5 * s, shoulder_y + 4.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::SKIN_LIGHT, None, &neck);
    scene.stroke(&Stroke::new(ink * 0.75), Affine::IDENTITY, palette::INK_PRIMARY, None, &neck);

    // Back hair bob silhouette (fuller anime bob framing shoulders)
    let mut hair_back = BezPath::new();
    hair_back.move_to(Point::new(head_c.x - 32.0 * s, head_c.y + 22.0 * s));
    hair_back.line_to(Point::new(head_c.x - 33.0 * s, head_c.y - 8.0 * s));
    hair_back.quad_to(Point::new(head_c.x, head_c.y - 40.0 * s), Point::new(head_c.x + 33.0 * s, head_c.y - 8.0 * s));
    hair_back.line_to(Point::new(head_c.x + 32.0 * s, head_c.y + 24.0 * s));
    hair_back.line_to(Point::new(head_c.x + 18.0 * s, head_c.y + 16.0 * s));
    hair_back.line_to(Point::new(head_c.x - 18.0 * s, head_c.y + 16.0 * s));
    hair_back.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::AOI_HAIR_INDIGO, None, &hair_back);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &hair_back);

    // Anime chin/jaw face silhouette
    let mut face = BezPath::new();
    face.move_to(Point::new(head_c.x - 21.0 * s, head_c.y - 8.0 * s));
    face.quad_to(Point::new(head_c.x, head_c.y - 24.0 * s), Point::new(head_c.x + 21.0 * s, head_c.y - 8.0 * s));
    face.line_to(Point::new(head_c.x + 19.0 * s, head_c.y + 11.0 * s));
    face.quad_to(Point::new(head_c.x, head_c.y + 26.0 * s), Point::new(head_c.x - 19.0 * s, head_c.y + 11.0 * s));
    face.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::SKIN_LIGHT, None, &face);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &face);

    // Expressive anime eyes & cheerful smile
    for side in [-1.0, 1.0] {
        let ex = head_c.x + side * 8.5 * s;
        let ey = head_c.y + 4.5 * s;
        // Upper lash arc
        scene.stroke(
            &Stroke::new(2.2 * s).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &Line::new((ex - 4.5 * s, ey - 3.2 * s), (ex + 4.5 * s, ey - 2.6 * s)),
        );
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(32, 34, 62, 255), None, &Ellipse::new((ex, ey + 0.5 * s), (3.4 * s, 4.4 * s), 0.0));
        scene.fill(Fill::NonZero, Affine::IDENTITY, palette::WHITE, None, &Ellipse::new((ex - 1.0 * s, ey - 1.2 * s), (1.2 * s, 1.4 * s), 0.0));
    }
    let mut smile = BezPath::new();
    smile.move_to(Point::new(head_c.x - 5.0 * s, head_c.y + 13.5 * s));
    smile.quad_to(Point::new(head_c.x, head_c.y + 18.0 * s), Point::new(head_c.x + 5.5 * s, head_c.y + 13.5 * s));
    scene.stroke(&Stroke::new(1.8 * s).with_caps(Cap::Round), Affine::IDENTITY, palette::INK_PRIMARY, None, &smile);

    // Front indigo bangs + highlight sheen
    let mut bangs = BezPath::new();
    bangs.move_to(Point::new(head_c.x - 27.0 * s, head_c.y + 10.0 * s));
    bangs.line_to(Point::new(head_c.x - 25.0 * s, head_c.y - 20.0 * s));
    bangs.quad_to(Point::new(head_c.x, head_c.y - 34.0 * s), Point::new(head_c.x + 26.0 * s, head_c.y - 18.0 * s));
    bangs.line_to(Point::new(head_c.x + 27.0 * s, head_c.y + 14.0 * s));
    bangs.line_to(Point::new(head_c.x + 17.0 * s, head_c.y - 5.0 * s));
    bangs.line_to(Point::new(head_c.x + 5.0 * s, head_c.y - 2.0 * s));
    bangs.line_to(Point::new(head_c.x - 6.0 * s, head_c.y - 6.0 * s));
    bangs.line_to(Point::new(head_c.x - 16.0 * s, head_c.y - 1.0 * s));
    bangs.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::AOI_HAIR_INDIGO, None, &bangs);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &bangs);
    scene.stroke(
        &Stroke::new(2.5 * s).with_caps(Cap::Round),
        Affine::IDENTITY,
        palette::AOI_HAIR_HIGHLIGHT,
        None,
        &Line::new((head_c.x - 14.0 * s, head_c.y - 16.0 * s), (head_c.x + 12.0 * s, head_c.y - 16.0 * s)),
    );

    // 2-segment bent arms reaching gracefully onto the Lead Synth keys
    for (sh_x, elb_x, hand_x) in [(-42.0 * s, -48.0 * s, -22.0 * s), (42.0 * s, 52.0 * s, 28.0 * s)] {
        let sh = Point::new(cx + sh_x, shoulder_y + 14.0 * s);
        let elb = Point::new(cx + elb_x, h * 0.695);
        let hand = Point::new(cx + hand_x, h * 0.718);
        let mut arm = BezPath::new();
        arm.move_to(sh);
        arm.line_to(elb);
        arm.line_to(hand);
        scene.stroke(
            &Stroke::new(15.0 * s).with_caps(Cap::Round).with_join(Join::Round),
            Affine::IDENTITY,
            palette::INK_PRIMARY,
            None,
            &arm,
        );
        scene.stroke(
            &Stroke::new(11.0 * s).with_caps(Cap::Round).with_join(Join::Round),
            Affine::IDENTITY,
            pal.sleeve_lit,
            None,
            &arm,
        );
        let palm = Ellipse::new(hand, (6.0 * s, 4.5 * s), 0.0);
        scene.fill(Fill::NonZero, Affine::IDENTITY, palette::SKIN_LIGHT, None, &palm);
        scene.stroke(&Stroke::new(1.8 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &palm);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_desk_and_hardware(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    w: f64,
    h: f64,
    s: f64,
    ink: f64,
    active_channels: [bool; 8],
    telemetry: &AudioTelemetry,
    clock_phase: f32,
) {
    // Desk frame legs & wood tabletop
    let desk_top = Rect::new(w * 0.215, h * 0.745, w * 0.968, h * 0.780);
    for lx in [w * 0.235, w * 0.935] {
        let leg = Rect::new(lx, desk_top.y1, lx + 12.0 * s, h * 0.96);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(28, 33, 46, 255), None, &leg);
        scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &leg);
    }
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(124, 86, 62, 255), None, &desk_top);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &desk_top);

    // Draped black audio cables under desk
    for (x0, x1) in [(0.30, 0.44), (0.58, 0.75), (0.80, 0.92)] {
        let mut cable = BezPath::new();
        cable.move_to(Point::new(w * x0, desk_top.y1));
        cable.quad_to(
            Point::new(w * ((x0 + x1) * 0.5), desk_top.y1 + 36.0 * s),
            Point::new(w * x1, desk_top.y1),
        );
        scene.stroke(&Stroke::new(2.8 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &cable);
    }

    // Articulated Warm Desk Lamp (left-center of desk)
    let lamp_base = Point::new(w * 0.395, desk_top.y0);
    let lamp_elbow = Point::new(w * 0.365, h * 0.58);
    let lamp_head = Point::new(w * 0.435, h * 0.485);
    let mut arm = BezPath::new();
    arm.move_to(lamp_base);
    arm.line_to(lamp_elbow);
    arm.line_to(lamp_head);
    scene.stroke(&Stroke::new(6.0 * s).with_caps(Cap::Round).with_join(Join::Round), Affine::IDENTITY, palette::INK_PRIMARY, None, &arm);
    scene.stroke(&Stroke::new(3.2 * s).with_caps(Cap::Round).with_join(Join::Round), Affine::IDENTITY, Color::from_rgba8(74, 84, 104, 255), None, &arm);

    let bulb = Point::new(lamp_head.x + 12.0 * s, lamp_head.y + 12.0 * s);
    let mut cone = BezPath::new();
    cone.move_to(bulb);
    cone.line_to(Point::new(w * 0.58, desk_top.y0));
    cone.line_to(Point::new(w * 0.38, desk_top.y0));
    cone.close_path();
    let lamp_grad = Gradient::new_linear(bulb, (bulb.x, desk_top.y0)).with_stops([
        ColorStop::from((0.0, palette::with_alpha(palette::SODIUM_AMBER, 0.45))),
        ColorStop::from((1.0, palette::with_alpha(palette::SODIUM_AMBER, 0.04))),
    ]);
    scene.fill(Fill::NonZero, Affine::IDENTITY, &Brush::Gradient(lamp_grad), None, &cone);

    let mut shade = BezPath::new();
    shade.move_to(Point::new(lamp_head.x - 8.0 * s, lamp_head.y - 6.0 * s));
    shade.line_to(Point::new(lamp_head.x + 22.0 * s, lamp_head.y + 4.0 * s));
    shade.line_to(Point::new(lamp_head.x + 12.0 * s, lamp_head.y + 22.0 * s));
    shade.line_to(Point::new(lamp_head.x - 10.0 * s, lamp_head.y + 8.0 * s));
    shade.close_path();
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(52, 60, 76, 255), None, &shade);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &shade);
    emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::SODIUM_AMBER, None, &Ellipse::new(bulb, (7.0 * s, 5.0 * s), 0.0));

    // Left & Right Studio Monitor Speakers (with live cyan/magenta audio woofer rings)
    let sub_pulse = 1.0 + telemetry.sub_bass_energy.clamp(0.0, 1.0) as f64 * 0.14;
    let mid_pulse = 1.0 + telemetry.mid_energy.clamp(0.0, 1.0) as f64 * 0.14;
    for rect_norm in [hotspot_rect(StudioHotspotId::StudioMonitors), SECONDARY_MONITOR_RECT] {
        let spk = rect_from_norm(rect_norm, w, h);
        let box_r = RoundedRect::new(spk.x0, spk.y0, spk.x1, spk.y1, 6.0 * s);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(34, 40, 56, 255), None, &box_r);
        scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &box_r);

        let cx = (spk.x0 + spk.x1) * 0.5;
        let tw_y = spk.y0 + spk.height() * 0.27;
        let wf_y = spk.y0 + spk.height() * 0.66;
        let tw_r = spk.width() * 0.16 * mid_pulse;
        let wf_r = spk.width() * 0.28 * sub_pulse;

        for (cy, r, col_a, col_b) in [
            (tw_y, tw_r, palette::NEON_CYAN_OSC, palette::ACID_MAGENTA),
            (wf_y, wf_r, palette::ACID_MAGENTA, palette::NEON_CYAN_OSC),
        ] {
            let cone_ell = Ellipse::new((cx, cy), (r, r), 0.0);
            scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(20, 24, 34, 255), None, &cone_ell);
            let ring_grad = Gradient::new_linear((cx - r, cy), (cx + r, cy)).with_stops([
                ColorStop::from((0.0, col_a)),
                ColorStop::from((1.0, col_b)),
            ]);
            let ring_brush = Brush::Gradient(ring_grad);
            scene.stroke(&Stroke::new(2.6 * s), Affine::IDENTITY, &ring_brush, None, &cone_ell);
            emissive.stroke(&Stroke::new(3.0 * s), Affine::IDENTITY, &ring_brush, None, &cone_ell);
        }
    }

    // CH4: Amber 4-Bar Drum Machine
    let drum_r = rect_from_norm(hotspot_rect(StudioHotspotId::DrumMachine), w, h);
    let drum_box = RoundedRect::new(drum_r.x0, drum_r.y0, drum_r.x1, drum_r.y1, 4.0 * s);
    let beat_on = active_channels[3];
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(42, 44, 58, 255), None, &drum_box);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &drum_box);
    let active_step = ((clock_phase * 8.0) as usize) % 8;
    for st in 0..8 {
        let sx = drum_r.x0 + 10.0 * s + st as f64 * ((drum_r.width() - 20.0 * s) / 8.0);
        let sy = drum_r.y0 + drum_r.height() * 0.45;
        let pad = Rect::new(sx, sy, sx + 9.0 * s, sy + 8.0 * s);
        let lit = beat_on && (st == active_step || st % 2 == 0);
        let col = if st == active_step && beat_on {
            palette::WHITE
        } else if lit {
            palette::SODIUM_AMBER
        } else {
            Color::from_rgba8(68, 60, 52, 255)
        };
        scene.fill(Fill::NonZero, Affine::IDENTITY, col, None, &pad);
        if lit {
            emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(palette::SODIUM_AMBER, 0.8), None, &pad);
        }
    }

    // CH1: Cyan Lead Synth Keyboard
    let lead_r = rect_from_norm(hotspot_rect(StudioHotspotId::LeadSynth), w, h);
    let lead_box = RoundedRect::new(lead_r.x0, lead_r.y0, lead_r.x1, lead_r.y1, 4.0 * s);
    let lead_on = active_channels[0];
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(28, 42, 54, 255), None, &lead_box);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &lead_box);
    let kb_rect = Rect::new(lead_r.x0 + 8.0 * s, lead_r.y0 + lead_r.height() * 0.44, lead_r.x1 - 50.0 * s, lead_r.y1 - 6.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(220, 228, 238, 255), None, &kb_rect);
    for k in 1..10 {
        let kx = kb_rect.x0 + k as f64 * (kb_rect.width() / 10.0);
        scene.stroke(&Stroke::new(1.2 * s), Affine::IDENTITY, palette::INK_PRIMARY, None, &Line::new((kx, kb_rect.y0), (kx, kb_rect.y1)));
        if k % 3 != 0 {
            let b_key = Rect::new(kx - 2.5 * s, kb_rect.y0, kx + 2.5 * s, kb_rect.y0 + kb_rect.height() * 0.56);
            scene.fill(Fill::NonZero, Affine::IDENTITY, palette::INK_PRIMARY, None, &b_key);
        }
    }
    let osc_screen = Rect::new(lead_r.x1 - 42.0 * s, lead_r.y0 + 7.0 * s, lead_r.x1 - 8.0 * s, lead_r.y1 - 8.0 * s);
    let osc_col = if lead_on { palette::NEON_CYAN_OSC } else { Color::from_rgba8(42, 62, 68, 255) };
    scene.fill(Fill::NonZero, Affine::IDENTITY, palette::INK_PRIMARY, None, &osc_screen);
    scene.stroke(&Stroke::new(1.5 * s), Affine::IDENTITY, osc_col, None, &osc_screen);
    if lead_on {
        emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(palette::NEON_CYAN_OSC, 0.72), None, &osc_screen);
    }

    // CH2: Amber Bass Synth Rack
    let bass_r = rect_from_norm(hotspot_rect(StudioHotspotId::BassSynth), w, h);
    let bass_box = RoundedRect::new(bass_r.x0, bass_r.y0, bass_r.x1, bass_r.y1, 4.0 * s);
    let bass_on = active_channels[1];
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(82, 58, 38, 255), None, &bass_box);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &bass_box);
    for k in 0..5 {
        let kx = bass_r.x0 + 14.0 * s + k as f64 * ((bass_r.width() - 28.0 * s) / 4.0);
        let ky = bass_r.y0 + bass_r.height() * 0.58;
        let knob_col = if bass_on { palette::SODIUM_AMBER } else { Color::from_rgba8(78, 66, 54, 255) };
        scene.fill(Fill::NonZero, Affine::IDENTITY, knob_col, None, &Ellipse::new((kx, ky), (4.5 * s, 4.5 * s), 0.0));
        if bass_on {
            emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(palette::SODIUM_AMBER, 0.7), None, &Ellipse::new((kx, ky), (4.5 * s, 4.5 * s), 0.0));
        }
    }

    // CH3: Violet Pad Synth Module
    let pad_r = rect_from_norm(hotspot_rect(StudioHotspotId::PadSynth), w, h);
    let pad_box = RoundedRect::new(pad_r.x0, pad_r.y0, pad_r.x1, pad_r.y1, 4.0 * s);
    let pad_on = active_channels[2];
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(54, 42, 78, 255), None, &pad_box);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &pad_box);
    let pad_cols = [palette::PHASE_VIOLET, palette::NEON_CYAN_OSC, palette::ACID_MAGENTA, palette::PHASE_VIOLET];
    for r in 0..2 {
        for c in 0..4 {
            let px = pad_r.x0 + 14.0 * s + c as f64 * ((pad_r.width() - 28.0 * s) / 4.0);
            let py = pad_r.y0 + 12.0 * s + r as f64 * ((pad_r.height() - 20.0 * s) / 2.0);
            let p_sq = Rect::new(px, py, px + 14.0 * s, py + 10.0 * s);
            let col = if pad_on { pad_cols[(r + c) % 4] } else { Color::from_rgba8(44, 40, 56, 255) };
            scene.fill(Fill::NonZero, Affine::IDENTITY, col, None, &p_sq);
            if pad_on {
                emissive.fill(Fill::NonZero, Affine::IDENTITY, palette::with_alpha(col, 0.65), None, &p_sq);
            }
        }
    }

    // Reserved Rack Bays (Slots 5-8 · Acts II-V)
    let res_r = rect_from_norm(hotspot_rect(StudioHotspotId::ReservedRacks), w, h);
    let res_box = RoundedRect::new(res_r.x0, res_r.y0, res_r.x1, res_r.y1, 4.0 * s);
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(24, 28, 38, 255), None, &res_box);
    scene.stroke(&Stroke::new(ink), Affine::IDENTITY, palette::INK_PRIMARY, None, &res_box);
    for bay in 0..2 {
        let by = res_r.y0 + 10.0 * s + bay as f64 * ((res_r.height() - 20.0 * s) * 0.52);
        let slot = Rect::new(res_r.x0 + 8.0 * s, by, res_r.x1 - 8.0 * s, by + 16.0 * s);
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(14, 17, 24, 255), None, &slot);
        scene.stroke(&Stroke::new(1.2 * s), Affine::IDENTITY, Color::from_rgba8(56, 66, 90, 255), None, &slot);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hotspot_highlight(
    scene: &mut vello::Scene,
    emissive: &mut vello::Scene,
    id: StudioHotspotId,
    w: f64,
    h: f64,
    s: f64,
    col: Color,
    is_selected: bool,
) {
    let mut rects = vec![rect_from_norm(hotspot_rect(id), w, h)];
    if id == StudioHotspotId::StudioMonitors {
        rects.push(rect_from_norm(SECONDARY_MONITOR_RECT, w, h));
    }

    for r in rects {
        let pad = 4.0 * s;
        let rr = RoundedRect::new(r.x0 - pad, r.y0 - pad, r.x1 + pad, r.y1 + pad, 6.0 * s);
        let stroke_w = if is_selected { 3.2 * s } else { 2.6 * s };
        scene.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(col, 0.08),
            None,
            &rr,
        );
        scene.stroke(&Stroke::new(stroke_w), Affine::IDENTITY, col, None, &rr);
        emissive.stroke(
            &Stroke::new(stroke_w + 1.5 * s),
            Affine::IDENTITY,
            palette::with_alpha(col, 0.85),
            None,
            &rr,
        );
    }
}
