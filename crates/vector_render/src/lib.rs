//! KRAFTWERK 2:1 isometric GPU analytical vector renderer (`vello` + `wgpu` + emissive bloom).

pub mod bloom;
pub mod gpu_renderer;
pub mod particles;
pub mod projection;
pub mod scene_builder;
pub mod svg_assets;
pub mod waveform;

pub use gpu_renderer::{HeadlessGpu, RenderError, VectorGpuRenderer};
pub use particles::{RenderEffectsConfig, VisualEffectsState};
pub use projection::{DepthSortKey, Isometric2To1, Projection25D, RenderLayer};
pub use scene_builder::{
    palette, preview_snapshot_from_level, studio_aware_camera, SceneComposer, StaticEnvCache,
};
pub use svg_assets::{SvgAsset, SvgLibrary, SvgLoadError};
pub use waveform::{
    construct_iso_ring, construct_slide_ribbon, construct_static_glitch_slices,
    construct_waveform_slash,
};

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};
    use kurbo::Point;

    #[test]
    fn isometric_projection_and_ground_inverse_roundtrip() {
        let viewport = Vec2::new(1920.0, 1080.0);
        let iso = Isometric2To1::new(Vec2::new(2.5, -1.75), 1.25, 44.0);

        let test_points = [
            Vec2::ZERO,
            Vec2::new(5.2, -3.4),
            Vec2::new(-8.75, 6.1),
            Vec2::new(12.5, 8.5),
            Vec2::new(-10.0, -7.5),
        ];

        for world_xy in test_points {
            let projected = iso.project(Vec3::new(world_xy.x, world_xy.y, 0.0), viewport);
            assert!(projected.is_finite());

            let recovered =
                iso.screen_to_world_ground(Vec2::new(projected.x, projected.y), viewport);
            assert!(
                (recovered - world_xy).length() < 1e-4,
                "Round-trip mismatch: world={world_xy:?} -> screen={projected:?} -> recovered={recovered:?}"
            );
        }

        // Verify 2:1 isometric ratio: unit step along +X moves dx=+1, dy=+0.5 in normalized scale
        let p0 = iso.project(Vec3::ZERO, viewport);
        let px = iso.project(Vec3::X, viewport);
        let py = iso.project(Vec3::Y, viewport);
        let pz = iso.project(Vec3::Z, viewport);
        assert!(((px.x - p0.x) / (px.y - p0.y) - 2.0).abs() < 1e-4);
        assert!(((py.x - p0.x) / (py.y - p0.y) + 2.0).abs() < 1e-4);
        assert!(pz.y < p0.y && (pz.x - p0.x).abs() < 1e-5);
    }

    #[test]
    fn depth_sort_key_orders_layers_y_depth_and_suborder() {
        let k_sky = DepthSortKey::new(RenderLayer::Skyline, 100.0, 999);
        let k_ground = DepthSortKey::new(RenderLayer::Ground, -50.0, 0);
        let k_back_actor = DepthSortKey::new(RenderLayer::WorldY, -12.5, 200);
        let k_mid_actor_a = DepthSortKey::new(RenderLayer::WorldY, 0.0, 10);
        let k_mid_actor_b = DepthSortKey::new(RenderLayer::WorldY, 0.0, 20);
        let k_front_actor = DepthSortKey::new(RenderLayer::WorldY, 8.75, 1);
        let k_vfx = DepthSortKey::new(RenderLayer::ForegroundVfx, -100.0, 0);

        assert!(k_sky < k_ground);
        assert!(k_ground < k_back_actor);
        assert!(k_back_actor < k_mid_actor_a);
        assert!(k_mid_actor_a < k_mid_actor_b);
        assert!(k_mid_actor_b < k_front_actor);
        assert!(k_front_actor < k_vfx);
    }

    #[test]
    fn svg_library_loads_all_embedded_svgs_cleanly() {
        let lib = SvgLibrary::new().expect("All 24 embedded SVGs must parse and encode cleanly");
        let assets = lib.all_assets();
        assert_eq!(assets.len(), 24);
        for asset in assets {
            assert!(asset.size.width > 0.0 && asset.size.height > 0.0);
            assert!(
                !asset.scene.encoding().is_empty(),
                "SVG '{}' encoded empty scene",
                asset.name
            );
        }
    }

    #[test]
    fn waveform_slash_is_finite_and_anchored_at_endpoints() {
        let origin = Point::new(100.0, 220.0);
        let target = Point::new(420.0, 140.0);
        let samples: Vec<f32> = (0..64)
            .map(|i| ((i as f32 / 64.0) * std::f32::consts::TAU * 3.0).sin())
            .collect();

        let path = construct_waveform_slash(origin, target, &samples, 32.0);
        let elements = path.elements();
        assert_eq!(elements.len(), 64);

        for el in elements {
            match el {
                kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) => {
                    assert!(p.x.is_finite() && p.y.is_finite());
                }
                _ => {}
            }
        }

        if let kurbo::PathEl::MoveTo(p0) = elements[0] {
            assert!((p0 - origin).hypot() < 1e-6);
        } else {
            panic!("Expected MoveTo at start");
        }
        if let kurbo::PathEl::LineTo(p_end) = elements[elements.len() - 1] {
            assert!((p_end - target).hypot() < 1e-6);
        } else {
            panic!("Expected LineTo at end");
        }
    }

    #[test]
    fn particles_consume_visual_events_and_scale_camera_shake() {
        use engine_core::world::{GameWorld, VisualEvent};
        use game_data::{Act1ZoneId, RainDensity};

        let world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
        let mut snap = world.snapshot();
        snap.tick = 10;
        snap.visual_events = vec![
            VisualEvent::CameraShake {
                intensity: 1.0,
                dir: Vec2::new(1.0, 0.0),
            },
            VisualEvent::ParticleBurst {
                pos: Vec2::new(1.0, -1.0),
                color: [0, 245, 212, 255],
                count: 16,
                speed: 6.0,
            },
            VisualEvent::EmpRing {
                pos: Vec2::ZERO,
                radius: 4.0,
                color: [0, 245, 212, 255],
            },
            VisualEvent::BeatRing {
                color: [255, 42, 133, 255],
                radius: 2.5,
            },
        ];

        let mut vfx = VisualEffectsState::new();
        let cfg = RenderEffectsConfig {
            bloom_intensity: 1.0,
            screen_shake: 1.0,
            rain_density: RainDensity::High,
        };
        vfx.step(&snap, &cfg, 1.0 / 120.0);
        assert_eq!(vfx.active_particle_count(), 16);
        assert_eq!(vfx.active_ring_count(), 2);
        assert!(vfx.active_rain_count() >= 120);
        let shake_1x = vfx.camera_shake_offset_px();
        assert!(shake_1x.length() > 0.0);

        // Zero screen_shake setting silences camera shake offset
        let cfg_zero = RenderEffectsConfig {
            bloom_intensity: 1.0,
            screen_shake: 0.0,
            rain_density: RainDensity::Low,
        };
        snap.tick = 11;
        snap.visual_events.clear();
        vfx.step(&snap, &cfg_zero, 1.0 / 120.0);
        assert_eq!(vfx.camera_shake_offset_px(), Vec2::ZERO);
        assert!(vfx.active_rain_count() <= 40);
    }

    #[test]
    fn scene_composer_renders_all_act1_zones_and_palettes_without_panic() {
        use anim_rig::AoiRigState;
        use engine_core::world::GameWorld;
        use game_data::{Act1ZoneId, AoiAnimState, AoiPaletteId};
        use synth_dsp::telemetry::AudioTelemetry;

        let svg = SvgLibrary::new().expect("SVGs load");
        let mut composer = SceneComposer::new();
        let telemetry = AudioTelemetry::default();
        let vp = Vec2::new(1280.0, 720.0);

        let zones = [
            Act1ZoneId::NeukoellnWgStudio,
            Act1ZoneId::Stage1SpaetiRain,
            Act1ZoneId::Stage2BackAlley,
            Act1ZoneId::Stage3AltbauHinterhof,
            Act1ZoneId::Stage4BoilerMidBoss,
            Act1ZoneId::Stage5UBahnTunnel,
            Act1ZoneId::Stage6RelayPerimeter,
            Act1ZoneId::Stage7SwitchyardGauntlet,
            Act1ZoneId::Stage8SubstationBoss,
            Act1ZoneId::BSideKottiUnderground,
            Act1ZoneId::Act1Victory,
        ];

        for (i, zone) in zones.iter().enumerate() {
            let world = GameWorld::with_zone(*zone);
            let mut snap = world.snapshot();
            snap.player.palette = AoiPaletteId::ALL[i % AoiPaletteId::ALL.len()];
            let pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, i % 4, 8);
            composer.update_effects(&snap, RenderEffectsConfig::default(), 1.0 / 120.0);
            let (base, emit) = composer.compose(&snap, &pose, &telemetry, vp, &svg);
            assert!(!base.encoding().is_empty(), "empty base scene for {zone:?}");
            let _ = emit;
        }
    }

    #[test]
    fn compose_level_preview_renders_all_biomes_without_panic() {
        use game_data::{BiomeKind, EnemyCatalog, LevelRegistry};

        let svg = SvgLibrary::new().expect("SVGs load");
        let mut composer = SceneComposer::new();
        let vp = Vec2::new(1280.0, 720.0);
        let iso = Isometric2To1::for_viewport(Vec2::ZERO, vp);
        let reg = LevelRegistry::load_from_disk_or_embedded();
        let base_level = reg.levels[0].1.clone();
        let catalog = EnemyCatalog::default();

        for biome in BiomeKind::ALL {
            let mut lvl = base_level.clone();
            lvl.biome = biome;
            let (base, _emit) =
                composer.compose_level_preview(&lvl, &catalog, None, vp, iso, &svg);
            assert!(
                !base.encoding().is_empty(),
                "empty preview base scene for {biome:?}"
            );
        }
    }
}
