//! 2:1 isometric scene composition, static Berlin environment caching, SVG-rig assembly,
//! 4 cosmetic Aoi palettes, all 11 Act I enemy/boss archetypes, props, and audio-reactive VFX.

use game_data::{
    Act1ZoneId, AoiAnimState, AoiExpression, AoiPaletteId, BiomeKind, EnemyCatalog, EnemyKind,
    LevelDefinition, SlotType, SoundcheckMode, Waveform,
};
use glam::{Vec2, Vec3};
use kurbo::{Affine, BezPath, Cap, Ellipse, Join, Line, Point, Rect, RoundedRect, Stroke};
use rayon::prelude::*;
use synth_dsp::telemetry::AudioTelemetry;
use vello::peniko::{Brush, Color, ColorStop, Fill, Gradient};

use anim_rig::{compute_enemy_rig_pose, AoiRigPose, AoiRigState};
use engine_core::world::{
    ArenaObstacle, ClockSnapshot, EnemySnapshot, HazardKind, ObstacleKind, PhaseTetherSnapshot,
    PickupKind, PickupSnapshot, PlayerSnapshot, RailSurgeSnapshot, RenderSnapshot, SlotHudSnapshot,
    SoundcheckTelemetry, SupplyCrate, SupplyDropKind, VoltagePylon,
};
use engine_core::BeatModifiers;

use crate::particles::{RenderEffectsConfig, VisualEffectsState};
use crate::projection::{DepthSortKey, Isometric2To1, Projection25D, RenderLayer};
use crate::svg_assets::SvgLibrary;
use crate::waveform::{
    construct_iso_ring, construct_slide_ribbon, construct_static_glitch_slices,
    construct_waveform_slash,
};

/// Canonical Art Bible hex color tokens (`docs/art-bible.md`).
pub mod palette {
    use vello::peniko::Color;

    pub const INK_PRIMARY: Color = Color::from_rgba8(11, 13, 20, 255); // #0B0D14
    pub const INK_SECONDARY: Color = Color::from_rgba8(21, 25, 38, 255); // #151926
    pub const BG_NIGHT_SLATE: Color = Color::from_rgba8(18, 22, 36, 255); // #121624
    pub const CONCRETE_BRUTAL: Color = Color::from_rgba8(42, 48, 64, 255); // #2A3040
    pub const CONCRETE_SHADOW: Color = Color::from_rgba8(27, 32, 44, 255); // #1B202C
    pub const AOI_JACKET_OLIVE: Color = Color::from_rgba8(47, 58, 54, 255); // #2F3A36
    pub const AOI_JACKET_SHADOW: Color = Color::from_rgba8(29, 36, 34, 255); // #1D2422
    pub const AOI_HAIR_INDIGO: Color = Color::from_rgba8(36, 30, 66, 255); // #241E42
    pub const AOI_HAIR_HIGHLIGHT: Color = Color::from_rgba8(75, 63, 130, 255); // #4B3F82
    pub const NEON_CYAN_OSC: Color = Color::from_rgba8(0, 245, 212, 255); // #00F5D4
    pub const ACID_MAGENTA: Color = Color::from_rgba8(255, 42, 133, 255); // #FF2A85
    pub const SODIUM_AMBER: Color = Color::from_rgba8(255, 158, 44, 255); // #FF9E2C
    pub const PHASE_VIOLET: Color = Color::from_rgba8(146, 108, 255, 255); // #926CFF
    pub const BATTERY_GREEN: Color = Color::from_rgba8(61, 245, 156, 255); // #3DF59C
    pub const CRYO_ICE: Color = Color::from_rgba8(156, 246, 255, 255); // #9CF6FF
    pub const SKIN_LIGHT: Color = Color::from_rgba8(242, 215, 198, 255); // #F2D7C6
    pub const SNEAKER_SOLE: Color = Color::from_rgba8(220, 226, 236, 255); // #DCE2EC
    pub const SOCK_DARK: Color = Color::from_rgba8(24, 28, 40, 255); // #181C28
    pub const WHITE: Color = Color::from_rgba8(255, 255, 255, 255);

    #[inline]
    pub fn rgba(c: [u8; 4]) -> Color {
        Color::from_rgba8(c[0], c[1], c[2], c[3])
    }

    #[inline]
    pub fn with_alpha(c: Color, alpha: f32) -> Color {
        c.with_alpha(alpha.clamp(0.0, 1.0))
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AoiPaletteColors {
    pub sleeve_lit: Color,
    pub sleeve_shadow: Color,
    pub accent: Color,
    pub sneaker_upper: Color,
    pub sneaker_sole: Color,
    pub afterimage: Color,
    pub is_custom_tint: bool,
}

pub(crate) fn aoi_palette_colors(id: AoiPaletteId) -> AoiPaletteColors {
    match id {
        AoiPaletteId::OliveClassic => AoiPaletteColors {
            sleeve_lit: palette::AOI_JACKET_OLIVE,
            sleeve_shadow: palette::AOI_JACKET_SHADOW,
            accent: palette::NEON_CYAN_OSC,
            sneaker_upper: palette::CONCRETE_SHADOW,
            sneaker_sole: palette::CONCRETE_BRUTAL,
            afterimage: palette::NEON_CYAN_OSC,
            is_custom_tint: false,
        },
        AoiPaletteId::TokyoMidnight => AoiPaletteColors {
            sleeve_lit: Color::from_rgba8(29, 36, 59, 255),    // #1D243B
            sleeve_shadow: Color::from_rgba8(16, 21, 38, 255), // #101526
            accent: Color::from_rgba8(102, 217, 255, 255),     // #66D9FF
            sneaker_upper: Color::from_rgba8(22, 27, 46, 255),
            sneaker_sole: Color::from_rgba8(43, 53, 84, 255),
            afterimage: Color::from_rgba8(102, 217, 255, 255),
            is_custom_tint: true,
        },
        AoiPaletteId::BerlinAcid => AoiPaletteColors {
            sleeve_lit: Color::from_rgba8(35, 41, 46, 255),    // #23292E
            sleeve_shadow: Color::from_rgba8(19, 23, 26, 255), // #13171A
            accent: palette::ACID_MAGENTA,                     // #FF2A85
            sneaker_upper: Color::from_rgba8(26, 30, 36, 255),
            sneaker_sole: Color::from_rgba8(47, 54, 64, 255),
            afterimage: palette::ACID_MAGENTA,
            is_custom_tint: true,
        },
        AoiPaletteId::SodiumIndustrial => AoiPaletteColors {
            sleeve_lit: Color::from_rgba8(78, 55, 36, 255),    // #4E3724
            sleeve_shadow: Color::from_rgba8(46, 31, 19, 255), // #2E1F13
            accent: palette::SODIUM_AMBER,                     // #FF9E2C
            sneaker_upper: Color::from_rgba8(43, 33, 24, 255),
            sneaker_sole: Color::from_rgba8(71, 54, 40, 255),
            afterimage: palette::SODIUM_AMBER,
            is_custom_tint: true,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct EnvCacheKey {
    biome: BiomeKind,
    width_px: u32,
    height_px: u32,
    scale_bits: u32,
    arena_x_bits: u32,
    arena_y_bits: u32,
}

/// Caches static 2:1 isometric Berlin environment geometry per `(BiomeKind, viewport, scale)`
/// so cobblestones, Altbau facades, Hinterhof courtyards, U8 tunnels, and WG studio geometry
/// are not rebuilt each frame.
#[derive(Default)]
pub struct StaticEnvCache {
    cached: Option<(EnvCacheKey, vello::Scene, vello::Scene)>,
}

impl StaticEnvCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate(&mut self) {
        self.cached = None;
    }

    /// Returns cached `(static_base_scene, static_emissive_scene)` anchored at `camera_world = ZERO`.
    pub fn get_or_build(
        &mut self,
        biome: BiomeKind,
        viewport: Vec2,
        arena_half_size: Vec2,
        iso: Isometric2To1,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        let key = EnvCacheKey {
            biome,
            width_px: viewport.x.round() as u32,
            height_px: viewport.y.round() as u32,
            scale_bits: iso.effective_scale().to_bits(),
            arena_x_bits: arena_half_size.x.to_bits(),
            arena_y_bits: arena_half_size.y.to_bits(),
        };

        let needs_rebuild = !matches!(&self.cached, Some((k, _, _)) if *k == key);
        if needs_rebuild {
            let mut base = vello::Scene::new();
            let mut emissive = vello::Scene::new();
            let origin_iso = Isometric2To1::new(Vec2::ZERO, iso.zoom, iso.pixels_per_unit);
            build_static_environment(
                biome,
                viewport,
                arena_half_size,
                origin_iso,
                svg,
                &mut base,
                &mut emissive,
            );
            self.cached = Some((key, base, emissive));
        }

        let (_, base, emissive) = self.cached.as_ref().expect("static env cache populated");
        (base, emissive)
    }
}

/// Composes dual `vello::Scene` outputs (`base_scene` + half-res bloom `emissive_scene`)
/// from deterministic `RenderSnapshot`, `AoiRigPose`, visual-only `AudioTelemetry`,
/// and procedural `VisualEffectsState`.
pub struct SceneComposer {
    pub env_cache: StaticEnvCache,
    pub vfx: VisualEffectsState,
    pub effects_config: RenderEffectsConfig,
    pub draw_world_boss_bar: bool,
    pub sidescroll_cam: crate::projection::SideScrollCamera,
    sidescroll_cam_initialized: bool,
    pub base_scene: vello::Scene,
    pub emissive_scene: vello::Scene,
    sort_items: Vec<(DepthSortKey, SortItem)>,
}

#[derive(Debug, Clone, Copy)]
enum SortItem {
    Player,
    Enemy(usize),
    Obstacle(usize),
    VoltagePylon(usize),
    SupplyCrate(usize),
    Pickup(usize),
    Portal,
    Workbench,
    EvictionNotice,
}

impl Default for SceneComposer {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes the canonical 2:1 isometric camera for a [`RenderSnapshot`].
///
/// When inside the Neukölln WG Studio with the bottom-dock DAW open (`studio_daw_open`),
/// the camera shifts down-screen along `(+X, +Y)` equally so Aoi, the synth desk, and
/// the Holographic Soundcheck Dummy sit centered inside the unobstructed top ~42% viewport strip.
#[inline]
pub fn studio_aware_camera(
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    studio_daw_open: bool,
) -> Isometric2To1 {
    let mut cam_world = if snapshot.biome == BiomeKind::WgStudio {
        snapshot.player.pos * 0.25
    } else {
        snapshot.player.pos * 0.45
    };
    if snapshot.zone == Act1ZoneId::NeukoellnWgStudio && studio_daw_open {
        cam_world += Vec2::splat(4.4);
    }
    Isometric2To1::for_viewport(cam_world, viewport)
}

impl SceneComposer {
    pub fn new() -> Self {
        Self {
            env_cache: StaticEnvCache::new(),
            vfx: VisualEffectsState::new(),
            effects_config: RenderEffectsConfig::default(),
            draw_world_boss_bar: false,
            sidescroll_cam: crate::projection::SideScrollCamera::default(),
            sidescroll_cam_initialized: false,
            base_scene: vello::Scene::new(),
            emissive_scene: vello::Scene::new(),
            sort_items: Vec::with_capacity(128),
        }
    }

    /// Consumes `snapshot.visual_events` and advances rain, puddle ripples, particles,
    /// EMP/Beat rings, and directional camera shake by `dt` seconds.
    pub fn update_effects(
        &mut self,
        snapshot: &RenderSnapshot,
        config: RenderEffectsConfig,
        dt: f32,
    ) {
        self.effects_config = config;
        self.vfx.step(snapshot, &self.effects_config, dt);
    }

    /// Composes `base_scene` and `emissive_scene` using a smooth default 2:1 isometric camera
    /// (or automatically dispatches to 2.5D side-scrolling when `snapshot.sidescroll.is_some()`).
    pub fn compose(
        &mut self,
        snapshot: &RenderSnapshot,
        aoi_pose: &AoiRigPose,
        telemetry: &AudioTelemetry,
        viewport: Vec2,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        if snapshot.sidescroll.is_some() {
            return self.compose_sidescroll_snapshot(snapshot, aoi_pose, telemetry, viewport, svg);
        }
        let iso = studio_aware_camera(snapshot, viewport, snapshot.workbench_open);
        self.compose_with_camera(snapshot, aoi_pose, telemetry, viewport, iso, svg)
    }

    /// Composes the Fixed 2D Illustrated Studio Hub directly into `SceneComposer`'s reusable scenes.
    #[allow(clippy::too_many_arguments)]
    pub fn compose_studio_2d(
        &mut self,
        viewport: Vec2,
        act_id: u8,
        hovered_hotspot: Option<crate::studio_2d::StudioHotspotId>,
        selected_hotspot: Option<crate::studio_2d::StudioHotspotId>,
        active_channels: [bool; 8],
        telemetry: &AudioTelemetry,
        clock_phase: f32,
        time_secs: f32,
        aoi_palette: AoiPaletteId,
    ) -> (&vello::Scene, &vello::Scene) {
        self.base_scene.reset();
        self.emissive_scene.reset();
        self.sort_items.clear();
        crate::studio_2d::compose_fixed_2d_studio(
            &mut self.base_scene,
            &mut self.emissive_scene,
            viewport,
            act_id,
            hovered_hotspot,
            selected_hotspot,
            active_channels,
            telemetry,
            clock_phase,
            time_secs,
            aoi_palette,
        );
        (&self.base_scene, &self.emissive_scene)
    }

    /// Composes a live 2.5D side-scrolling scene with an explicit [`crate::projection::SideScroll25D`] camera.
    #[allow(clippy::too_many_arguments)]
    pub fn compose_sidescroll_with_camera(
        &mut self,
        snapshot: &RenderSnapshot,
        ss: &engine_core::world::SideScrollSnapshot,
        aoi_pose: &AoiRigPose,
        telemetry: &AudioTelemetry,
        viewport: Vec2,
        cam: crate::projection::SideScroll25D,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        self.base_scene.reset();
        self.emissive_scene.reset();
        self.sort_items.clear();
        crate::sidescroll::compose_sidescroll_from_snapshot(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            ss,
            aoi_pose,
            telemetry,
            viewport,
            cam,
            svg,
        );
        (&self.base_scene, &self.emissive_scene)
    }

    fn compose_sidescroll_snapshot(
        &mut self,
        snapshot: &RenderSnapshot,
        aoi_pose: &AoiRigPose,
        telemetry: &AudioTelemetry,
        viewport: Vec2,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        self.base_scene.reset();
        self.emissive_scene.reset();
        self.sort_items.clear();
        if let Some(ss) = snapshot.sidescroll.as_ref() {
            if !self.sidescroll_cam_initialized
                || self.sidescroll_cam.pos.distance(snapshot.player.pos) > 12.0
            {
                self.sidescroll_cam = crate::projection::SideScrollCamera::new(snapshot.player.pos);
                self.sidescroll_cam_initialized = true;
            }
            self.sidescroll_cam.update(
                snapshot.player.pos,
                snapshot.player.vel,
                ss.player_facing,
                ss.player_grounded,
                ss.vista_zoom_target,
                ss.camera_bounds,
                1.0 / 120.0,
            );
            let cam = self.sidescroll_cam.projection(viewport);
            crate::sidescroll::compose_sidescroll_from_snapshot(
                &mut self.base_scene,
                &mut self.emissive_scene,
                snapshot,
                ss,
                aoi_pose,
                telemetry,
                viewport,
                cam,
                svg,
            );
        }
        (&self.base_scene, &self.emissive_scene)
    }

    /// Composes a live 2:1 isometric preview scene directly from an editor [`LevelDefinition`]
    /// and [`EnemyCatalog`] with zero duplicated rendering code.
    pub fn compose_level_preview(
        &mut self,
        level: &LevelDefinition,
        catalog: &EnemyCatalog,
        active_wave_filter: Option<usize>,
        viewport: Vec2,
        iso: Isometric2To1,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        let snapshot = preview_snapshot_from_level(level, catalog, active_wave_filter);
        let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 0, 8);
        let telemetry = AudioTelemetry::default();
        if level.perspective == game_data::StagePerspective::SideScroll25D {
            let cam = crate::projection::SideScroll25D::for_viewport(
                Vec2::new(level.entry_point[0], level.entry_point[1] + 1.8),
                1.0,
            );
            let state = crate::sidescroll::SideScrollVisualState {
                scale: level.scale,
                ..Default::default()
            };
            return self.compose_sidescroll_level(
                level, &snapshot, &state, &aoi_pose, &telemetry, viewport, cam, svg,
            );
        }
        self.compose_with_camera(&snapshot, &aoi_pose, &telemetry, viewport, iso, svg)
    }

    /// Composes a 6-band *Gris*-inspired 2.5D side-scrolling scene (or Anechoic Chamber)
    /// into `base_scene` and `emissive_scene`.
    #[allow(clippy::too_many_arguments)]
    pub fn compose_sidescroll_level(
        &mut self,
        level: &LevelDefinition,
        snapshot: &RenderSnapshot,
        state: &crate::sidescroll::SideScrollVisualState,
        aoi_pose: &AoiRigPose,
        telemetry: &AudioTelemetry,
        viewport: Vec2,
        cam: crate::projection::SideScroll25D,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        self.base_scene.reset();
        self.emissive_scene.reset();
        self.sort_items.clear();
        crate::sidescroll::compose_sidescroll_scene(
            &mut self.base_scene,
            &mut self.emissive_scene,
            level,
            snapshot,
            state,
            aoi_pose,
            telemetry,
            viewport,
            cam,
            svg,
        );
        (&self.base_scene, &self.emissive_scene)
    }

    /// Composes `base_scene` and `emissive_scene` with an explicit [`Isometric2To1`] camera
    /// (automatically dispatching to 2.5D side-scrolling when `snapshot.sidescroll.is_some()`).
    pub fn compose_with_camera(
        &mut self,
        snapshot: &RenderSnapshot,
        aoi_pose: &AoiRigPose,
        telemetry: &AudioTelemetry,
        viewport: Vec2,
        iso: Isometric2To1,
        svg: &SvgLibrary,
    ) -> (&vello::Scene, &vello::Scene) {
        if snapshot.sidescroll.is_some() {
            return self.compose_sidescroll_snapshot(snapshot, aoi_pose, telemetry, viewport, svg);
        }
        self.base_scene.reset();
        self.emissive_scene.reset();
        self.sort_items.clear();

        // Apply directional screen-space camera shake by offsetting `iso.camera_world`
        // algebraically so all world/environment Z heights shift identically in screen space.
        let shake_px = self.vfx.camera_shake_offset_px();
        let scale = iso.effective_scale();
        let mut shaken_iso = iso;
        if shake_px.length_squared() > 1e-4 {
            let wx = -(shake_px.x + 2.0 * shake_px.y) / (2.0 * scale);
            let wy = (shake_px.x - 2.0 * shake_px.y) / (2.0 * scale);
            shaken_iso.camera_world += Vec2::new(wx, wy);
        }
        let zoom = shaken_iso.zoom as f64;

        // 1. Far Berlin skyline silhouette on outdoor biomes (RenderLayer::Skyline)
        if !matches!(
            snapshot.biome,
            BiomeKind::WgStudio | BiomeKind::UBahnTunnel
        ) {
            draw_berlin_skyline(
                &mut self.base_scene,
                &mut self.emissive_scene,
                viewport,
                shaken_iso,
                snapshot.biome,
                telemetry,
            );
        }

        // 2. Cached static 2:1 isometric environment appended via pure 2D camera translation
        let (static_base, static_emissive) = self.env_cache.get_or_build(
            snapshot.biome,
            viewport,
            snapshot.arena_half_size,
            shaken_iso,
            svg,
        );
        let shift_x = ((-shaken_iso.camera_world.x + shaken_iso.camera_world.y) * scale) as f64;
        let shift_y =
            ((-shaken_iso.camera_world.x - shaken_iso.camera_world.y) * 0.5 * scale) as f64;
        let cam_xform = Affine::translate((shift_x, shift_y));
        self.base_scene.append(static_base, Some(cam_xform));
        self.emissive_scene.append(static_emissive, Some(cam_xform));

        // 3. Biome-specific dynamic stage lighting, Third-Rail Surge, ripples & equalizers
        if snapshot.biome == BiomeKind::SubstationBoss
            || snapshot
                .enemies
                .iter()
                .any(|e| e.kind == EnemyKind::EvictionTransformerBoss)
        {
            draw_stage8_phase_lighting(
                &mut self.base_scene,
                &mut self.emissive_scene,
                snapshot,
                viewport,
                shaken_iso,
            );
        }
        if let Some(surge) = snapshot.rail_surge {
            draw_ubahn_rail_surge(
                &mut self.base_scene,
                &mut self.emissive_scene,
                surge,
                snapshot.arena_half_size,
                snapshot.tick,
                telemetry,
                viewport,
                shaken_iso,
            );
        }
        draw_dynamic_floor_ripples(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            telemetry,
            viewport,
            shaken_iso,
        );
        self.vfx.draw_puddle_ripples(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot.biome,
            viewport,
            shaken_iso,
        );
        draw_architectural_equalizers(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            telemetry,
            viewport,
            shaken_iso,
        );

        // 4. Pad time-dilation domes & ground shockwaves (RenderLayer::GroundShockwave)
        for pad in &snapshot.pad_fields {
            draw_pad_field(
                &mut self.base_scene,
                &mut self.emissive_scene,
                pad,
                telemetry,
                viewport,
                shaken_iso,
            );
        }

        // 5. Soft isometric contact shadows (RenderLayer::Shadow)
        draw_contact_shadow(
            &mut self.base_scene,
            shaken_iso.project_ground(snapshot.player.pos, viewport),
            24.0 * zoom,
            12.0 * zoom,
            0.55,
        );
        for obs in &snapshot.obstacles {
            let sr = (obs.radius as f64 * scale as f64 * 1.1).max(20.0 * zoom);
            draw_contact_shadow(
                &mut self.base_scene,
                shaken_iso.project_ground(obs.pos, viewport),
                sr,
                sr * 0.5,
                0.52,
            );
        }
        for pylon in &snapshot.pylons {
            draw_contact_shadow(
                &mut self.base_scene,
                shaken_iso.project_ground(pylon.pos, viewport),
                26.0 * zoom,
                13.0 * zoom,
                0.52,
            );
        }
        for crate_item in &snapshot.crates {
            draw_contact_shadow(
                &mut self.base_scene,
                shaken_iso.project_ground(crate_item.pos, viewport),
                22.0 * zoom,
                11.0 * zoom,
                0.48,
            );
        }
        for enemy in &snapshot.enemies {
            let shadow_r = (enemy.radius as f64 * scale as f64).max(16.0 * zoom);
            draw_contact_shadow(
                &mut self.base_scene,
                shaken_iso.project_ground(enemy.pos, viewport),
                shadow_r,
                shadow_r * 0.5,
                0.55,
            );
        }
        for pickup in &snapshot.pickups {
            draw_contact_shadow(
                &mut self.base_scene,
                shaken_iso.project_ground(pickup.pos, viewport),
                14.0 * zoom,
                7.0 * zoom,
                0.45,
            );
        }

        // 6. Collect & radix-sort all Y-sorted world entities (`RenderLayer::WorldY`)
        let player_depth = snapshot.player.pos.x + snapshot.player.pos.y;
        self.sort_items.push((
            DepthSortKey::new(RenderLayer::WorldY, player_depth, 1000),
            SortItem::Player,
        ));
        for (idx, obs) in snapshot.obstacles.iter().enumerate() {
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, obs.pos.x + obs.pos.y, 700 + idx as u32),
                SortItem::Obstacle(idx),
            ));
        }
        for (idx, pylon) in snapshot.pylons.iter().enumerate() {
            self.sort_items.push((
                DepthSortKey::new(
                    RenderLayer::WorldY,
                    pylon.pos.x + pylon.pos.y,
                    800 + idx as u32,
                ),
                SortItem::VoltagePylon(idx),
            ));
        }
        for (idx, crate_item) in snapshot.crates.iter().enumerate() {
            self.sort_items.push((
                DepthSortKey::new(
                    RenderLayer::WorldY,
                    crate_item.pos.x + crate_item.pos.y,
                    900 + idx as u32,
                ),
                SortItem::SupplyCrate(idx),
            ));
        }
        for (idx, enemy) in snapshot.enemies.iter().enumerate() {
            let depth = enemy.pos.x + enemy.pos.y;
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, depth, 2000 + idx as u32),
                SortItem::Enemy(idx),
            ));
        }
        for (idx, pickup) in snapshot.pickups.iter().enumerate() {
            let depth = pickup.pos.x + pickup.pos.y;
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, depth, 3000 + idx as u32),
                SortItem::Pickup(idx),
            ));
        }
        if let Some(portal_pos) = snapshot.portal_pos {
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, portal_pos.x + portal_pos.y, 500),
                SortItem::Portal,
            ));
        }
        if let Some(wb_pos) = snapshot.workbench_pos {
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, wb_pos.x + wb_pos.y, 400),
                SortItem::Workbench,
            ));
        }
        if let Some(ev_pos) = snapshot.eviction_notice_pos {
            self.sort_items.push((
                DepthSortKey::new(RenderLayer::WorldY, ev_pos.x + ev_pos.y, 450),
                SortItem::EvictionNotice,
            ));
        }

        self.sort_items.sort_unstable_by_key(|(key, _)| *key);

        // Precompute dynamic StaticGlitch scanline paths (in parallel via rayon for >= 2 enemies)
        let build_glitch_slices = |e: &engine_core::world::EnemySnapshot| -> Option<Vec<BezPath>> {
            if e.kind == EnemyKind::StaticGlitch {
                let screen_pt = shaken_iso.project_ground(e.pos, viewport);
                let rig_pose = compute_enemy_rig_pose(
                    e.kind,
                    snapshot.tick,
                    e.telegraph_ratio,
                    e.hit_flash,
                    e.staggered,
                    e.gate_breached,
                    e.boss_phase,
                    snapshot.clock.beat_pulse,
                );
                let c = Point::new(
                    screen_pt.x + rig_pose.offset.x as f64 * zoom,
                    screen_pt.y + rig_pose.offset.y as f64 * zoom,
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
            }
        };
        let enemy_glitch_paths: Vec<Option<Vec<BezPath>>> = if snapshot.enemies.len() >= 2 {
            snapshot.enemies.par_iter().map(build_glitch_slices).collect()
        } else {
            snapshot.enemies.iter().map(build_glitch_slices).collect()
        };

        for (_, item) in &self.sort_items {
            match *item {
                SortItem::Player => {
                    draw_aoi(
                        &mut self.base_scene,
                        &mut self.emissive_scene,
                        snapshot,
                        aoi_pose,
                        telemetry,
                        viewport,
                        shaken_iso,
                        svg,
                    );
                }
                SortItem::Enemy(idx) => {
                    draw_enemy(
                        &mut self.base_scene,
                        &mut self.emissive_scene,
                        &snapshot.enemies[idx],
                        enemy_glitch_paths[idx].as_deref(),
                        snapshot,
                        telemetry,
                        viewport,
                        shaken_iso,
                        svg,
                    );
                }
                SortItem::Obstacle(idx) => {
                    draw_obstacle(
                        &mut self.base_scene,
                        &snapshot.obstacles[idx],
                        viewport,
                        shaken_iso,
                        svg,
                    );
                }
                SortItem::VoltagePylon(idx) => {
                    draw_voltage_pylon(
                        &mut self.base_scene,
                        &mut self.emissive_scene,
                        &snapshot.pylons[idx],
                        snapshot.tick,
                        viewport,
                        shaken_iso,
                        svg,
                    );
                }
                SortItem::SupplyCrate(idx) => {
                    draw_supply_crate(
                        &mut self.base_scene,
                        &mut self.emissive_scene,
                        &snapshot.crates[idx],
                        viewport,
                        shaken_iso,
                        svg,
                    );
                }
                SortItem::Pickup(idx) => {
                    draw_pickup(
                        &mut self.base_scene,
                        &mut self.emissive_scene,
                        &snapshot.pickups[idx],
                        snapshot.tick,
                        viewport,
                        shaken_iso,
                    );
                }
                SortItem::Portal => {
                    if let Some(portal_pos) = snapshot.portal_pos {
                        draw_zone_portal(
                            &mut self.base_scene,
                            &mut self.emissive_scene,
                            portal_pos,
                            snapshot.portal_open,
                            snapshot.tick,
                            snapshot.clock.beat_pulse,
                            viewport,
                            shaken_iso,
                        );
                    }
                }
                SortItem::Workbench => {
                    if let Some(wb_pos) = snapshot.workbench_pos {
                        draw_workbench_marker(
                            &mut self.base_scene,
                            &mut self.emissive_scene,
                            wb_pos,
                            snapshot.tick,
                            viewport,
                            shaken_iso,
                        );
                    }
                }
                SortItem::EvictionNotice => {
                    if let Some(ev_pos) = snapshot.eviction_notice_pos {
                        draw_eviction_notice_marker(
                            &mut self.base_scene,
                            &mut self.emissive_scene,
                            ev_pos,
                            snapshot.tick,
                            viewport,
                            shaken_iso,
                        );
                    }
                }
            }
        }

        // 7. Live Phase Tether beams & Stage 8 Capacitor Tower -> Boss power beams
        draw_phase_tethers(
            &mut self.base_scene,
            &mut self.emissive_scene,
            &snapshot.phase_tethers,
            telemetry,
            viewport,
            shaken_iso,
        );
        draw_capacitor_boss_beams(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            telemetry,
            viewport,
            shaken_iso,
        );

        // 8. Foreground audio-deformed attacks, TB-303 slide ribbons, hazards & VFX particles/rings
        for ribbon in &snapshot.slide_ribbons {
            draw_slide_ribbon(
                &mut self.base_scene,
                &mut self.emissive_scene,
                ribbon,
                telemetry,
                viewport,
                shaken_iso,
            );
        }
        for attack in &snapshot.attacks {
            draw_waveform_attack(
                &mut self.base_scene,
                &mut self.emissive_scene,
                attack,
                telemetry,
                viewport,
                shaken_iso,
            );
        }
        for hazard in &snapshot.hazards {
            draw_enemy_hazard(
                &mut self.base_scene,
                &mut self.emissive_scene,
                hazard,
                telemetry,
                snapshot.tick,
                viewport,
                shaken_iso,
            );
        }
        self.vfx.draw_world_vfx(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot.player.pos,
            viewport,
            shaken_iso,
        );
        self.vfx.draw_rain(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot.biome,
            viewport,
            shaken_iso,
        );

        // 9. Diegetic aim reticle, Boss Phase header bar & floating texts (`RenderLayer::DiegeticHud`)
        draw_aim_reticle(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            viewport,
            shaken_iso,
        );
        if self.draw_world_boss_bar {
            if let Some(boss) = snapshot.enemies.iter().find(|e| {
                matches!(
                    e.kind,
                    EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss
                )
            }) {
                draw_boss_phase_bar(&mut self.base_scene, &mut self.emissive_scene, boss, viewport);
            }
        }
        draw_floating_texts(
            &mut self.base_scene,
            &mut self.emissive_scene,
            snapshot,
            viewport,
            shaken_iso,
        );

        (&self.base_scene, &self.emissive_scene)
    }
}

