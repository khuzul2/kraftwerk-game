//! KRAFTWERK 2:1 isometric GPU analytical vector renderer (`vello` + `wgpu` + emissive bloom).

pub mod bloom;
pub mod gpu_renderer;
pub mod projection;
pub mod scene_builder;
pub mod svg_assets;
pub mod waveform;

pub use gpu_renderer::{HeadlessGpu, RenderError, VectorGpuRenderer};
pub use projection::{DepthSortKey, Isometric2To1, Projection25D, RenderLayer};
pub use scene_builder::{palette, SceneComposer, StaticEnvCache};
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
        let lib = SvgLibrary::new().expect("All 14 embedded SVGs must parse and encode cleanly");
        for asset in lib.all_assets() {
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
}