/// Converts a data-driven [`LevelDefinition`] and [`EnemyCatalog`] into an immutable
/// [`RenderSnapshot`] suitable for [`SceneComposer::compose_with_camera`].
///
/// When `active_wave_filter` is `Some(w)`, only enemies in wave `w` are included;
/// when `None`, enemies across all waves are previewed together.
pub fn preview_snapshot_from_level(
    level: &LevelDefinition,
    catalog: &EnemyCatalog,
    active_wave_filter: Option<usize>,
) -> RenderSnapshot {
    let mut enemies = Vec::new();
    let mut next_id = 100u64;

    for (w_idx, wave) in level.waves.iter().enumerate() {
        if let Some(filter) = active_wave_filter {
            if w_idx != filter {
                continue;
            }
        }
        for spec in &wave.enemies {
            let base = catalog.get(spec.kind);
            let max_hp = spec.hp_override.unwrap_or(base.max_hp).max(1.0);
            let max_shield = spec.shield_override.unwrap_or(base.max_shield).max(0.0);
            let max_poise = spec.poise_override.unwrap_or(base.max_poise).max(1.0);
            let gate_threshold = spec
                .gate_threshold_override
                .unwrap_or(base.gate_threshold)
                .max(0.0);
            enemies.push(EnemySnapshot {
                id: next_id,
                kind: spec.kind,
                pos: Vec2::new(spec.pos[0], spec.pos[1]),
                vel: Vec2::ZERO,
                radius: base.radius,
                hp: max_hp,
                max_hp,
                shield: max_shield,
                max_shield,
                gate_threshold,
                gate_breached: false,
                poise: max_poise,
                max_poise,
                staggered: false,
                boss_phase: 1,
                telegraph_ratio: 0.0,
                hit_flash: false,
                tethered_shielded: false,
            });
            next_id += 1;
        }
    }

    if let Some(markers) = level.studio_markers {
        if !enemies.iter().any(|e| e.kind == EnemyKind::SoundcheckDummy) {
            let base = catalog.get(EnemyKind::SoundcheckDummy);
            enemies.push(EnemySnapshot {
                id: next_id,
                kind: EnemyKind::SoundcheckDummy,
                pos: Vec2::new(markers.dummy_pos[0], markers.dummy_pos[1]),
                vel: Vec2::ZERO,
                radius: base.radius,
                hp: base.max_hp,
                max_hp: base.max_hp,
                shield: 0.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                gate_breached: false,
                poise: base.max_poise,
                max_poise: base.max_poise,
                staggered: false,
                boss_phase: 0,
                telegraph_ratio: 0.0,
                hit_flash: false,
                tethered_shielded: false,
            });
        }
    }

    // Preview Phase Linker tethers between each PhaseLinker and up to 2 nearest allies
    let mut phase_tethers = Vec::new();
    for (i, linker) in enemies.iter().enumerate() {
        if linker.kind != EnemyKind::PhaseLinker {
            continue;
        }
        let mut allies: Vec<(usize, f32)> = enemies
            .iter()
            .enumerate()
            .filter(|(j, e)| *j != i && e.kind != EnemyKind::PhaseLinker)
            .map(|(j, e)| (j, e.pos.distance_squared(linker.pos)))
            .filter(|(_, d2)| *d2 <= 9.5 * 9.5)
            .collect();
        allies.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (ally_idx, _) in allies.into_iter().take(2) {
            phase_tethers.push(PhaseTetherSnapshot {
                from: linker.pos,
                to: enemies[ally_idx].pos,
            });
        }
    }

    let obstacles = level
        .obstacles
        .iter()
        .enumerate()
        .map(|(i, o)| ArenaObstacle {
            id: 1000 + i as u64,
            pos: Vec2::new(o.pos[0], o.pos[1]),
            radius: o.radius,
            kind: o.kind,
        })
        .collect();

    let pylons = level
        .pylons
        .iter()
        .enumerate()
        .map(|(i, p)| VoltagePylon {
            id: 2000 + i as u64,
            pos: Vec2::new(p.pos[0], p.pos[1]),
            charge: 1.0,
            cooldown_ticks: 0,
        })
        .collect();

    let crates = level
        .crates
        .iter()
        .enumerate()
        .map(|(i, c)| SupplyCrate {
            id: 3000 + i as u64,
            pos: Vec2::new(c.pos[0], c.pos[1]),
            hp: c.hp,
            drop: c.drop,
        })
        .collect();

    let pickups = level
        .pickups
        .iter()
        .enumerate()
        .map(|(i, p)| PickupSnapshot {
            id: 4000 + i as u64,
            pos: Vec2::new(p.pos[0], p.pos[1]),
            kind: PickupKind::Cartridge(p.cartridge_index),
            label: p.label.clone(),
        })
        .collect();

    RenderSnapshot {
        tick: 0,
        zone: level.zone_id,
        biome: level.biome,
        level_display_name: level.display_name.clone(),
        level_subtitle: level.subtitle.clone(),
        is_custom_level: true,
        wave_index: active_wave_filter.map(|w| w as u8 + 1).unwrap_or(1),
        total_waves: level.waves.len() as u8,
        arena_half_size: Vec2::new(level.arena_half_size[0], level.arena_half_size[1]),
        portal_pos: level.exit_point.map(|p| Vec2::new(p[0], p[1])),
        portal_open: true,
        workbench_pos: level
            .studio_markers
            .map(|m| Vec2::new(m.workbench_pos[0], m.workbench_pos[1])),
        eviction_notice_pos: level
            .studio_markers
            .map(|m| Vec2::new(m.eviction_notice_pos[0], m.eviction_notice_pos[1])),
        player: PlayerSnapshot {
            pos: Vec2::new(level.entry_point[0], level.entry_point[1]),
            vel: Vec2::ZERO,
            aim_dir: Vec2::X,
            hp: 100.0,
            max_hp: 100.0,
            voice_heat: 0.0,
            overheated: false,
            crowd_resonance: 0.0,
            polyphony_used: 0.0,
            polyphony_budget: 16.0,
            harmonic_lock_active: false,
            active_bank: 0,
            anim_state: AoiAnimState::Idle,
            anim_timer_ticks: 0,
            expression: AoiExpression::Focused,
            palette: AoiPaletteId::OliveClassic,
            is_dashing: false,
            is_parrying: false,
            hit_flash: false,
            charge_progress: None,
        },
        rack_slots: std::array::from_fn(|i| SlotHudSnapshot {
            slot_type: SlotType::from_index(i).unwrap_or(SlotType::LeadArp),
            patch_name: String::new(),
            stroke_rgba: [0, 245, 212, 255],
            emissive_rgba: [0, 245, 212, 255],
            current_step: 0,
            last_step_idx: 0,
            total_steps: 16,
            range: 4.0,
            base_damage: 20.0,
            threshold_power: 20.0,
            shield_break_mult: 1.0,
            polyphony_cost: 1.0,
        }),
        enemies,
        attacks: Vec::new(),
        slide_ribbons: Vec::new(),
        pad_fields: Vec::new(),
        hazards: Vec::new(),
        obstacles,
        pylons,
        crates,
        pickups,
        floating_texts: Vec::new(),
        rail_surge: level.rail_surge.map(|rs| RailSurgeSnapshot {
            active: false,
            telegraphing: true,
            y_min: rs.y_min,
            y_max: rs.y_max,
        }),
        phase_tethers,
        visual_events: Vec::new(),
        beat_modifiers: BeatModifiers::default(),
        narrative_speaker: String::new(),
        narrative_text: String::new(),
        clock: ClockSnapshot {
            bpm: level.bpm,
            beat_phase: 0.0,
            beat_in_bar: 0,
            beat_pulse: 0.35,
            sixteenth_index: 0,
            bar_index: 0,
            half_time_remaining: 0.0,
            is_half_time: false,
        },
        soundcheck: SoundcheckTelemetry::default(),
        soundcheck_mode: SoundcheckMode::Standard,
        workbench_open: false,
        studio_preview_playing: false,
        studio_preview_slot: 1,
        studio_audition_stage: level.zone_id,
        signal_shards: 0,
        highest_unlocked_stage: 1,
        b_side_unlocked: false,
        stage_clear: None,
        spectrum: engine_core::SpectrumState::default(),
        sidescroll: None,
    }
}

fn build_static_environment(
    biome: BiomeKind,
    viewport: Vec2,
    arena_half_size: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
) {
    let scale = iso.effective_scale();
    let zoom = iso.zoom as f64;

    if biome == BiomeKind::WgStudio {
        let center_pt = iso.project_ground(Vec2::ZERO, viewport);
        let room_scale = (35.0 * scale as f64) / 740.0;
        let xform = Affine::translate((center_pt.x, center_pt.y - 90.0 * room_scale))
            * Affine::scale(room_scale);
        base.append(&svg.wg_studio_backdrop.scene, Some(xform));

        let rug_pt = iso.project_ground(Vec2::new(3.5, 0.0), viewport);
        let rug = Ellipse::new(rug_pt, (112.0 * zoom, 56.0 * zoom), 0.0);
        emissive.stroke(
            &Stroke::new(2.2 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.65),
            None,
            &rug,
        );
        let desk_crt = iso.project_point(Vec3::new(-5.0, -3.5, 1.3), viewport);
        let crt_glow = Ellipse::new(desk_crt, (22.0 * zoom, 12.0 * zoom), 0.0);
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.45),
            None,
            &crt_glow,
        );
        return;
    }

    // Outdoor / Underground Berlin Arena Floor Diamond
    let hx = arena_half_size.x + 1.2;
    let hy = arena_half_size.y + 1.2;
    let p_top = iso.project_ground(Vec2::new(-hx, -hy), viewport);
    let p_right = iso.project_ground(Vec2::new(hx, -hy), viewport);
    let p_bot = iso.project_ground(Vec2::new(hx, hy), viewport);
    let p_left = iso.project_ground(Vec2::new(-hx, hy), viewport);

    // Asphalt / Concrete curb thickness slab
    let curb_h = 18.0 * zoom;
    let mut curb_left = BezPath::new();
    curb_left.move_to(p_left);
    curb_left.line_to(p_bot);
    curb_left.line_to(Point::new(p_bot.x, p_bot.y + curb_h));
    curb_left.line_to(Point::new(p_left.x, p_left.y + curb_h));
    curb_left.close_path();
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::CONCRETE_BRUTAL,
        None,
        &curb_left,
    );
    base.stroke(
        &Stroke::new(2.5 * zoom),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &curb_left,
    );

    let mut curb_right = BezPath::new();
    curb_right.move_to(p_bot);
    curb_right.line_to(p_right);
    curb_right.line_to(Point::new(p_right.x, p_right.y + curb_h));
    curb_right.line_to(Point::new(p_bot.x, p_bot.y + curb_h));
    curb_right.close_path();
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::CONCRETE_SHADOW,
        None,
        &curb_right,
    );
    base.stroke(
        &Stroke::new(2.5 * zoom),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &curb_right,
    );

    // Floor surface tone tailored per Berlin biome
    let floor_fill = match biome {
        BiomeKind::UBahnTunnel => Color::from_rgba8(24, 30, 42, 255),
        BiomeKind::AltbauHinterhof | BiomeKind::BoilerCourtyard => {
            Color::from_rgba8(24, 26, 39, 255)
        }
        BiomeKind::Switchyard | BiomeKind::KottiClub => Color::from_rgba8(22, 20, 36, 255),
        BiomeKind::SubstationBoss => Color::from_rgba8(18, 22, 34, 255),
        _ => Color::from_rgba8(20, 25, 40, 255),
    };
    let mut floor = BezPath::new();
    floor.move_to(p_top);
    floor.line_to(p_right);
    floor.line_to(p_bot);
    floor.line_to(p_left);
    floor.close_path();
    base.fill(Fill::NonZero, Affine::IDENTITY, floor_fill, None, &floor);

    // Boiler Courtyard: warm amber boiler room floor haze wash
    if biome == BiomeKind::BoilerCourtyard {
        let floor_c = iso.project_ground(Vec2::ZERO, viewport);
        let haze_grad = Gradient::new_radial(floor_c, (hx * scale) * 0.95).with_stops([
            ColorStop::from((0.0, palette::with_alpha(palette::SODIUM_AMBER, 0.22))),
            ColorStop::from((0.65, palette::with_alpha(palette::SODIUM_AMBER, 0.08))),
            ColorStop::from((1.0, palette::with_alpha(palette::SODIUM_AMBER, 0.0))),
        ]);
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            &Brush::Gradient(haze_grad),
            None,
            &floor,
        );
    }

    // Isometric cobblestone / concrete slab grid lines
    let grid_col = match biome {
        BiomeKind::Switchyard | BiomeKind::KottiClub => Color::from_rgba8(62, 30, 56, 175),
        BiomeKind::UBahnTunnel => Color::from_rgba8(38, 52, 66, 175),
        BiomeKind::BoilerCourtyard => Color::from_rgba8(58, 42, 36, 170),
        _ => Color::from_rgba8(32, 40, 62, 165),
    };
    let grid_stroke = Stroke::new(1.1 * zoom);
    let step = 2.0_f32;
    let mut x = -arena_half_size.x;
    while x <= arena_half_size.x + 0.01 {
        let a = iso.project_ground(Vec2::new(x, -arena_half_size.y), viewport);
        let b = iso.project_ground(Vec2::new(x, arena_half_size.y), viewport);
        base.stroke(
            &grid_stroke,
            Affine::IDENTITY,
            grid_col,
            None,
            &Line::new(a, b),
        );
        x += step;
    }
    let mut y = -arena_half_size.y;
    while y <= arena_half_size.y + 0.01 {
        let a = iso.project_ground(Vec2::new(-arena_half_size.x, y), viewport);
        let b = iso.project_ground(Vec2::new(arena_half_size.x, y), viewport);
        base.stroke(
            &grid_stroke,
            Affine::IDENTITY,
            grid_col,
            None,
            &Line::new(a, b),
        );
        y += step;
    }

    // Playable boundary warning trim
    let b0 = iso.project_ground(Vec2::new(-arena_half_size.x, -arena_half_size.y), viewport);
    let b1 = iso.project_ground(Vec2::new(arena_half_size.x, -arena_half_size.y), viewport);
    let b2 = iso.project_ground(Vec2::new(arena_half_size.x, arena_half_size.y), viewport);
    let b3 = iso.project_ground(Vec2::new(-arena_half_size.x, arena_half_size.y), viewport);
    let mut border = BezPath::new();
    border.move_to(b0);
    border.line_to(b1);
    border.line_to(b2);
    border.line_to(b3);
    border.close_path();

    let border_col = match biome {
        BiomeKind::BoilerCourtyard => palette::SODIUM_AMBER,
        BiomeKind::UBahnTunnel => Color::from_rgba8(230, 190, 58, 255),
        BiomeKind::Switchyard | BiomeKind::SubstationBoss | BiomeKind::KottiClub => {
            palette::ACID_MAGENTA
        }
        _ => palette::NEON_CYAN_OSC,
    };
    base.stroke(
        &Stroke::new(2.2 * zoom),
        Affine::IDENTITY,
        palette::with_alpha(border_col, 0.45),
        None,
        &border,
    );
    if matches!(biome, BiomeKind::Switchyard | BiomeKind::KottiClub) {
        emissive.stroke(
            &Stroke::new(3.0 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, 0.5),
            None,
            &border,
        );
    }

    // U-Bahn Tunnel: Yellow tactile steel platform edge stripe along south/north edges
    if biome == BiomeKind::UBahnTunnel {
        let s0 = iso.project_ground(Vec2::new(-arena_half_size.x, arena_half_size.y - 0.55), viewport);
        let s1 = iso.project_ground(Vec2::new(arena_half_size.x, arena_half_size.y - 0.55), viewport);
        let yellow_strip = Line::new(s0, s1);
        base.stroke(
            &Stroke::new(5.5 * zoom),
            Affine::IDENTITY,
            Color::from_rgba8(224, 184, 48, 220),
            None,
            &yellow_strip,
        );
        let n0 = iso.project_ground(Vec2::new(-arena_half_size.x, -arena_half_size.y + 0.35), viewport);
        let n1 = iso.project_ground(Vec2::new(arena_half_size.x, -arena_half_size.y + 0.35), viewport);
        base.stroke(
            &Stroke::new(4.0 * zoom),
            Affine::IDENTITY,
            Color::from_rgba8(48, 128, 138, 200),
            None,
            &Line::new(n0, n1),
        );
    }

    // Wet puddles with planar inverted neon reflection spills (outdoor street/courtyard/substation)
    if biome != BiomeKind::UBahnTunnel {
        let puddle_specs = [
            (Vec2::new(-3.2, 2.2), 2.1, palette::NEON_CYAN_OSC),
            (Vec2::new(4.4, -1.8), 1.9, palette::ACID_MAGENTA),
            (Vec2::new(-6.0, -2.5), 1.6, palette::SODIUM_AMBER),
        ];
        for (p_pos, r, neon_col) in puddle_specs {
            let c = iso.project_ground(p_pos, viewport);
            let rx = r * scale as f64 * 0.9;
            let ry = rx * 0.5;
            let puddle = Ellipse::new(c, (rx, ry), 0.0);
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                Color::from_rgba8(11, 14, 24, 225),
                None,
                &puddle,
            );
            let grad = Gradient::new_radial(c, ry as f32 * 1.4).with_stops([
                ColorStop::from((0.0, palette::with_alpha(neon_col, 0.36))),
                ColorStop::from((1.0, palette::with_alpha(neon_col, 0.0))),
            ]);
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                &Brush::Gradient(grad),
                None,
                &puddle,
            );
            base.stroke(
                &Stroke::new(1.5 * zoom),
                Affine::IDENTITY,
                palette::with_alpha(neon_col, 0.42),
                None,
                &puddle,
            );
            emissive.stroke(
                &Stroke::new(2.4 * zoom),
                Affine::IDENTITY,
                palette::with_alpha(neon_col, 0.32),
                None,
                &puddle,
            );
        }
    }

    // Outer floor ink outline
    base.stroke(
        &Stroke::new(3.0 * zoom),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &floor,
    );

    // Back-wall Berlin architectural framing per biome
    let wall_scale = (scale as f64 / 44.0) * 1.05;
    match biome {
        BiomeKind::SpaetiStreet => {
            let left_wall = iso.project_ground(Vec2::new(-hx + 0.4, -2.5), viewport);
            base.append(
                &svg.altbau_wall_module.scene,
                Some(Affine::translate((left_wall.x, left_wall.y)) * Affine::scale(wall_scale)),
            );
            let right_wall = iso.project_ground(Vec2::new(4.5, -hy + 0.4), viewport);
            base.append(
                &svg.altbau_wall_module.scene,
                Some(Affine::translate((right_wall.x, right_wall.y)) * Affine::scale(wall_scale)),
            );

            let spaeti_pt = iso.project_ground(Vec2::new(-2.8, -hy - 0.5), viewport);
            let spaeti_s = wall_scale * 1.12;
            base.append(
                &svg.spaeti_corner_facade.scene,
                Some(Affine::translate((spaeti_pt.x, spaeti_pt.y)) * Affine::scale(spaeti_s)),
            );

            // Späti emissive awning neon tubes + sodium streetlight
            let tube_cyan = Line::new(
                Point::new(spaeti_pt.x - 120.0 * spaeti_s, spaeti_pt.y - 89.0 * spaeti_s),
                Point::new(spaeti_pt.x - 20.0 * spaeti_s, spaeti_pt.y - 39.0 * spaeti_s),
            );
            let tube_mag = Line::new(
                Point::new(spaeti_pt.x + 20.0 * spaeti_s, spaeti_pt.y - 33.0 * spaeti_s),
                Point::new(spaeti_pt.x + 120.0 * spaeti_s, spaeti_pt.y - 83.0 * spaeti_s),
            );
            emissive.stroke(
                &Stroke::new(4.0 * zoom),
                Affine::IDENTITY,
                palette::NEON_CYAN_OSC,
                None,
                &tube_cyan,
            );
            emissive.stroke(
                &Stroke::new(3.5 * zoom),
                Affine::IDENTITY,
                palette::ACID_MAGENTA,
                None,
                &tube_mag,
            );
            let lamp_c =
                Point::new(spaeti_pt.x - 218.0 * spaeti_s, spaeti_pt.y - 150.0 * spaeti_s);
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::SODIUM_AMBER,
                None,
                &Ellipse::new(lamp_c, (9.0 * spaeti_s, 4.5 * spaeti_s), 0.0),
            );
        }
        BiomeKind::AltbauHinterhof | BiomeKind::BoilerCourtyard => {
            let court_s = wall_scale * 1.06;
            let left_wing = iso.project_ground(Vec2::new(-hx + 0.5, -3.2), viewport);
            base.append(
                &svg.altbau_wall_module.scene,
                Some(Affine::translate((left_wing.x, left_wing.y)) * Affine::scale(court_s)),
            );
            let center_court = iso.project_ground(Vec2::new(-1.5, -hy - 0.3), viewport);
            base.append(
                &svg.hinterhof_courtyard_facade.scene,
                Some(Affine::translate((center_court.x, center_court.y)) * Affine::scale(court_s)),
            );
            let right_court = iso.project_ground(Vec2::new(6.5, -hy + 0.2), viewport);
            base.append(
                &svg.altbau_wall_module.scene,
                Some(Affine::translate((right_court.x, right_court.y)) * Affine::scale(court_s)),
            );

            // Courtyard sodium lamp emissive bloom
            let lamp_c = Point::new(
                center_court.x - 118.0 * court_s,
                center_court.y - 126.0 * court_s,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::SODIUM_AMBER,
                None,
                &Ellipse::new(lamp_c, (10.0 * court_s, 10.0 * court_s), 0.0),
            );

            if biome == BiomeKind::BoilerCourtyard {
                // Soft warm amber boiler haze along back archway so brick & lamp stay crisp
                let haze_pt = Point::new(center_court.x, center_court.y - 48.0 * court_s);
                let haze_r = 165.0 * zoom;
                let haze = Ellipse::new(haze_pt, (haze_r, 78.0 * zoom), 0.0);
                let haze_grad = Gradient::new_radial(haze_pt, haze_r as f32).with_stops([
                    ColorStop::from((0.0, palette::with_alpha(palette::SODIUM_AMBER, 0.16))),
                    ColorStop::from((0.65, palette::with_alpha(palette::SODIUM_AMBER, 0.06))),
                    ColorStop::from((1.0, palette::with_alpha(palette::SODIUM_AMBER, 0.0))),
                ]);
                emissive.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    &Brush::Gradient(haze_grad),
                    None,
                    &haze,
                );
            }
        }
        BiomeKind::UBahnTunnel => {
            let tunnel_s = wall_scale * 1.12;
            let wall_anchors = [
                Vec2::new(-5.8, -hy + 0.2),
                Vec2::new(2.5, -hy + 0.2),
            ];
            for anchor in wall_anchors {
                let pt = iso.project_ground(anchor, viewport);
                base.append(
                    &svg.ubahn_tunnel_wall.scene,
                    Some(Affine::translate((pt.x, pt.y)) * Affine::scale(tunnel_s)),
                );
                let tube_cyan = Line::new(
                    Point::new(pt.x - 186.0 * tunnel_s, pt.y - 166.0 * tunnel_s),
                    Point::new(pt.x - 112.0 * tunnel_s, pt.y - 129.0 * tunnel_s),
                );
                let tube_amber = Line::new(
                    Point::new(pt.x - 88.0 * tunnel_s, pt.y - 117.0 * tunnel_s),
                    Point::new(pt.x - 16.0 * tunnel_s, pt.y - 81.0 * tunnel_s),
                );
                emissive.stroke(
                    &Stroke::new(4.5 * zoom),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &tube_cyan,
                );
                emissive.stroke(
                    &Stroke::new(4.5 * zoom),
                    Affine::IDENTITY,
                    palette::SODIUM_AMBER,
                    None,
                    &tube_amber,
                );
            }
        }
        BiomeKind::RelayPerimeter | BiomeKind::Switchyard | BiomeKind::KottiClub => {
            let is_phrygian = matches!(biome, BiomeKind::Switchyard | BiomeKind::KottiClub);
            if biome == BiomeKind::KottiClub {
                let pt = iso.project_ground(Vec2::new(-2.0, -hy + 0.2), viewport);
                base.append(
                    &svg.ubahn_tunnel_wall.scene,
                    Some(Affine::translate((pt.x, pt.y)) * Affine::scale(wall_scale * 1.1)),
                );
            }
            let block_positions = [
                Vec2::new(-hx + 0.6, -4.5),
                Vec2::new(-4.8, -hy + 0.4),
                Vec2::new(2.2, -hy + 0.4),
                Vec2::new(8.2, -hy + 0.4),
            ];
            for pos in block_positions {
                draw_brutalist_substation_block(
                    base,
                    emissive,
                    iso.project_ground(pos, viewport),
                    wall_scale,
                    if is_phrygian {
                        palette::ACID_MAGENTA
                    } else {
                        palette::NEON_CYAN_OSC
                    },
                );
            }
        }
        BiomeKind::SubstationBoss => {
            let block_positions = [
                Vec2::new(-hx + 0.6, -5.0),
                Vec2::new(-5.5, -hy + 0.5),
                Vec2::new(0.0, -hy + 0.5),
                Vec2::new(5.5, -hy + 0.5),
                Vec2::new(9.8, -hy + 0.5),
            ];
            for pos in block_positions {
                let pt = iso.project_ground(pos, viewport);
                base.append(
                    &svg.altbau_wall_module.scene,
                    Some(Affine::translate((pt.x, pt.y)) * Affine::scale(wall_scale * 1.05)),
                );
                draw_brutalist_substation_block(
                    base,
                    emissive,
                    pt,
                    wall_scale * 0.92,
                    palette::SODIUM_AMBER,
                );
            }
        }
        BiomeKind::WgStudio => {}
    }
}

fn draw_brutalist_substation_block(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    anchor: Point,
    s: f64,
    rim_col: Color,
) {
    let w = 68.0 * s;
    let d = 34.0 * s;
    let h = 92.0 * s;
    let top = [
        Point::new(anchor.x, anchor.y - h - d),
        Point::new(anchor.x + w, anchor.y - h),
        Point::new(anchor.x, anchor.y - h + d),
        Point::new(anchor.x - w, anchor.y - h),
    ];
    let left_bot = Point::new(anchor.x - w, anchor.y);
    let mid_bot = Point::new(anchor.x, anchor.y + d);
    let right_bot = Point::new(anchor.x + w, anchor.y);

    let mut roof = BezPath::new();
    roof.move_to(top[0]);
    roof.line_to(top[1]);
    roof.line_to(top[2]);
    roof.line_to(top[3]);
    roof.close_path();

    let mut left_face = BezPath::new();
    left_face.move_to(top[3]);
    left_face.line_to(top[2]);
    left_face.line_to(mid_bot);
    left_face.line_to(left_bot);
    left_face.close_path();

    let mut right_face = BezPath::new();
    right_face.move_to(top[2]);
    right_face.line_to(top[1]);
    right_face.line_to(right_bot);
    right_face.line_to(mid_bot);
    right_face.close_path();

    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(54, 62, 78, 255),
        None,
        &roof,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::CONCRETE_BRUTAL,
        None,
        &left_face,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::CONCRETE_SHADOW,
        None,
        &right_face,
    );
    let ink = Stroke::new(2.6 * s).with_join(Join::Round);
    for face in [&roof, &left_face, &right_face] {
        base.stroke(&ink, Affine::IDENTITY, palette::INK_PRIMARY, None, face);
    }

    let rim = Line::new(top[3], top[2]);
    let rim_r = Line::new(top[2], top[1]);
    for line in [&rim, &rim_r] {
        base.stroke(
            &Stroke::new(2.4 * s),
            Affine::IDENTITY,
            palette::with_alpha(rim_col, 0.78),
            None,
            line,
        );
        emissive.stroke(
            &Stroke::new(2.8 * s),
            Affine::IDENTITY,
            palette::with_alpha(rim_col, 0.65),
            None,
            line,
        );
    }
}

fn draw_stage8_phase_lighting(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let boss_phase = snapshot
        .enemies
        .iter()
        .find(|e| e.kind == EnemyKind::EvictionTransformerBoss)
        .map(|b| b.boss_phase)
        .unwrap_or(1);
    let accent = match boss_phase {
        0 | 1 => palette::SODIUM_AMBER,
        2 => palette::NEON_CYAN_OSC,
        _ => palette::ACID_MAGENTA,
    };

    let hx = snapshot.arena_half_size.x;
    let hy = snapshot.arena_half_size.y;
    let b0 = iso.project_ground(Vec2::new(-hx, -hy), viewport);
    let b1 = iso.project_ground(Vec2::new(hx, -hy), viewport);
    let b2 = iso.project_ground(Vec2::new(hx, hy), viewport);
    let b3 = iso.project_ground(Vec2::new(-hx, hy), viewport);
    let mut border = BezPath::new();
    border.move_to(b0);
    border.line_to(b1);
    border.line_to(b2);
    border.line_to(b3);
    border.close_path();

    let z = iso.zoom as f64;
    let pulse = 0.55 + snapshot.clock.beat_pulse.clamp(0.0, 1.0) * 0.4;
    base.stroke(
        &Stroke::new(3.2 * z),
        Affine::IDENTITY,
        palette::with_alpha(accent, pulse * 0.75),
        None,
        &border,
    );
    emissive.stroke(
        &Stroke::new(4.5 * z),
        Affine::IDENTITY,
        palette::with_alpha(accent, pulse * 0.75),
        None,
        &border,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_ubahn_rail_surge(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    surge: RailSurgeSnapshot,
    arena_half_size: Vec2,
    tick: u64,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    if !surge.active && !surge.telegraphing {
        return;
    }
    let hx = arena_half_size.x;
    let p0 = iso.project_ground(Vec2::new(-hx, surge.y_min), viewport);
    let p1 = iso.project_ground(Vec2::new(hx, surge.y_min), viewport);
    let p2 = iso.project_ground(Vec2::new(hx, surge.y_max), viewport);
    let p3 = iso.project_ground(Vec2::new(-hx, surge.y_max), viewport);

    let mut lane = BezPath::new();
    lane.move_to(p0);
    lane.line_to(p1);
    lane.line_to(p2);
    lane.line_to(p3);
    lane.close_path();

    let z = iso.zoom as f64;
    if surge.active {
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, 0.34),
            None,
            &lane,
        );
        base.stroke(
            &Stroke::new(3.0 * z),
            Affine::IDENTITY,
            palette::ACID_MAGENTA,
            None,
            &lane,
        );
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, 0.28),
            None,
            &lane,
        );
        emissive.stroke(
            &Stroke::new(4.2 * z),
            Affine::IDENTITY,
            palette::ACID_MAGENTA,
            None,
            &lane,
        );

        let y_mid = (surge.y_min + surge.y_max) * 0.5;
        let rail_a = iso.project_point(Vec3::new(-hx, y_mid, 0.25), viewport);
        let rail_b = iso.project_point(Vec3::new(hx, y_mid, 0.25), viewport);
        let bolt = construct_waveform_slash(rail_a, rail_b, &telemetry.waveform[0..32], 14.0 * z);
        base.stroke(&Stroke::new(3.2 * z), Affine::IDENTITY, palette::WHITE, None, &bolt);
        emissive.stroke(
            &Stroke::new(4.5 * z),
            Affine::IDENTITY,
            palette::ACID_MAGENTA,
            None,
            &bolt,
        );
    } else {
        // Telegraphing warning pulse
        let blink = 0.35 + 0.45 * ((tick as f32 / 120.0) * 18.0).sin().abs();
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::SODIUM_AMBER, blink * 0.25),
            None,
            &lane,
        );
        base.stroke(
            &Stroke::new(2.2 * z),
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, blink),
            None,
            &lane,
        );
        emissive.stroke(
            &Stroke::new(2.8 * z),
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, blink * 0.8),
            None,
            &lane,
        );
    }
}

fn draw_berlin_skyline(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    viewport: Vec2,
    iso: Isometric2To1,
    biome: BiomeKind,
    telemetry: &AudioTelemetry,
) {
    let w = viewport.x as f64;
    let h = viewport.y as f64;
    let horizon_y = h * 0.24;
    let parallax_x = (-iso.camera_world.x + iso.camera_world.y) as f64 * 4.5;
    let stroke_w = 0.8 * iso.stroke_scale(1.8) as f64;

    let (sky_top, sky_bot) = match biome {
        BiomeKind::Switchyard | BiomeKind::SubstationBoss | BiomeKind::KottiClub => (
            Color::from_rgba8(14, 10, 24, 255),
            Color::from_rgba8(38, 16, 40, 255),
        ),
        BiomeKind::BoilerCourtyard => (
            Color::from_rgba8(18, 14, 22, 255),
            Color::from_rgba8(42, 26, 22, 255),
        ),
        _ => (
            Color::from_rgba8(12, 15, 26, 255),
            Color::from_rgba8(22, 27, 45, 255),
        ),
    };
    let sky_grad = Gradient::new_linear((0.0, -48.0), (0.0, horizon_y * 1.45)).with_stops([
        ColorStop::from((0.0, sky_top)),
        ColorStop::from((1.0, sky_bot)),
    ]);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        &Brush::Gradient(sky_grad),
        None,
        &Rect::new(-48.0, -48.0, w + 48.0, horizon_y * 1.5),
    );

    let skyline_fill = Color::from_rgba8(19, 24, 39, 255);
    let skyline_edge = if matches!(
        biome,
        BiomeKind::Switchyard | BiomeKind::SubstationBoss | BiomeKind::KottiClub
    ) {
        palette::with_alpha(palette::ACID_MAGENTA, 0.52)
    } else {
        Color::from_rgba8(38, 47, 74, 210)
    };
    let mut blocks = BezPath::new();
    blocks.move_to(Point::new(-48.0, horizon_y + 120.0));
    let heights = [48.0, 74.0, 42.0, 88.0, 62.0, 96.0, 52.0, 68.0, 82.0, 44.0, 64.0];
    let step_w = (w + 96.0) / (heights.len() as f64 - 1.0);
    for (i, &bh) in heights.iter().enumerate() {
        let bx = (-48.0 + i as f64 * step_w + parallax_x * 0.25).clamp(-step_w, w + step_w);
        blocks.line_to(Point::new(bx, horizon_y - bh * (h / 1080.0)));
        blocks.line_to(Point::new(bx + step_w * 0.72, horizon_y - bh * (h / 1080.0)));
    }
    blocks.line_to(Point::new(w + 48.0, horizon_y + 120.0));
    blocks.close_path();
    base.fill(Fill::NonZero, Affine::IDENTITY, skyline_fill, None, &blocks);
    base.stroke(
        &Stroke::new(stroke_w),
        Affine::IDENTITY,
        skyline_edge,
        None,
        &blocks,
    );

    // Distant Berlin Fernsehturm silhouette
    let tower_x = w * 0.76 + parallax_x * 0.4;
    let tower_base_y = horizon_y;
    let tower_top_y = horizon_y - 165.0 * (h / 1080.0);
    let sphere_y = horizon_y - 115.0 * (h / 1080.0);
    let tower_line = Line::new((tower_x, tower_base_y), (tower_x, tower_top_y));
    base.stroke(
        &Stroke::new(3.2 * (h / 1080.0)),
        Affine::IDENTITY,
        Color::from_rgba8(28, 35, 56, 255),
        None,
        &tower_line,
    );
    let sphere = Ellipse::new(
        (tower_x, sphere_y),
        (13.0 * (h / 1080.0), 13.0 * (h / 1080.0)),
        0.0,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(28, 35, 56, 255),
        None,
        &sphere,
    );
    let beacon_col = if matches!(
        biome,
        BiomeKind::Switchyard | BiomeKind::SubstationBoss | BiomeKind::KottiClub
    ) {
        palette::ACID_MAGENTA
    } else {
        palette::SODIUM_AMBER
    };
    let beacon_alpha = 0.55 + telemetry.sub_bass_energy.clamp(0.0, 1.0) * 0.45;
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(beacon_col, beacon_alpha),
        None,
        &Ellipse::new((tower_x, tower_top_y), (2.8, 2.8), 0.0),
    );
}

fn draw_dynamic_floor_ripples(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let sub = telemetry.sub_bass_energy.clamp(0.0, 1.0);
    let pulse = snapshot.clock.beat_pulse.clamp(0.0, 1.0);
    let amp = (sub * 0.7 + pulse * 0.35).clamp(0.05, 1.0);

    let center = iso.project_ground(snapshot.player.pos, viewport);
    let scale = iso.effective_scale() as f64;
    let rx = (1.6 + pulse as f64 * 1.4) * scale;
    let ry = rx * 0.5;
    let ring = construct_iso_ring(center, rx, ry, &telemetry.waveform, 0.05 + amp as f64 * 0.09);

    let col = if snapshot.clock.is_half_time {
        palette::ACID_MAGENTA
    } else {
        palette::NEON_CYAN_OSC
    };
    base.stroke(
        &Stroke::new(1.4 * iso.zoom as f64),
        Affine::IDENTITY,
        palette::with_alpha(col, 0.16 + amp * 0.22),
        None,
        &ring,
    );
    if amp > 0.35 {
        emissive.stroke(
            &Stroke::new(1.8 * iso.zoom as f64),
            Affine::IDENTITY,
            palette::with_alpha(col, (amp - 0.25) * 0.45),
            None,
            &ring,
        );
    }
}

fn draw_architectural_equalizers(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    if snapshot.biome == BiomeKind::WgStudio {
        return;
    }
    let scale = iso.effective_scale() as f64;
    let zoom = iso.zoom as f64;
    let hx = snapshot.arena_half_size.x;
    let hy = snapshot.arena_half_size.y;

    let height_mult = match snapshot.biome {
        BiomeKind::RelayPerimeter
        | BiomeKind::Switchyard
        | BiomeKind::SubstationBoss
        | BiomeKind::KottiClub => 1.42,
        _ => 1.0,
    };

    let anchors = [
        Vec2::new(-hx + 0.5, -4.5),
        Vec2::new(-4.5, -hy + 0.5),
        Vec2::new(2.0, -hy + 0.5),
        Vec2::new(8.0, -hy + 0.5),
    ];

    for (col_idx, anchor) in anchors.iter().enumerate() {
        let base_pt = iso.project_ground(*anchor, viewport);
        let bars = 6usize;
        for b in 0..bars {
            let bin_idx = (col_idx * 8 + b * 2).min(telemetry.fft_bins.len() - 1);
            let mag = telemetry.fft_bins[bin_idx].clamp(0.05, 1.0) as f64;
            let bx = base_pt.x + ((b as f64) - 2.5) * 5.2 * (scale / 44.0);
            let bar_h = mag * 72.0 * zoom * height_mult;
            let bar_w = 3.2 * zoom;
            let y_base = base_pt.y - 36.0 * zoom;
            let rect = Rect::new(bx - bar_w * 0.5, y_base - bar_h, bx + bar_w * 0.5, y_base);
            let col = if mag > 0.72 {
                palette::ACID_MAGENTA
            } else if mag > 0.45 {
                palette::SODIUM_AMBER
            } else {
                palette::NEON_CYAN_OSC
            };
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(col, 0.85),
                None,
                &rect,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(col, 0.75),
                None,
                &rect,
            );
        }
    }
}

fn draw_pad_field(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pad: &engine_core::world::PadFieldSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let center = iso.project_ground(pad.center, viewport);
    let rx = pad.radius as f64 * iso.effective_scale() as f64;
    let ry = rx * 0.5;
    let stroke_col = palette::with_alpha(palette::rgba(pad.stroke_rgba), pad.alpha * 0.85);
    let emit_col = palette::with_alpha(palette::rgba(pad.emissive_rgba), pad.alpha * 0.65);

    let ring = construct_iso_ring(center, rx, ry, &telemetry.waveform, 0.04);
    let fill_grad = Gradient::new_radial(center, rx as f32).with_stops([
        ColorStop::from((0.0, palette::with_alpha(stroke_col, 0.06))),
        ColorStop::from((0.75, palette::with_alpha(stroke_col, 0.16))),
        ColorStop::from((1.0, palette::with_alpha(stroke_col, 0.42))),
    ]);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        &Brush::Gradient(fill_grad),
        None,
        &ring,
    );
    base.stroke(
        &Stroke::new(2.2 * iso.zoom as f64),
        Affine::IDENTITY,
        stroke_col,
        None,
        &ring,
    );
    emissive.stroke(
        &Stroke::new(2.8 * iso.zoom as f64),
        Affine::IDENTITY,
        emit_col,
        None,
        &ring,
    );
}

fn draw_contact_shadow(
    base: &mut vello::Scene,
    center: Point,
    rx: f64,
    ry: f64,
    alpha: f32,
) {
    let shadow = Ellipse::new(center, (rx, ry), 0.0);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgba8(7, 9, 15, (alpha * 255.0) as u8),
        None,
        &shadow,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_aoi(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    pose: &AoiRigPose,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
) {
    let ground = iso.project_ground(snapshot.player.pos, viewport);
    let rig_scale = 0.92 * iso.zoom as f64;
    let rig_xform = Affine::translate((ground.x, ground.y)) * Affine::scale(rig_scale);
    let pal = aoi_palette_colors(snapshot.player.palette);

    let to_screen = |v: Vec2| -> Point {
        Point::new(
            ground.x + v.x as f64 * rig_scale,
            ground.y + v.y as f64 * rig_scale,
        )
    };

    // 1. Dash afterimage silhouette tinted by active AoiPaletteId
    if pose.dash_afterimage_alpha > 0.01 {
        let trail_dir = if snapshot.player.vel.length_squared() > 0.01 {
            -snapshot.player.vel.normalize()
        } else {
            Vec2::new(-pose.facing_sign, 0.0)
        };
        let ghost_ground = iso.project_ground(snapshot.player.pos + trail_dir * 0.65, viewport);
        let ghost_col = palette::with_alpha(pal.afterimage, pose.dash_afterimage_alpha * 0.55);
        let ghost_mid = Point::new(
            ghost_ground.x + (pose.pelvis.x + pose.torso_top.x) as f64 * 0.5 * rig_scale,
            ghost_ground.y + (pose.pelvis.y + pose.torso_top.y) as f64 * 0.5 * rig_scale,
        );
        let ghost_body = Ellipse::new(ghost_mid, (22.0 * rig_scale, 46.0 * rig_scale), 0.0);
        base.fill(Fill::NonZero, Affine::IDENTITY, ghost_col, None, &ghost_body);
        emissive.fill(Fill::NonZero, Affine::IDENTITY, ghost_col, None, &ghost_body);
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

    // 2. Back hair tail & MA-1 jacket tail Verlet chains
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

    // 3. Far leg & far arm + side hair locks behind head
    draw_aoi_leg(
        base,
        emissive,
        far_leg,
        to_screen,
        rig_scale,
        pose.facing_sign as f64,
        true,
        &pal,
    );
    draw_aoi_arm(
        base,
        emissive,
        far_arm,
        to_screen,
        rig_scale,
        true,
        telemetry,
        &pal,
    );
    stroke_verlet_ribbon(
        base,
        &pose.hair_paths[2],
        rig_xform,
        4.2 * rig_scale,
        palette::AOI_HAIR_INDIGO,
        palette::INK_PRIMARY,
    );

    // 4. SVG Torso + Palette Jacket Overlay Trim
    let torso_mid = to_screen((pose.pelvis + pose.torso_top) * 0.5);
    let torso_xform = Affine::translate((torso_mid.x, torso_mid.y))
        * Affine::rotate(pose.torso_tilt_rad as f64)
        * Affine::scale_non_uniform(
            pose.facing_sign as f64 * rig_scale * 0.85 * pose.squash_scale.x as f64,
            rig_scale * 0.85 * pose.squash_scale.y as f64,
        );
    base.append(&svg.torso_jacket.scene, Some(torso_xform));
    if pal.is_custom_tint {
        let mut jacket_l = BezPath::new();
        jacket_l.move_to(Point::new(-24.0, -24.0));
        jacket_l.line_to(Point::new(-10.0, -24.0));
        jacket_l.line_to(Point::new(-9.0, 22.0));
        jacket_l.line_to(Point::new(-22.0, 20.0));
        jacket_l.close_path();
        let mut jacket_r = BezPath::new();
        jacket_r.move_to(Point::new(10.0, -24.0));
        jacket_r.line_to(Point::new(24.0, -24.0));
        jacket_r.line_to(Point::new(22.0, 20.0));
        jacket_r.line_to(Point::new(9.0, 22.0));
        jacket_r.close_path();
        base.fill(
            Fill::NonZero,
            torso_xform,
            palette::with_alpha(pal.sleeve_lit, 0.88),
            None,
            &jacket_l,
        );
        base.fill(
            Fill::NonZero,
            torso_xform,
            palette::with_alpha(pal.sleeve_shadow, 0.88),
            None,
            &jacket_r,
        );
        for trim_x in [-10.0_f64, 10.0] {
            let trim = Line::new((trim_x, -22.0), (trim_x, 18.0));
            base.stroke(&Stroke::new(2.0), torso_xform, pal.accent, None, &trim);
            emissive.stroke(
                &Stroke::new(2.2),
                torso_xform,
                palette::with_alpha(pal.accent, 0.75),
                None,
                &trim,
            );
        }
    }

    // 5. Modular pocket synth Verlet patch cables
    for (idx, cable) in pose.cable_paths.iter().enumerate() {
        let cable_col = if idx == 0 {
            palette::ACID_MAGENTA
        } else {
            pal.accent
        };
        stroke_verlet_ribbon(
            base,
            cable,
            rig_xform,
            2.4 * rig_scale,
            cable_col,
            palette::INK_PRIMARY,
        );
        emissive.stroke(
            &Stroke::new(1.8 * rig_scale),
            rig_xform,
            palette::with_alpha(cable_col, 0.55),
            None,
            cable,
        );
    }

    // 6. Near leg
    draw_aoi_leg(
        base,
        emissive,
        near_leg,
        to_screen,
        rig_scale,
        pose.facing_sign as f64,
        false,
        &pal,
    );

    // 7. Side-swept temple hair lock + SVG Head & Expression Overlay
    let side_bang_xform =
        rig_xform * Affine::translate((pose.facing_sign as f64 * -9.0, 0.0));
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

    // 8. Monitor headphone cord around neck
    stroke_verlet_ribbon(
        base,
        &pose.headphone_path,
        rig_xform,
        2.0 * rig_scale,
        palette::INK_SECONDARY,
        palette::INK_PRIMARY,
    );

    // 9. Near arm (firing / synth hand)
    draw_aoi_arm(
        base,
        emissive,
        near_arm,
        to_screen,
        rig_scale,
        false,
        telemetry,
        &pal,
    );

    // 10. Diegetic Voice Heat & Polyphony arc around Aoi's ground ring
    let heat_norm = (snapshot.player.voice_heat / 100.0).clamp(0.0, 1.0);
    if heat_norm > 0.02 {
        let heat_col = if snapshot.player.overheated {
            palette::ACID_MAGENTA
        } else if heat_norm > 0.72 {
            palette::SODIUM_AMBER
        } else {
            pal.accent
        };
        let arc_path = build_iso_arc(
            ground,
            28.0 * rig_scale,
            14.0 * rig_scale,
            -std::f64::consts::FRAC_PI_2,
            heat_norm as f64 * std::f64::consts::TAU,
        );
        base.stroke(
            &Stroke::new(3.2 * rig_scale).with_caps(Cap::Round),
            Affine::IDENTITY,
            heat_col,
            None,
            &arc_path,
        );
        emissive.stroke(
            &Stroke::new(3.5 * rig_scale).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::with_alpha(heat_col, 0.8),
            None,
            &arc_path,
        );
    }

    // 11. Parry X-Guard / Hit Flash feedback
    if snapshot.player.is_parrying || pose.anim_state == AoiAnimState::PercParry {
        let guard_pt = to_screen(pose.synth_emitter_pos);
        let shield_ring = Ellipse::new(guard_pt, (22.0 * rig_scale, 28.0 * rig_scale), 0.0);
        emissive.stroke(
            &Stroke::new(3.0 * rig_scale),
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &shield_ring,
        );
        base.stroke(
            &Stroke::new(2.2 * rig_scale),
            Affine::IDENTITY,
            palette::WHITE,
            None,
            &shield_ring,
        );
    }
    if snapshot.player.hit_flash {
        let flash_ell = Ellipse::new(torso_mid, (26.0 * rig_scale, 50.0 * rig_scale), 0.0);
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::with_alpha(palette::ACID_MAGENTA, 0.45),
            None,
            &flash_ell,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_aoi_leg(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    leg: &anim_rig::TwoBoneSolution,
    to_screen: impl Fn(Vec2) -> Point,
    rig_scale: f64,
    facing: f64,
    is_far: bool,
    pal: &AoiPaletteColors,
) {
    let root = to_screen(leg.root);
    let mid = to_screen(leg.mid);
    let end = to_screen(leg.end);

    let skin_col = if is_far {
        Color::from_rgba8(217, 180, 159, 255)
    } else {
        palette::SKIN_LIGHT
    };
    let sock_col = if is_far {
        Color::from_rgba8(15, 18, 28, 255)
    } else {
        palette::INK_SECONDARY
    };

    stroke_outlined_limb(base, root, mid, 8.6 * rig_scale, 4.6 * rig_scale, skin_col);
    stroke_outlined_limb(base, mid, end, 7.6 * rig_scale, 4.6 * rig_scale, sock_col);

    let toe: f64 = if facing >= 0.0 { 13.5 } else { -8.5 };
    let heel: f64 = if facing >= 0.0 { -8.5 } else { 13.5 };
    let x_min = heel.min(toe) * rig_scale;
    let x_max = heel.max(toe) * rig_scale;

    let upper_rect = RoundedRect::new(
        end.x + x_min,
        end.y - 6.5 * rig_scale,
        end.x + x_max,
        end.y + 3.2 * rig_scale,
        3.4 * rig_scale,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        pal.sneaker_upper,
        None,
        &upper_rect,
    );
    base.stroke(
        &Stroke::new(2.6 * rig_scale),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &upper_rect,
    );

    let sole_rect = RoundedRect::new(
        end.x + x_min - 0.8 * rig_scale,
        end.y + 0.8 * rig_scale,
        end.x + x_max + 0.8 * rig_scale,
        end.y + 5.4 * rig_scale,
        2.2 * rig_scale,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        pal.sneaker_sole,
        None,
        &sole_rect,
    );
    base.stroke(
        &Stroke::new(2.4 * rig_scale),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &sole_rect,
    );

    // Palette-colored accent stripe along sneaker side
    let stripe = Line::new(
        (end.x + x_min + 2.5 * rig_scale, end.y - 1.2 * rig_scale),
        (end.x + x_max - 2.5 * rig_scale, end.y - 1.2 * rig_scale),
    );
    base.stroke(
        &Stroke::new(1.8 * rig_scale).with_caps(Cap::Round),
        Affine::IDENTITY,
        pal.accent,
        None,
        &stripe,
    );
    emissive.stroke(
        &Stroke::new(2.2 * rig_scale).with_caps(Cap::Round),
        Affine::IDENTITY,
        pal.accent,
        None,
        &stripe,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_aoi_arm(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    arm: &anim_rig::TwoBoneSolution,
    to_screen: impl Fn(Vec2) -> Point,
    rig_scale: f64,
    is_far: bool,
    telemetry: &AudioTelemetry,
    pal: &AoiPaletteColors,
) {
    let root = to_screen(arm.root);
    let mid = to_screen(arm.mid);
    let end = to_screen(arm.end);

    let sleeve_col = if is_far {
        pal.sleeve_shadow
    } else {
        pal.sleeve_lit
    };

    stroke_outlined_limb(base, root, mid, 9.5 * rig_scale, 4.0 * rig_scale, sleeve_col);
    stroke_outlined_limb(base, mid, end, 8.8 * rig_scale, 4.0 * rig_scale, sleeve_col);

    // Palette-colored glowing oscilloscope cuff ring near wrist
    let cuff_pos = mid.lerp(end, 0.82);
    let cuff_alpha = 0.65 + telemetry.slot_envelopes[1].clamp(0.0, 1.0) * 0.35;
    let cuff = Ellipse::new(cuff_pos, (4.8 * rig_scale, 3.2 * rig_scale), 0.0);
    base.stroke(
        &Stroke::new(1.8 * rig_scale),
        Affine::IDENTITY,
        pal.accent,
        None,
        &cuff,
    );
    emissive.stroke(
        &Stroke::new(2.2 * rig_scale),
        Affine::IDENTITY,
        palette::with_alpha(pal.accent, cuff_alpha),
        None,
        &cuff,
    );

    let hand = Ellipse::new(end, (4.2 * rig_scale, 4.2 * rig_scale), 0.0);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::SKIN_LIGHT,
        None,
        &hand,
    );
    base.stroke(
        &Stroke::new(1.8 * rig_scale),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &hand,
    );
}

pub(crate) fn stroke_outlined_limb(
    scene: &mut vello::Scene,
    a: Point,
    b: Point,
    width: f64,
    outline_extra: f64,
    fill_color: Color,
) {
    let line = Line::new(a, b);
    scene.stroke(
        &Stroke::new(width + outline_extra)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &line,
    );
    scene.stroke(
        &Stroke::new(width).with_caps(Cap::Round).with_join(Join::Round),
        Affine::IDENTITY,
        fill_color,
        None,
        &line,
    );
}

pub(crate) fn stroke_verlet_ribbon(
    scene: &mut vello::Scene,
    path: &BezPath,
    xform: Affine,
    width: f64,
    fill_col: Color,
    ink_col: Color,
) {
    scene.stroke(
        &Stroke::new(width + 2.6)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
        xform,
        ink_col,
        None,
        path,
    );
    scene.stroke(
        &Stroke::new(width).with_caps(Cap::Round).with_join(Join::Round),
        xform,
        fill_col,
        None,
        path,
    );
}

fn draw_obstacle(
    base: &mut vello::Scene,
    obs: &ArenaObstacle,
    viewport: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
) {
    let ground = iso.project_ground(obs.pos, viewport);
    let scale = iso.effective_scale();
    let zoom = iso.zoom as f64;
    let obs_scale = ((obs.radius as f64 * scale as f64) / 24.0).clamp(0.75 * zoom, 1.8 * zoom);
    let xform = Affine::translate((ground.x, ground.y - 10.0 * obs_scale)) * Affine::scale(obs_scale);
    base.append(&svg.prop_cover_pillar.scene, Some(xform));

    // Kind-specific subtle trim stripe
    let trim_col = match obs.kind {
        ObstacleKind::ConcretePillar => return,
        ObstacleKind::SpaetiBollard => palette::NEON_CYAN_OSC,
        ObstacleKind::UBahnBeam => Color::from_rgba8(224, 184, 48, 255),
    };
    let stripe = Line::new(
        (ground.x - 20.0 * obs_scale, ground.y - 34.0 * obs_scale),
        (ground.x, ground.y - 24.0 * obs_scale),
    );
    base.stroke(
        &Stroke::new(3.2 * obs_scale),
        Affine::IDENTITY,
        trim_col,
        None,
        &stripe,
    );
}

fn draw_voltage_pylon(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pylon: &VoltagePylon,
    tick: u64,
    viewport: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
) {
    let ground = iso.project_ground(pylon.pos, viewport);
    let zoom = iso.zoom as f64;
    let pylon_s = 1.05 * zoom;
    let xform = Affine::translate((ground.x, ground.y - 12.0 * pylon_s)) * Affine::scale(pylon_s);
    base.append(&svg.prop_voltage_pylon.scene, Some(xform));

    let ready = pylon.cooldown_ticks == 0;
    let charge_frac = if ready {
        pylon.charge.clamp(0.0, 1.0).max(0.15)
    } else {
        (1.0 - (pylon.cooldown_ticks as f32 / 360.0)).clamp(0.05, 0.95)
    };
    let gauge_col = if ready && pylon.charge >= 0.95 {
        palette::NEON_CYAN_OSC
    } else if ready {
        palette::SODIUM_AMBER
    } else {
        Color::from_rgba8(120, 132, 160, 255)
    };

    // Circular isometric charge gauge around pylon base
    let base_ring = Ellipse::new(ground, (34.0 * zoom, 17.0 * zoom), 0.0);
    base.stroke(
        &Stroke::new(2.0 * zoom),
        Affine::IDENTITY,
        palette::with_alpha(palette::INK_PRIMARY, 0.75),
        None,
        &base_ring,
    );
    let gauge_arc = build_iso_arc(
        ground,
        34.0 * zoom,
        17.0 * zoom,
        -std::f64::consts::FRAC_PI_2,
        charge_frac as f64 * std::f64::consts::TAU,
    );
    base.stroke(
        &Stroke::new(3.2 * zoom).with_caps(Cap::Round),
        Affine::IDENTITY,
        gauge_col,
        None,
        &gauge_arc,
    );
    emissive.stroke(
        &Stroke::new(3.5 * zoom).with_caps(Cap::Round),
        Affine::IDENTITY,
        palette::with_alpha(gauge_col, 0.8),
        None,
        &gauge_arc,
    );

    // Bright cyan orb & crackling arc when ready
    if ready {
        let orb_pt = Point::new(ground.x, ground.y - 92.0 * pylon_s);
        let pulse = 1.0 + 0.22 * ((tick as f32 / 120.0) * 8.0).sin().abs() as f64;
        let orb = Ellipse::new(orb_pt, (7.5 * pylon_s * pulse, 7.5 * pylon_s * pulse), 0.0);
        base.fill(Fill::NonZero, Affine::IDENTITY, palette::WHITE, None, &orb);
        emissive.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &Ellipse::new(orb_pt, (11.5 * pylon_s * pulse, 11.5 * pylon_s * pulse), 0.0),
        );
    }
}

fn draw_supply_crate(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    crate_item: &SupplyCrate,
    viewport: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
) {
    let ground = iso.project_ground(crate_item.pos, viewport);
    let zoom = iso.zoom as f64;
    let s = 1.0 * zoom;
    let xform = Affine::translate((ground.x, ground.y - 8.0 * s)) * Affine::scale(s);
    base.append(&svg.prop_supply_crate.scene, Some(xform));

    let led_col = match crate_item.drop {
        SupplyDropKind::SignalShards(_) => palette::SODIUM_AMBER,
        SupplyDropKind::BatteryHp(_) => palette::BATTERY_GREEN,
        SupplyDropKind::CryoHeatVent => palette::CRYO_ICE,
    };
    let led = Ellipse::new((ground.x, ground.y - 16.0 * s), (4.5 * s, 2.5 * s), 0.0);
    base.fill(Fill::NonZero, Affine::IDENTITY, led_col, None, &led);
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(led_col, 0.85),
        None,
        &led,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_enemy(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    enemy: &engine_core::world::EnemySnapshot,
    precomputed_glitch: Option<&[BezPath]>,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
    svg: &SvgLibrary,
) {
    let ground = iso.project_ground(enemy.pos, viewport);
    let zoom = iso.zoom as f64;
    draw_enemy_at_ground(
        base,
        emissive,
        enemy,
        precomputed_glitch,
        snapshot,
        telemetry,
        ground,
        zoom,
        svg,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_enemy_at_ground(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    enemy: &engine_core::world::EnemySnapshot,
    precomputed_glitch: Option<&[BezPath]>,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    ground: Point,
    zoom: f64,
    svg: &SvgLibrary,
) {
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
    let pos = Point::new(
        ground.x + rig_pose.offset.x as f64 * zoom,
        ground.y + rig_pose.offset.y as f64 * zoom,
    );

    match enemy.kind {
        EnemyKind::SoundcheckDummy => {
            let mode = snapshot.soundcheck_mode;
            let ped_col = match mode {
                SoundcheckMode::NoiseGate if !enemy.gate_breached => palette::SODIUM_AMBER,
                _ => palette::NEON_CYAN_OSC,
            };
            let ped = Ellipse::new(ground, (26.0 * zoom, 13.0 * zoom), 0.0);
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                Color::from_rgba8(16, 26, 38, 230),
                None,
                &ped,
            );
            base.stroke(&Stroke::new(2.2 * zoom), Affine::IDENTITY, ped_col, None, &ped);
            emissive.stroke(&Stroke::new(2.6 * zoom), Affine::IDENTITY, ped_col, None, &ped);

            let holo_col = if enemy.hit_flash {
                palette::ACID_MAGENTA
            } else {
                palette::NEON_CYAN_OSC
            };
            let xform = Affine::translate((pos.x, pos.y))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * zoom,
                    rig_pose.squash_scale.y as f64 * zoom,
                );
            let mut torso = BezPath::new();
            torso.move_to(Point::new(-16.0, -28.0));
            torso.line_to(Point::new(16.0, -28.0));
            torso.line_to(Point::new(12.0, -76.0));
            torso.line_to(Point::new(-12.0, -76.0));
            torso.close_path();
            let head = Ellipse::new((0.0, -92.0), (11.0, 12.0), 0.0);
            let spine = Line::new((0.0, -6.0), (0.0, -80.0));
            for scene in [&mut *base, &mut *emissive] {
                scene.fill(
                    Fill::NonZero,
                    xform,
                    palette::with_alpha(holo_col, 0.16),
                    None,
                    &torso,
                );
                scene.stroke(&Stroke::new(2.0), xform, holo_col, None, &torso);
                scene.stroke(&Stroke::new(2.0), xform, holo_col, None, &head);
                scene.stroke(&Stroke::new(1.5), xform, holo_col, None, &spine);
            }

            // Mode-specific visual attachments
            match mode {
                SoundcheckMode::Standard => {}
                SoundcheckMode::Shielded => {
                    if enemy.shield > 0.0 || enemy.max_shield > 0.0 {
                        let barrier = Rect::new(
                            pos.x - 28.0 * zoom,
                            pos.y - 96.0 * zoom,
                            pos.x + 28.0 * zoom,
                            pos.y - 16.0 * zoom,
                        );
                        base.fill(
                            Fill::NonZero,
                            Affine::IDENTITY,
                            palette::with_alpha(palette::NEON_CYAN_OSC, 0.14),
                            None,
                            &barrier,
                        );
                        base.stroke(
                            &Stroke::new(2.4 * zoom),
                            Affine::IDENTITY,
                            palette::NEON_CYAN_OSC,
                            None,
                            &barrier,
                        );
                        emissive.stroke(
                            &Stroke::new(3.0 * zoom),
                            Affine::IDENTITY,
                            palette::with_alpha(palette::NEON_CYAN_OSC, 0.72),
                            None,
                            &barrier,
                        );
                    }
                }
                SoundcheckMode::NoiseGate => {
                    let shutter_col = if enemy.gate_breached {
                        palette::NEON_CYAN_OSC
                    } else {
                        palette::SODIUM_AMBER
                    };
                    let shutter = Ellipse::new(
                        (pos.x, pos.y - 50.0 * zoom),
                        (34.0 * zoom, 18.0 * zoom),
                        0.0,
                    );
                    base.stroke(
                        &Stroke::new(3.2 * zoom),
                        Affine::IDENTITY,
                        shutter_col,
                        None,
                        &shutter,
                    );
                    emissive.stroke(
                        &Stroke::new(3.6 * zoom),
                        Affine::IDENTITY,
                        palette::with_alpha(shutter_col, 0.8),
                        None,
                        &shutter,
                    );
                }
                SoundcheckMode::HiPass => {
                    // Rotating cyan high-pass deflector diamond & chevron ring
                    let ring_c = Point::new(pos.x, pos.y - 52.0 * zoom);
                    let rot = (snapshot.tick as f64 / 120.0) * 1.9;
                    let rx = 36.0 * zoom;
                    let ry = 19.0 * zoom;
                    let mut diamond = BezPath::new();
                    for i in 0..4 {
                        let ang = rot + (i as f64) * std::f64::consts::FRAC_PI_2;
                        let pt = Point::new(ring_c.x + ang.cos() * rx, ring_c.y + ang.sin() * ry);
                        if i == 0 {
                            diamond.move_to(pt);
                        } else {
                            diamond.line_to(pt);
                        }
                    }
                    diamond.close_path();
                    base.stroke(
                        &Stroke::new(2.6 * zoom).with_join(Join::Miter),
                        Affine::IDENTITY,
                        palette::NEON_CYAN_OSC,
                        None,
                        &diamond,
                    );
                    emissive.stroke(
                        &Stroke::new(3.2 * zoom).with_join(Join::Miter),
                        Affine::IDENTITY,
                        palette::with_alpha(palette::NEON_CYAN_OSC, 0.85),
                        None,
                        &diamond,
                    );
                    // Orbiting chevron fin ticks
                    for i in 0..4 {
                        let a = rot + (i as f64) * std::f64::consts::FRAC_PI_2 + std::f64::consts::FRAC_PI_4;
                        let p_in = Point::new(
                            ring_c.x + a.cos() * rx * 0.72,
                            ring_c.y + a.sin() * ry * 0.72,
                        );
                        let p_out = Point::new(
                            ring_c.x + a.cos() * rx * 1.15,
                            ring_c.y + a.sin() * ry * 1.15,
                        );
                        let tick_line = Line::new(p_in, p_out);
                        base.stroke(
                            &Stroke::new(2.4 * zoom).with_caps(Cap::Round),
                            Affine::IDENTITY,
                            palette::WHITE,
                            None,
                            &tick_line,
                        );
                        emissive.stroke(
                            &Stroke::new(2.8 * zoom).with_caps(Cap::Round),
                            Affine::IDENTITY,
                            palette::NEON_CYAN_OSC,
                            None,
                            &tick_line,
                        );
                    }
                }
            }
        }
        EnemyKind::GroundHum => {
            let ring_r = (34.0 + rig_pose.ring_pulse as f64 * 12.0) * zoom;
            let sine_ring = construct_iso_ring(
                ground,
                ring_r,
                ring_r * 0.5,
                &telemetry.waveform,
                0.08 + rig_pose.telegraph_charge as f64 * 0.10,
            );
            base.stroke(
                &Stroke::new(2.0 * zoom),
                Affine::IDENTITY,
                palette::SODIUM_AMBER,
                None,
                &sine_ring,
            );
            emissive.stroke(
                &Stroke::new(2.6 * zoom),
                Affine::IDENTITY,
                palette::with_alpha(palette::SODIUM_AMBER, 0.75),
                None,
                &sine_ring,
            );

            let xform = Affine::translate((pos.x, pos.y - 24.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * zoom * 0.95,
                    rig_pose.squash_scale.y as f64 * zoom * 0.95,
                );
            base.append(&svg.ground_hum.scene, Some(xform));
            if rig_pose.telegraph_charge > 0.1 {
                let glow = Ellipse::new(
                    (pos.x, pos.y - 34.0 * zoom),
                    (22.0 * zoom, 14.0 * zoom),
                    0.0,
                );
                emissive.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::SODIUM_AMBER, rig_pose.telegraph_charge * 0.6),
                    None,
                    &glow,
                );
            }
        }
        EnemyKind::StaticGlitch => {
            let owned_slices;
            let slices = match precomputed_glitch {
                Some(s) => s,
                None => {
                    owned_slices = construct_static_glitch_slices(
                        pos,
                        78.0 * zoom,
                        46.0 * zoom,
                        snapshot.tick,
                        snapshot.clock.beat_pulse,
                    );
                    &owned_slices
                }
            };
            let core_col = if enemy.hit_flash {
                palette::WHITE
            } else {
                palette::ACID_MAGENTA
            };
            for (idx, slice) in slices.iter().enumerate() {
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    if idx % 3 == 0 {
                        Color::from_rgba8(255, 130, 185, 235)
                    } else {
                        core_col
                    },
                    None,
                    slice,
                );
                base.stroke(
                    &Stroke::new(1.4 * zoom),
                    Affine::IDENTITY,
                    palette::INK_PRIMARY,
                    None,
                    slice,
                );
                emissive.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::ACID_MAGENTA, 0.72),
                    None,
                    slice,
                );
            }
            let eye_y = pos.y - 62.0 * zoom;
            for dx in [-6.0, 6.0] {
                let eye = Line::new(
                    (pos.x + (dx - 3.5) * zoom, eye_y),
                    (pos.x + (dx + 3.5) * zoom, eye_y),
                );
                base.stroke(
                    &Stroke::new(2.2 * zoom),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &eye,
                );
                emissive.stroke(
                    &Stroke::new(2.5 * zoom),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &eye,
                );
            }
        }
        EnemyKind::NoiseGateTurret => {
            let asset = if enemy.gate_breached {
                &svg.noise_gate_open
            } else {
                &svg.noise_gate_closed
            };
            let xform = Affine::translate((pos.x, pos.y - 22.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * zoom,
                    rig_pose.squash_scale.y as f64 * zoom,
                );
            base.append(&asset.scene, Some(xform));

            let led_col = if enemy.gate_breached {
                palette::NEON_CYAN_OSC
            } else {
                palette::SODIUM_AMBER
            };
            let ring = Ellipse::new(ground, (40.0 * zoom, 20.0 * zoom), 0.0);
            emissive.stroke(
                &Stroke::new(2.4 * zoom),
                Affine::IDENTITY,
                palette::with_alpha(led_col, 0.55 + rig_pose.telegraph_charge * 0.4),
                None,
                &ring,
            );
        }
        EnemyKind::SubGolemBouncer => {
            let xform = Affine::translate((pos.x, pos.y - 24.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * zoom * 1.12,
                    rig_pose.squash_scale.y as f64 * zoom * 1.12,
                );
            base.append(&svg.sub_golem.scene, Some(xform));

            for dx in [-18.0, 22.0] {
                let sub_pt =
                    Point::new(pos.x + dx * 1.12 * zoom, pos.y - (24.0 + 38.0 * 1.12) * zoom);
                let sub_ring = Ellipse::new(
                    sub_pt,
                    (7.0 * (1.0 + rig_pose.ring_pulse as f64 * 0.3) * zoom, 9.0 * zoom),
                    0.0,
                );
                emissive.stroke(
                    &Stroke::new(2.0 * zoom),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &sub_ring,
                );
            }

            if enemy.shield > 0.0 {
                let shield_r = 58.0 * zoom;
                let shield = Ellipse::new(
                    (pos.x, pos.y - 44.0 * zoom),
                    (shield_r, shield_r * 0.85),
                    0.0,
                );
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.14),
                    None,
                    &shield,
                );
                base.stroke(
                    &Stroke::new(2.6 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.85),
                    None,
                    &shield,
                );
                emissive.stroke(
                    &Stroke::new(3.0 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.7),
                    None,
                    &shield,
                );
            }
        }
        EnemyKind::HiPassDrone => {
            let drone_center = Point::new(pos.x, pos.y - 44.0 * zoom);
            let xform = Affine::translate((drone_center.x, drone_center.y))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * zoom * 0.92,
                    rig_pose.squash_scale.y as f64 * zoom * 0.92,
                );
            base.append(&svg.hi_pass_drone.scene, Some(xform));

            let core = Ellipse::new(
                (drone_center.x, drone_center.y - 3.0 * zoom),
                (9.0 * zoom, 5.0 * zoom),
                0.0,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(
                    palette::NEON_CYAN_OSC,
                    0.55 + rig_pose.telegraph_charge * 0.45,
                ),
                None,
                &core,
            );
            if enemy.telegraph_ratio > 0.1 {
                let lock_ring = Ellipse::new(ground, (26.0 * zoom, 13.0 * zoom), 0.0);
                emissive.stroke(
                    &Stroke::new(2.2 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::ACID_MAGENTA, enemy.telegraph_ratio),
                    None,
                    &lock_ring,
                );
            }
        }
        EnemyKind::FeedbackSwarmer => {
            let swarmer_s = 0.85 * zoom;
            let xform = Affine::translate((pos.x, pos.y - 16.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * swarmer_s,
                    rig_pose.squash_scale.y as f64 * swarmer_s,
                );
            base.append(&svg.feedback_swarmer.scene, Some(xform));

            let eye_glow = Ellipse::new(
                (pos.x + 8.0 * swarmer_s, pos.y - 8.0 * swarmer_s),
                (7.0 * swarmer_s, 4.5 * swarmer_s),
                0.0,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(
                    palette::ACID_MAGENTA,
                    0.5 + rig_pose.telegraph_charge * 0.45,
                ),
                None,
                &eye_glow,
            );
        }
        EnemyKind::PhaseLinker => {
            let linker_s = 0.96 * zoom;
            let xform = Affine::translate((pos.x, pos.y - 22.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * linker_s,
                    rig_pose.squash_scale.y as f64 * linker_s,
                );
            base.append(&svg.phase_linker.scene, Some(xform));

            // Floating harmonic prism core glow
            let prism_y = pos.y - 22.0 * zoom - 88.0 * linker_s + rig_pose.prism_bob as f64 * zoom;
            let prism = Ellipse::new((pos.x, prism_y), (11.0 * linker_s, 18.0 * linker_s), 0.0);
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.45 + rig_pose.shield_pulse * 0.45),
                None,
                &prism,
            );
            let ground_ring = Ellipse::new(
                ground,
                (
                    (36.0 + rig_pose.shield_pulse as f64 * 8.0) * zoom,
                    (18.0 + rig_pose.shield_pulse as f64 * 4.0) * zoom,
                ),
                0.0,
            );
            emissive.stroke(
                &Stroke::new(2.2 * zoom),
                Affine::IDENTITY,
                palette::with_alpha(palette::PHASE_VIOLET, 0.65),
                None,
                &ground_ring,
            );
        }
        EnemyKind::RadiatorWardenMidBoss => {
            let warden_s = 1.32 * zoom;
            let xform = Affine::translate((pos.x, pos.y - 34.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * warden_s,
                    rig_pose.squash_scale.y as f64 * warden_s,
                );
            base.append(&svg.radiator_warden.scene, Some(xform));

            // Glowing sodium-amber / Phase-2 magenta furnace core
            let furnace_pt = Point::new(pos.x + 26.0 * warden_s, pos.y - 34.0 * zoom - 38.0 * warden_s);
            let core_col = if enemy.boss_phase >= 2 {
                palette::ACID_MAGENTA
            } else {
                palette::SODIUM_AMBER
            };
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(core_col, 0.72),
                None,
                &Ellipse::new(furnace_pt, (16.0 * warden_s, 18.0 * warden_s), 0.0),
            );

            // Phase 2 glowing amber/magenta steam jets from pipe-organ exhaust stacks!
            if enemy.boss_phase >= 2 {
                let stack_xs = [-33.0, -16.0, 13.5, 29.0];
                for (i, sx) in stack_xs.iter().enumerate() {
                    let phase_t = (snapshot.tick as f32 / 120.0) * 7.5 + i as f32 * 1.1;
                    let jet_h = (28.0 + phase_t.sin().abs() as f64 * 24.0) * warden_s;
                    let base_p = Point::new(
                        pos.x + sx * warden_s,
                        pos.y - 34.0 * zoom - 138.0 * warden_s,
                    );
                    let top_p = Point::new(
                        base_p.x + (phase_t.cos() as f64) * 6.0 * warden_s,
                        base_p.y - jet_h,
                    );
                    let jet_col = if i % 2 == 0 {
                        palette::SODIUM_AMBER
                    } else {
                        palette::ACID_MAGENTA
                    };
                    let jet_stroke = Stroke::new(7.5 * warden_s).with_caps(Cap::Round);
                    base.stroke(
                        &jet_stroke,
                        Affine::IDENTITY,
                        palette::with_alpha(jet_col, 0.65),
                        None,
                        &Line::new(base_p, top_p),
                    );
                    emissive.stroke(
                        &Stroke::new(9.5 * warden_s).with_caps(Cap::Round),
                        Affine::IDENTITY,
                        palette::with_alpha(jet_col, 0.8),
                        None,
                        &Line::new(base_p, top_p),
                    );
                }
            }

            if enemy.telegraph_ratio > 0.05 {
                let warn_r = (82.0 + enemy.telegraph_ratio as f64 * 36.0) * zoom;
                let warn_ring =
                    construct_iso_ring(ground, warn_r, warn_r * 0.5, &telemetry.waveform, 0.06);
                emissive.stroke(
                    &Stroke::new(3.0 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(core_col, enemy.telegraph_ratio),
                    None,
                    &warn_ring,
                );
            }
        }
        EnemyKind::EvictionTransformerBoss => {
            let boss_s = 1.45 * zoom;
            let xform = Affine::translate((pos.x, pos.y - 36.0 * zoom))
                * Affine::rotate(rig_pose.tilt_rad as f64)
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * boss_s,
                    rig_pose.squash_scale.y as f64 * boss_s,
                );
            base.append(&svg.eviction_transformer.scene, Some(xform));

            let core_pt = Point::new(pos.x + 28.0 * boss_s, pos.y - 36.0 * zoom - 39.0 * boss_s);
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::NEON_CYAN_OSC,
                None,
                &Ellipse::new(core_pt, (11.0 * boss_s, 14.0 * boss_s), 0.0),
            );

            if enemy.boss_phase >= 2 || enemy.shield > 0.0 {
                let shield_col = if enemy.boss_phase >= 3 {
                    palette::ACID_MAGENTA
                } else {
                    palette::NEON_CYAN_OSC
                };
                let dome = Ellipse::new(
                    (pos.x, pos.y - 78.0 * zoom),
                    (118.0 * zoom, 108.0 * zoom),
                    0.0,
                );
                base.fill(
                    Fill::NonZero,
                    Affine::IDENTITY,
                    palette::with_alpha(shield_col, 0.10),
                    None,
                    &dome,
                );
                emissive.stroke(
                    &Stroke::new(3.2 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(shield_col, 0.65),
                    None,
                    &dome,
                );
            }

            let spire_tops = [
                Point::new(pos.x - 24.0 * boss_s, pos.y - 36.0 * zoom - 134.0 * boss_s),
                Point::new(pos.x + 4.0 * boss_s, pos.y - 36.0 * zoom - 146.0 * boss_s),
                Point::new(pos.x + 30.0 * boss_s, pos.y - 36.0 * zoom - 134.0 * boss_s),
            ];
            let arc_samples = &telemetry.waveform[0..24];
            let amp = if enemy.boss_phase >= 3 {
                18.0 * zoom
            } else {
                8.0 * zoom
            };
            let arc_a = construct_waveform_slash(spire_tops[0], spire_tops[1], arc_samples, amp);
            let arc_b = construct_waveform_slash(spire_tops[1], spire_tops[2], arc_samples, amp);
            let arc_col = if enemy.boss_phase >= 3 {
                palette::ACID_MAGENTA
            } else {
                palette::SODIUM_AMBER
            };
            for arc in [&arc_a, &arc_b] {
                base.stroke(&Stroke::new(2.6 * zoom), Affine::IDENTITY, arc_col, None, arc);
                emissive.stroke(&Stroke::new(3.2 * zoom), Affine::IDENTITY, arc_col, None, arc);
            }

            if enemy.telegraph_ratio > 0.05 {
                let warn_r = (95.0 + enemy.telegraph_ratio as f64 * 45.0) * zoom;
                let warn_ring =
                    construct_iso_ring(ground, warn_r, warn_r * 0.5, &telemetry.waveform, 0.06);
                emissive.stroke(
                    &Stroke::new(3.0 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::ACID_MAGENTA, enemy.telegraph_ratio),
                    None,
                    &warn_ring,
                );
            }
        }
        EnemyKind::CapacitorTower => {
            let cap_s = 1.08 * zoom;
            let xform = Affine::translate((pos.x, pos.y - 18.0 * zoom))
                * Affine::scale_non_uniform(
                    rig_pose.squash_scale.x as f64 * cap_s,
                    rig_pose.squash_scale.y as f64 * cap_s,
                );
            base.append(&svg.capacitor_tower.scene, Some(xform));

            for cy in [-28.0_f64, -48.0] {
                let ring = Ellipse::new(
                    (pos.x, pos.y - 18.0 * zoom + cy * cap_s),
                    (20.0 * cap_s, 8.5 * cap_s),
                    0.0,
                );
                emissive.stroke(
                    &Stroke::new(2.6 * zoom),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.55 + rig_pose.ring_pulse * 0.4),
                    None,
                    &ring,
                );
            }
            let finial = Point::new(pos.x, pos.y - 18.0 * zoom - 104.0 * cap_s);
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::SODIUM_AMBER,
                None,
                &Ellipse::new(finial, (6.5 * cap_s, 6.5 * cap_s), 0.0),
            );
        }
    }

    // Harmonic tether shield aura for PhaseLinker-protected allies
    if enemy.tethered_shielded {
        let aura = Ellipse::new(
            (pos.x, pos.y - 36.0 * zoom),
            (46.0 * zoom, 38.0 * zoom),
            0.0,
        );
        base.stroke(
            &Stroke::new(2.0 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(palette::PHASE_VIOLET, 0.78),
            None,
            &aura,
        );
        emissive.stroke(
            &Stroke::new(2.6 * zoom),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.55),
            None,
            &aura,
        );
    }

    // Crisp vector HP / Shield / Gate bar above damaged or shielded enemies
    if !matches!(
        enemy.kind,
        EnemyKind::EvictionTransformerBoss | EnemyKind::RadiatorWardenMidBoss
    ) && (enemy.hp < enemy.max_hp
        || enemy.shield > 0.0
        || enemy.staggered
        || enemy.telegraph_ratio > 0.05)
    {
        let bar_y = match enemy.kind {
            EnemyKind::SubGolemBouncer => pos.y - 140.0 * zoom,
            EnemyKind::SoundcheckDummy | EnemyKind::PhaseLinker | EnemyKind::CapacitorTower => {
                pos.y - 118.0 * zoom
            }
            _ => pos.y - 98.0 * zoom,
        };
        draw_enemy_status_bar(base, enemy, Point::new(pos.x, bar_y), zoom);
    }
}

fn draw_enemy_status_bar(
    base: &mut vello::Scene,
    enemy: &engine_core::world::EnemySnapshot,
    center_top: Point,
    zoom: f64,
) {
    let bw = 54.0 * zoom;
    let bh = 6.0 * zoom;
    let x0 = center_top.x - bw * 0.5;
    let bg = RoundedRect::new(
        x0 - 1.5 * zoom,
        center_top.y - 1.5 * zoom,
        x0 + bw + 1.5 * zoom,
        center_top.y + bh + 1.5 * zoom,
        2.0 * zoom,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &bg,
    );

    let hp_frac = (enemy.hp / enemy.max_hp.max(1.0)).clamp(0.0, 1.0) as f64;
    if hp_frac > 0.0 {
        let hp_rect = Rect::new(x0, center_top.y, x0 + bw * hp_frac, center_top.y + bh);
        let col = if enemy.kind == EnemyKind::SoundcheckDummy {
            palette::NEON_CYAN_OSC
        } else {
            palette::ACID_MAGENTA
        };
        base.fill(Fill::NonZero, Affine::IDENTITY, col, None, &hp_rect);
    }

    if enemy.max_shield > 0.0 && enemy.shield > 0.0 {
        let sh_frac = (enemy.shield / enemy.max_shield).clamp(0.0, 1.0) as f64;
        let sh_rect = Rect::new(
            x0,
            center_top.y - 5.0 * zoom,
            x0 + bw * sh_frac,
            center_top.y - 1.5 * zoom,
        );
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &sh_rect,
        );
    }

    if enemy.kind == EnemyKind::NoiseGateTurret && !enemy.gate_breached {
        let gate_rect = Rect::new(
            x0,
            center_top.y + bh + 2.0 * zoom,
            x0 + bw,
            center_top.y + bh + 5.0 * zoom,
        );
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::SODIUM_AMBER,
            None,
            &gate_rect,
        );
    }
}

pub(crate) fn draw_boss_phase_bar(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    boss: &engine_core::world::EnemySnapshot,
    viewport: Vec2,
) {
    let w = viewport.x as f64;
    let scale = (viewport.y / 1080.0).max(0.5) as f64;
    let bw = (w * 0.42).min(680.0 * scale);
    let bh = 12.0 * scale;
    let x0 = (w - bw) * 0.5;
    let y0 = 34.0 * scale;

    let frame = RoundedRect::new(
        x0 - 4.0 * scale,
        y0 - 4.0 * scale,
        x0 + bw + 4.0 * scale,
        y0 + bh + 4.0 * scale,
        4.0 * scale,
    );
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::INK_PRIMARY,
        None,
        &frame,
    );
    base.stroke(
        &Stroke::new(2.0 * scale),
        Affine::IDENTITY,
        palette::SODIUM_AMBER,
        None,
        &frame,
    );

    let hp_frac = (boss.hp / boss.max_hp.max(1.0)).clamp(0.0, 1.0) as f64;
    let bar_col = match boss.boss_phase {
        0 | 1 => palette::SODIUM_AMBER,
        2 => palette::NEON_CYAN_OSC,
        _ => palette::ACID_MAGENTA,
    };
    let fill_rect = Rect::new(x0, y0, x0 + bw * hp_frac, y0 + bh);
    base.fill(Fill::NonZero, Affine::IDENTITY, bar_col, None, &fill_rect);
    emissive.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(bar_col, 0.55),
        None,
        &fill_rect,
    );
}

fn draw_phase_tethers(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    tethers: &[PhaseTetherSnapshot],
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    if tethers.is_empty() {
        return;
    }
    let z = iso.zoom as f64;
    let samples = &telemetry.waveform[16..44];
    for tether in tethers {
        let a = iso.project_point(Vec3::new(tether.from.x, tether.from.y, 1.65), viewport);
        let b = iso.project_point(Vec3::new(tether.to.x, tether.to.y, 0.95), viewport);
        let beam = construct_waveform_slash(a, b, samples, 8.5 * z);
        base.stroke(
            &Stroke::new(3.2 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::PHASE_VIOLET,
            None,
            &beam,
        );
        base.stroke(
            &Stroke::new(1.5 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &beam,
        );
        emissive.stroke(
            &Stroke::new(3.8 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::with_alpha(palette::PHASE_VIOLET, 0.85),
            None,
            &beam,
        );
    }
}

fn draw_capacitor_boss_beams(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let Some(boss) = snapshot
        .enemies
        .iter()
        .find(|e| e.kind == EnemyKind::EvictionTransformerBoss && e.hp > 0.0)
    else {
        return;
    };
    let z = iso.zoom as f64;
    let boss_core = iso.project_point(Vec3::new(boss.pos.x, boss.pos.y, 1.55), viewport);
    let samples = &telemetry.waveform[0..28];

    for tower in snapshot
        .enemies
        .iter()
        .filter(|e| e.kind == EnemyKind::CapacitorTower && e.hp > 0.0)
    {
        let tower_top = iso.project_point(Vec3::new(tower.pos.x, tower.pos.y, 2.05), viewport);
        let beam = construct_waveform_slash(tower_top, boss_core, samples, 10.5 * z);
        base.stroke(
            &Stroke::new(3.4 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &beam,
        );
        base.stroke(
            &Stroke::new(1.4 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::WHITE,
            None,
            &beam,
        );
        emissive.stroke(
            &Stroke::new(4.2 * z).with_caps(Cap::Round),
            Affine::IDENTITY,
            palette::NEON_CYAN_OSC,
            None,
            &beam,
        );
    }
}

fn draw_pickup(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pickup: &engine_core::world::PickupSnapshot,
    tick: u64,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let bob = ((tick as f32 / 120.0) * 4.2).sin() * 0.14 + 0.35;
    let pt = iso.project_point(Vec3::new(pickup.pos.x, pickup.pos.y, bob), viewport);
    let z = iso.zoom as f64;

    match pickup.kind {
        PickupKind::SignalShards(_) => {
            let mut diamond = BezPath::new();
            diamond.move_to(Point::new(pt.x, pt.y - 12.0 * z));
            diamond.line_to(Point::new(pt.x + 9.0 * z, pt.y));
            diamond.line_to(Point::new(pt.x, pt.y + 12.0 * z));
            diamond.line_to(Point::new(pt.x - 9.0 * z, pt.y));
            diamond.close_path();
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::SODIUM_AMBER,
                None,
                &diamond,
            );
            base.stroke(
                &Stroke::new(2.0 * z),
                Affine::IDENTITY,
                palette::INK_PRIMARY,
                None,
                &diamond,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::SODIUM_AMBER, 0.78),
                None,
                &diamond,
            );
        }
        PickupKind::BatteryHp(_) => {
            let body = RoundedRect::new(
                pt.x - 10.0 * z,
                pt.y - 10.0 * z,
                pt.x + 10.0 * z,
                pt.y + 10.0 * z,
                3.0 * z,
            );
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::CONCRETE_SHADOW,
                None,
                &body,
            );
            base.stroke(
                &Stroke::new(2.2 * z),
                Affine::IDENTITY,
                palette::INK_PRIMARY,
                None,
                &body,
            );
            let h_bar = Line::new((pt.x - 5.5 * z, pt.y), (pt.x + 5.5 * z, pt.y));
            let v_bar = Line::new((pt.x, pt.y - 5.5 * z), (pt.x, pt.y + 5.5 * z));
            for seg in [&h_bar, &v_bar] {
                base.stroke(
                    &Stroke::new(3.0 * z).with_caps(Cap::Round),
                    Affine::IDENTITY,
                    palette::BATTERY_GREEN,
                    None,
                    seg,
                );
                emissive.stroke(
                    &Stroke::new(3.4 * z).with_caps(Cap::Round),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    seg,
                );
            }
        }
        PickupKind::CryoHeatVent => {
            let mut hex = BezPath::new();
            for i in 0..6 {
                let ang = (i as f64 / 6.0) * std::f64::consts::TAU;
                let p = Point::new(pt.x + ang.cos() * 10.5 * z, pt.y + ang.sin() * 10.5 * z);
                if i == 0 {
                    hex.move_to(p);
                } else {
                    hex.line_to(p);
                }
            }
            hex.close_path();
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::CRYO_ICE,
                None,
                &hex,
            );
            base.stroke(
                &Stroke::new(2.0 * z),
                Affine::IDENTITY,
                palette::INK_PRIMARY,
                None,
                &hex,
            );
            emissive.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::NEON_CYAN_OSC, 0.72),
                None,
                &hex,
            );
        }
        PickupKind::Cartridge(_) => {
            let cart = RoundedRect::new(
                pt.x - 14.0 * z,
                pt.y - 10.0 * z,
                pt.x + 14.0 * z,
                pt.y + 10.0 * z,
                3.0 * z,
            );
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::CONCRETE_BRUTAL,
                None,
                &cart,
            );
            base.stroke(
                &Stroke::new(2.2 * z),
                Affine::IDENTITY,
                palette::INK_PRIMARY,
                None,
                &cart,
            );

            let led = Line::new((pt.x - 9.0 * z, pt.y), (pt.x + 9.0 * z, pt.y));
            base.stroke(
                &Stroke::new(3.0 * z),
                Affine::IDENTITY,
                palette::ACID_MAGENTA,
                None,
                &led,
            );
            emissive.stroke(
                &Stroke::new(3.5 * z),
                Affine::IDENTITY,
                palette::ACID_MAGENTA,
                None,
                &led,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_zone_portal(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pos: Vec2,
    open: bool,
    tick: u64,
    beat_pulse: f32,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let center = iso.project_ground(pos, viewport);
    let z = iso.zoom as f64;
    let col = if open {
        palette::NEON_CYAN_OSC
    } else {
        palette::SODIUM_AMBER
    };
    let rx = (46.0 + beat_pulse as f64 * 6.0) * z;
    let ry = rx * 0.5;
    let outer = Ellipse::new(center, (rx, ry), 0.0);
    let rot_phase = (tick as f64 * 0.04) % std::f64::consts::TAU;
    let inner = Ellipse::new(center, (rx * 0.62, ry * 0.62), rot_phase * 0.05);

    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(col, if open { 0.22 } else { 0.08 }),
        None,
        &outer,
    );
    base.stroke(&Stroke::new(2.8 * z), Affine::IDENTITY, col, None, &outer);
    base.stroke(
        &Stroke::new(1.8 * z),
        Affine::IDENTITY,
        palette::ACID_MAGENTA,
        None,
        &inner,
    );
    if open {
        emissive.stroke(&Stroke::new(3.4 * z), Affine::IDENTITY, col, None, &outer);
        emissive.stroke(
            &Stroke::new(2.2 * z),
            Affine::IDENTITY,
            palette::ACID_MAGENTA,
            None,
            &inner,
        );
    }
}

fn draw_workbench_marker(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pos: Vec2,
    tick: u64,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let c = iso.project_ground(pos, viewport);
    let z = iso.zoom as f64;
    let pulse = 0.55 + 0.35 * ((tick as f32 / 120.0) * 3.5).sin();
    let ring = Ellipse::new(c, (34.0 * z, 17.0 * z), 0.0);
    base.stroke(
        &Stroke::new(2.0 * z),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, pulse),
        None,
        &ring,
    );
    emissive.stroke(
        &Stroke::new(2.4 * z),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, pulse),
        None,
        &ring,
    );
}

fn draw_eviction_notice_marker(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    pos: Vec2,
    tick: u64,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let c = iso.project_ground(pos, viewport);
    let z = iso.zoom as f64;
    let pulse = 0.55 + 0.35 * ((tick as f32 / 120.0) * 4.0).sin();
    let ring = Ellipse::new(c, (26.0 * z, 13.0 * z), 0.0);
    let red = Color::from_rgba8(217, 59, 78, 255);
    base.stroke(
        &Stroke::new(2.0 * z),
        Affine::IDENTITY,
        palette::with_alpha(red, pulse),
        None,
        &ring,
    );
    emissive.stroke(
        &Stroke::new(2.4 * z),
        Affine::IDENTITY,
        palette::with_alpha(red, pulse * 0.8),
        None,
        &ring,
    );
}

fn draw_slide_ribbon(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    ribbon: &engine_core::world::SlideRibbonSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let start = iso.project_point(Vec3::new(ribbon.start.x, ribbon.start.y, 0.75), viewport);
    let end = iso.project_point(Vec3::new(ribbon.end.x, ribbon.end.y, 0.75), viewport);
    let z = iso.zoom as f64;
    draw_slide_ribbon_points(base, emissive, ribbon, telemetry, start, end, z);
}

pub(crate) fn draw_slide_ribbon_points(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    ribbon: &engine_core::world::SlideRibbonSnapshot,
    telemetry: &AudioTelemetry,
    start: Point,
    end: Point,
    z: f64,
) {
    let path = construct_slide_ribbon(start, end, &telemetry.waveform, 16.0 * z);

    let stroke_col = palette::with_alpha(palette::rgba(ribbon.stroke_rgba), ribbon.alpha * 0.85);
    let emit_col = palette::with_alpha(palette::rgba(ribbon.emissive_rgba), ribbon.alpha * 0.9);
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::with_alpha(stroke_col, 0.35),
        None,
        &path,
    );
    base.stroke(
        &Stroke::new(2.4 * z),
        Affine::IDENTITY,
        stroke_col,
        None,
        &path,
    );
    emissive.stroke(
        &Stroke::new(3.2 * z),
        Affine::IDENTITY,
        emit_col,
        None,
        &path,
    );
}

fn draw_waveform_attack(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    attack: &engine_core::world::AttackSnapshot,
    telemetry: &AudioTelemetry,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let origin = iso.project_point(Vec3::new(attack.origin.x, attack.origin.y, 0.85), viewport);
    let target = iso.project_point(Vec3::new(attack.pos.x, attack.pos.y, 0.85), viewport);
    let z = iso.zoom as f64;
    draw_waveform_attack_points(base, emissive, attack, telemetry, origin, target, z);
}

pub(crate) fn draw_waveform_attack_points(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    attack: &engine_core::world::AttackSnapshot,
    telemetry: &AudioTelemetry,
    origin: Point,
    target: Point,
    z: f64,
) {
    let fade = (1.0 - attack.age_norm * 0.55).clamp(0.2, 1.0);

    let mut blended = [0.0_f32; 48];
    for (i, out) in blended.iter_mut().enumerate() {
        let t = i as f32 / 47.0;
        let live = telemetry.waveform[(i * 2) % telemetry.waveform.len()];
        let shape = match attack.waveform {
            Waveform::Sine => (t * std::f32::consts::TAU * 3.0).sin(),
            Waveform::TriangleSub => ((t * 3.0).fract() * 4.0 - 2.0).abs() - 1.0,
            Waveform::Sawtooth => ((t * 4.0).fract() * 2.0) - 1.0,
            Waveform::Square { pulse_width } | Waveform::PwmSquare { pulse_width } => {
                if (t * 4.0).fract() < pulse_width {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Noise => ((i as f32 * 12.9898).sin() * 43758.547).fract() * 2.0 - 1.0,
            Waveform::SuperSaw { spread_cents } => {
                let s1 = ((t * 4.0).fract() * 2.0) - 1.0;
                let s2 = ((t * (4.0 + spread_cents * 0.02)).fract() * 2.0) - 1.0;
                s1 * 0.65 + s2 * 0.45
            }
            Waveform::HardSyncAcid { sync_ratio } => {
                let carrier = (t * 3.0 * sync_ratio.max(1.0)).fract() * 2.0 - 1.0;
                let env = 1.0 - (t * 3.0).fract() * 0.35;
                carrier * env
            }
        };
        *out = shape * 0.55 + live * 0.85;
    }

    let transient_mult = 1.0 + telemetry.peak_transient.clamp(0.0, 1.0) as f64 * 1.1;
    let accent_mult = if attack.accent { 1.65 } else { 1.0 };
    let amp = (18.0 + attack.width as f64 * 22.0) * z * accent_mult;
    let stroke_w = (2.8 * z) * transient_mult * if attack.accent { 1.45 } else { 1.0 };

    let slash = construct_waveform_slash(origin, target, &blended, amp);
    let col = palette::with_alpha(palette::rgba(attack.stroke_rgba), fade);
    let emit_col = palette::with_alpha(palette::rgba(attack.emissive_rgba), fade);

    base.stroke(
        &Stroke::new(stroke_w + 1.8 * z)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
        Affine::IDENTITY,
        col,
        None,
        &slash,
    );
    base.stroke(
        &Stroke::new(stroke_w * 0.45).with_caps(Cap::Round),
        Affine::IDENTITY,
        palette::with_alpha(palette::WHITE, fade * 0.9),
        None,
        &slash,
    );
    emissive.stroke(
        &Stroke::new(stroke_w + 2.4 * z)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
        Affine::IDENTITY,
        emit_col,
        None,
        &slash,
    );
}

fn draw_enemy_hazard(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    hazard: &engine_core::world::HazardSnapshot,
    telemetry: &AudioTelemetry,
    tick: u64,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let z = iso.zoom as f64;
    let fade = (1.0 - hazard.age_norm * 0.5).clamp(0.25, 1.0);
    let col = if hazard.parried {
        palette::NEON_CYAN_OSC
    } else {
        match hazard.kind {
            HazardKind::SineRing => palette::SODIUM_AMBER,
            HazardKind::StaticBolt | HazardKind::TransformerArc => palette::ACID_MAGENTA,
            HazardKind::SubWave => palette::NEON_CYAN_OSC,
            HazardKind::HiPassDart => Color::from_rgba8(0, 245, 212, 255),
            HazardKind::SteamWave => palette::SODIUM_AMBER,
        }
    };

    match hazard.kind {
        HazardKind::SineRing | HazardKind::SubWave => {
            let center = iso.project_ground(hazard.pos, viewport);
            let rx = hazard.radius as f64 * iso.effective_scale() as f64;
            let ry = rx * 0.5;
            let ring = construct_iso_ring(center, rx, ry, &telemetry.waveform, 0.08);
            base.stroke(
                &Stroke::new(2.8 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &ring,
            );
            emissive.stroke(
                &Stroke::new(3.2 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &ring,
            );
        }
        HazardKind::SteamWave => {
            let center = iso.project_ground(hazard.pos, viewport);
            let rx = hazard.radius as f64 * iso.effective_scale() as f64;
            let ry = rx * 0.5;
            let outer = construct_iso_ring(center, rx, ry, &telemetry.waveform, 0.11);
            let inner = Ellipse::new(center, (rx * 0.78, ry * 0.78), 0.0);
            base.stroke(
                &Stroke::new(3.4 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &outer,
            );
            emissive.stroke(
                &Stroke::new(3.8 * z),
                Affine::IDENTITY,
                palette::with_alpha(palette::ACID_MAGENTA, fade * 0.75),
                None,
                &inner,
            );
        }
        HazardKind::StaticBolt | HazardKind::TransformerArc => {
            let a = iso.project_point(Vec3::new(hazard.origin.x, hazard.origin.y, 0.9), viewport);
            let b = iso.project_point(Vec3::new(hazard.pos.x, hazard.pos.y, 0.7), viewport);
            let mut jagged = [0.0_f32; 20];
            for (i, out) in jagged.iter_mut().enumerate() {
                let s = ((tick.wrapping_add(i as u64 * 17)) % 7) as f32 / 3.0 - 1.0;
                *out = s * 0.9;
            }
            let bolt = construct_waveform_slash(a, b, &jagged, 14.0 * z);
            base.stroke(
                &Stroke::new(2.6 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &bolt,
            );
            emissive.stroke(
                &Stroke::new(3.4 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &bolt,
            );
        }
        HazardKind::HiPassDart => {
            let head = iso.project_point(Vec3::new(hazard.pos.x, hazard.pos.y, 0.85), viewport);
            let delta = (hazard.pos - hazard.origin).normalize_or_zero();
            let dir = if delta.length_squared() > 1e-4 {
                delta
            } else {
                Vec2::X
            };
            let tail_world = hazard.pos - dir * 0.7;
            let tail = iso.project_point(Vec3::new(tail_world.x, tail_world.y, 0.85), viewport);
            let streak = Line::new(tail, head);
            base.stroke(
                &Stroke::new(3.2 * z).with_caps(Cap::Round),
                Affine::IDENTITY,
                palette::with_alpha(col, fade),
                None,
                &streak,
            );
            emissive.stroke(
                &Stroke::new(4.0 * z).with_caps(Cap::Round),
                Affine::IDENTITY,
                palette::with_alpha(palette::ACID_MAGENTA, fade * 0.85),
                None,
                &streak,
            );
            let tip = Ellipse::new(head, (4.5 * z, 4.5 * z), 0.0);
            base.fill(
                Fill::NonZero,
                Affine::IDENTITY,
                palette::with_alpha(palette::WHITE, fade),
                None,
                &tip,
            );
        }
    }
}

fn draw_aim_reticle(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    let aim_dir = if snapshot.player.aim_dir.length_squared() > 1e-4 {
        snapshot.player.aim_dir.normalize()
    } else {
        Vec2::X
    };
    let aim_world = snapshot.player.pos + aim_dir * 3.4;
    let c = iso.project_ground(aim_world, viewport);
    let z = iso.zoom as f64;
    let r = (14.0 + snapshot.clock.beat_pulse as f64 * 5.0) * z;
    let ring = Ellipse::new(c, (r, r * 0.5), 0.0);
    base.stroke(
        &Stroke::new(1.6 * z),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.8),
        None,
        &ring,
    );
    emissive.stroke(
        &Stroke::new(2.0 * z),
        Affine::IDENTITY,
        palette::with_alpha(palette::NEON_CYAN_OSC, 0.55),
        None,
        &ring,
    );

    let tick_len = 5.0 * z;
    let h_line = Line::new((c.x - tick_len, c.y), (c.x + tick_len, c.y));
    let v_line = Line::new((c.x, c.y - tick_len * 0.5), (c.x, c.y + tick_len * 0.5));
    base.stroke(
        &Stroke::new(1.5 * z),
        Affine::IDENTITY,
        palette::WHITE,
        None,
        &h_line,
    );
    base.stroke(
        &Stroke::new(1.5 * z),
        Affine::IDENTITY,
        palette::WHITE,
        None,
        &v_line,
    );
}

/// Computes the screen-space position of a [`FloatingTextSnapshot`], rising visually upward
/// (`-screen_y`) over its remaining lifetime rather than drifting down-left along `+world.y`.
pub fn floating_text_screen_pos(
    ft: &engine_core::world::FloatingTextSnapshot,
    viewport: Vec2,
    iso: Isometric2To1,
) -> Point {
    let anchor = iso.project_point(Vec3::new(ft.pos.x, ft.pos.y, 1.35), viewport);
    let age_frac = 1.0 - ft.alpha.clamp(0.0, 1.0) as f64;
    let rise_px = age_frac * 48.0 * iso.zoom as f64;
    Point::new(anchor.x, anchor.y - rise_px)
}

fn draw_floating_texts(
    base: &mut vello::Scene,
    emissive: &mut vello::Scene,
    snapshot: &RenderSnapshot,
    viewport: Vec2,
    iso: Isometric2To1,
) {
    if snapshot.floating_texts.is_empty() {
        return;
    }
    let z = iso.zoom as f64;
    let glyph_w = 8.5 * z;
    let glyph_h = 13.0 * z;
    let advance = 11.5 * z;

    for ft in &snapshot.floating_texts {
        let alpha = ft.alpha.clamp(0.0, 1.0);
        if alpha <= 0.01 || ft.text.is_empty() {
            continue;
        }
        let center = floating_text_screen_pos(ft, viewport, iso);
        let char_count = ft.text.chars().count();
        let total_w = (char_count as f64 * advance - (advance - glyph_w)).max(glyph_w);
        let start_x = center.x - total_w * 0.5;
        let top_y = center.y - glyph_h * 0.5;

        let mut text_path = BezPath::new();
        for (idx, ch) in ft.text.chars().enumerate() {
            let gx = start_x + idx as f64 * advance;
            append_vector_glyph(&mut text_path, ch.to_ascii_uppercase(), gx, top_y, glyph_w, glyph_h);
        }

        let col = palette::with_alpha(palette::rgba(ft.color), alpha);
        let outline_col = palette::with_alpha(palette::INK_PRIMARY, alpha * 0.95);
        base.stroke(
            &Stroke::new(3.8 * z)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
            Affine::IDENTITY,
            outline_col,
            None,
            &text_path,
        );
        base.stroke(
            &Stroke::new(1.9 * z)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
            Affine::IDENTITY,
            col,
            None,
            &text_path,
        );
        emissive.stroke(
            &Stroke::new(2.2 * z)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
            Affine::IDENTITY,
            palette::with_alpha(palette::rgba(ft.color), alpha * 0.7),
            None,
            &text_path,
        );
    }
}

pub(crate) fn append_vector_glyph(path: &mut BezPath, ch: char, x: f64, y: f64, w: f64, h: f64) {
    let mut seg = |x0: f64, y0: f64, x1: f64, y1: f64| {
        path.move_to(Point::new(x + x0 * w, y + y0 * h));
        path.line_to(Point::new(x + x1 * w, y + y1 * h));
    };
    match ch {
        '0' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
            seg(0.0, 1.0, 0.0, 0.0);
        }
        '1' => {
            seg(0.5, 0.0, 0.5, 1.0);
            seg(0.25, 0.2, 0.5, 0.0);
            seg(0.2, 1.0, 0.8, 1.0);
        }
        '2' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 0.5);
            seg(1.0, 0.5, 0.0, 0.5);
            seg(0.0, 0.5, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        '3' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(0.2, 0.5, 1.0, 0.5);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        '4' => {
            seg(0.0, 0.0, 0.0, 0.5);
            seg(0.0, 0.5, 1.0, 0.5);
            seg(1.0, 0.0, 1.0, 1.0);
        }
        '5' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 0.5);
            seg(0.0, 0.5, 1.0, 0.5);
            seg(1.0, 0.5, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
        }
        '6' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
            seg(1.0, 1.0, 1.0, 0.5);
            seg(1.0, 0.5, 0.0, 0.5);
        }
        '7' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 0.4, 1.0);
        }
        '8' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.0, 0.5, 1.0, 0.5);
        }
        '9' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(0.0, 0.0, 0.0, 0.5);
            seg(0.0, 0.5, 1.0, 0.5);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        'A' => {
            seg(0.0, 1.0, 0.5, 0.0);
            seg(0.5, 0.0, 1.0, 1.0);
            seg(0.2, 0.65, 0.8, 0.65);
        }
        'B' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 0.0, 0.85, 0.0);
            seg(0.85, 0.0, 0.85, 0.5);
            seg(0.0, 0.5, 1.0, 0.5);
            seg(1.0, 0.5, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
        }
        'C' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        'D' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 0.0, 0.75, 0.0);
            seg(0.75, 0.0, 1.0, 0.25);
            seg(1.0, 0.25, 1.0, 0.75);
            seg(1.0, 0.75, 0.75, 1.0);
            seg(0.75, 1.0, 0.0, 1.0);
        }
        'E' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 0.5, 0.8, 0.5);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        'F' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 0.5, 0.8, 0.5);
        }
        'G' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
            seg(1.0, 1.0, 1.0, 0.55);
            seg(1.0, 0.55, 0.55, 0.55);
        }
        'H' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(0.0, 0.5, 1.0, 0.5);
        }
        'I' => {
            seg(0.2, 0.0, 0.8, 0.0);
            seg(0.5, 0.0, 0.5, 1.0);
            seg(0.2, 1.0, 0.8, 1.0);
        }
        'K' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(1.0, 0.0, 0.0, 0.55);
            seg(0.2, 0.45, 1.0, 1.0);
        }
        'L' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        'M' => {
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.5, 0.55);
            seg(0.5, 0.55, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
        }
        'N' => {
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.0, 0.0, 1.0, 1.0);
            seg(1.0, 1.0, 1.0, 0.0);
        }
        'O' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
            seg(0.0, 1.0, 0.0, 0.0);
        }
        'P' => {
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 0.5);
            seg(1.0, 0.5, 0.0, 0.5);
        }
        'R' => {
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 0.5);
            seg(1.0, 0.5, 0.0, 0.5);
            seg(0.35, 0.5, 1.0, 1.0);
        }
        'S' => {
            seg(1.0, 0.0, 0.0, 0.0);
            seg(0.0, 0.0, 0.0, 0.5);
            seg(0.0, 0.5, 1.0, 0.5);
            seg(1.0, 0.5, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
        }
        'T' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(0.5, 0.0, 0.5, 1.0);
        }
        'U' => {
            seg(0.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
            seg(1.0, 1.0, 1.0, 0.0);
        }
        'V' => {
            seg(0.0, 0.0, 0.5, 1.0);
            seg(0.5, 1.0, 1.0, 0.0);
        }
        'W' => {
            seg(0.0, 0.0, 0.25, 1.0);
            seg(0.25, 1.0, 0.5, 0.45);
            seg(0.5, 0.45, 0.75, 1.0);
            seg(0.75, 1.0, 1.0, 0.0);
        }
        'X' => {
            seg(0.0, 0.0, 1.0, 1.0);
            seg(1.0, 0.0, 0.0, 1.0);
        }
        'Y' => {
            seg(0.0, 0.0, 0.5, 0.5);
            seg(1.0, 0.0, 0.5, 0.5);
            seg(0.5, 0.5, 0.5, 1.0);
        }
        'Z' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 0.0, 1.0);
            seg(0.0, 1.0, 1.0, 1.0);
        }
        '+' => {
            seg(0.5, 0.2, 0.5, 0.8);
            seg(0.15, 0.5, 0.85, 0.5);
        }
        '-' => seg(0.15, 0.5, 0.85, 0.5),
        '.' => seg(0.45, 0.9, 0.55, 1.0),
        '!' => {
            seg(0.5, 0.0, 0.5, 0.7);
            seg(0.5, 0.9, 0.5, 1.0);
        }
        '/' => seg(0.1, 1.0, 0.9, 0.0),
        ':' => {
            seg(0.5, 0.25, 0.5, 0.35);
            seg(0.5, 0.7, 0.5, 0.8);
        }
        '%' => {
            seg(0.1, 1.0, 0.9, 0.0);
            seg(0.1, 0.1, 0.25, 0.25);
            seg(0.75, 0.75, 0.9, 0.9);
        }
        '[' => {
            seg(0.7, 0.0, 0.3, 0.0);
            seg(0.3, 0.0, 0.3, 1.0);
            seg(0.3, 1.0, 0.7, 1.0);
        }
        ']' => {
            seg(0.3, 0.0, 0.7, 0.0);
            seg(0.7, 0.0, 0.7, 1.0);
            seg(0.7, 1.0, 0.3, 1.0);
        }
        'J' => {
            seg(0.75, 0.0, 0.75, 0.8);
            seg(0.75, 0.8, 0.5, 1.0);
            seg(0.5, 1.0, 0.15, 0.8);
        }
        'Q' => {
            seg(0.0, 0.0, 1.0, 0.0);
            seg(1.0, 0.0, 1.0, 1.0);
            seg(1.0, 1.0, 0.0, 1.0);
            seg(0.0, 1.0, 0.0, 0.0);
            seg(0.55, 0.55, 1.05, 1.05);
        }
        _ => {}
    }
}

/// Draws crisp stroked vector text centered at `center` using `append_vector_glyph`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_vector_text_centered(
    base: &mut vello::Scene,
    emissive: Option<&mut vello::Scene>,
    text: &str,
    center: Point,
    scale: f64,
    fill_col: Color,
    outline_col: Option<Color>,
    emissive_alpha: f32,
) {
    if text.is_empty() {
        return;
    }
    let glyph_w = 8.0 * scale;
    let glyph_h = 12.0 * scale;
    let advance = 10.8 * scale;
    let char_count = text.chars().count();
    let total_w = (char_count as f64 * advance - (advance - glyph_w)).max(glyph_w);
    let start_x = center.x - total_w * 0.5;
    let top_y = center.y - glyph_h * 0.5;

    let mut text_path = BezPath::new();
    for (idx, ch) in text.chars().enumerate() {
        let gx = start_x + idx as f64 * advance;
        append_vector_glyph(
            &mut text_path,
            ch.to_ascii_uppercase(),
            gx,
            top_y,
            glyph_w,
            glyph_h,
        );
    }

    if let Some(out) = outline_col {
        base.stroke(
            &Stroke::new(3.4 * scale)
                .with_caps(Cap::Round)
                .with_join(Join::Round),
            Affine::IDENTITY,
            out,
            None,
            &text_path,
        );
    }
    base.stroke(
        &Stroke::new(1.8 * scale)
            .with_caps(Cap::Round)
            .with_join(Join::Round),
        Affine::IDENTITY,
        fill_col,
        None,
        &text_path,
    );
    if let Some(emit) = emissive {
        if emissive_alpha > 0.01 {
            emit.stroke(
                &Stroke::new(2.2 * scale)
                    .with_caps(Cap::Round)
                    .with_join(Join::Round),
                Affine::IDENTITY,
                palette::with_alpha(fill_col, emissive_alpha),
                None,
                &text_path,
            );
        }
    }
}

fn build_iso_arc(center: Point, rx: f64, ry: f64, start_angle: f64, sweep: f64) -> BezPath {
    let mut path = BezPath::new();
    let steps = ((sweep.abs() / std::f64::consts::TAU) * 40.0)
        .ceil()
        .max(4.0) as usize;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let a = start_angle + sweep * t;
        let pt = Point::new(center.x + a.cos() * rx, center.y + a.sin() * ry);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path
}
