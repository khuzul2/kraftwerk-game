//! 2:1 isometric / 30° axonometric projection and 64-bit radix depth sorting keys.

use glam::{Vec2, Vec3};
use kurbo::Point;

/// Unified 2.5D projection interface for KRAFTWERK's 2:1 isometric world and parallax layers.
pub trait Projection25D {
    /// Projects a 3D world coordinate (`x, y` ground plane, `z` height) into
    /// 2D screen coordinates (`x, y`) and scalar sort depth (`z`).
    fn project(&self, world_pos: Vec3, viewport: Vec2) -> Vec3;

    /// Returns stroke scale factor for depth attenuation (`constant` on playable plane,
    /// attenuated on far parallax layers).
    fn stroke_scale(&self, depth_layer: f32) -> f32;
}

/// Canonical 2:1 Isometric / 30° Axonometric camera projection (ADR-003).
///
/// Axes:
/// - `screen_x = cx + (dx - dy) * scale`
/// - `screen_y = cy + (dx + dy) * 0.5 * scale - z * scale`
/// - `+X` runs down-right, `+Y` runs down-left, `+Z` rises straight up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Isometric2To1 {
    pub camera_world: Vec2,
    pub zoom: f32,
    pub pixels_per_unit: f32,
}

impl Default for Isometric2To1 {
    fn default() -> Self {
        Self {
            camera_world: Vec2::ZERO,
            zoom: 1.0,
            pixels_per_unit: 44.0,
        }
    }
}

impl Isometric2To1 {
    /// Constructs a 2:1 isometric camera with explicit zoom and world-to-pixel scale.
    pub fn new(camera_world: Vec2, zoom: f32, pixels_per_unit: f32) -> Self {
        Self {
            camera_world,
            zoom: zoom.max(0.1),
            pixels_per_unit: pixels_per_unit.max(1.0),
        }
    }

    /// Constructs a viewport-normalized 2:1 isometric camera anchored around `camera_world`
    /// (`zoom = 1.0` at 1080p, `2.0` at 4K).
    pub fn for_viewport(camera_world: Vec2, viewport: Vec2) -> Self {
        let zoom = (viewport.y / 1080.0).clamp(0.45, 4.0);
        Self {
            camera_world,
            zoom,
            pixels_per_unit: 44.0,
        }
    }

    /// Combined world-to-screen scale (`pixels_per_unit * zoom`).
    #[inline]
    pub fn effective_scale(&self) -> f32 {
        (self.pixels_per_unit * self.zoom).max(1e-4)
    }

    /// Convenience helper projecting a ground-plane (`z = 0`) world coordinate to a `kurbo::Point`.
    #[inline]
    pub fn project_ground(&self, world_xy: Vec2, viewport: Vec2) -> Point {
        let p = self.project(Vec3::new(world_xy.x, world_xy.y, 0.0), viewport);
        Point::new(p.x as f64, p.y as f64)
    }

    /// Convenience helper projecting a 3D world coordinate to a `kurbo::Point`.
    #[inline]
    pub fn project_point(&self, world_pos: Vec3, viewport: Vec2) -> Point {
        let p = self.project(world_pos, viewport);
        Point::new(p.x as f64, p.y as f64)
    }

    /// Exact algebraic inverse of `project` on the `z = 0` ground plane for mouse aiming.
    #[inline]
    pub fn screen_to_world_ground(&self, screen_pos: Vec2, viewport: Vec2) -> Vec2 {
        let scale = self.effective_scale();
        let sx = (screen_pos.x - viewport.x * 0.5) / scale;
        let sy = (screen_pos.y - viewport.y * 0.5) / (0.5 * scale);
        let dx = 0.5 * (sx + sy);
        let dy = 0.5 * (sy - sx);
        Vec2::new(self.camera_world.x + dx, self.camera_world.y + dy)
    }
}

impl Projection25D for Isometric2To1 {
    #[inline]
    fn project(&self, world_pos: Vec3, viewport: Vec2) -> Vec3 {
        let scale = self.effective_scale();
        let dx = world_pos.x - self.camera_world.x;
        let dy = world_pos.y - self.camera_world.y;
        let cx = viewport.x * 0.5;
        let cy = viewport.y * 0.5;
        let screen_x = cx + (dx - dy) * scale;
        let screen_y = cy + (dx + dy) * 0.5 * scale - world_pos.z * scale;
        let sort_depth = world_pos.x + world_pos.y;
        Vec3::new(screen_x, screen_y, sort_depth)
    }

    #[inline]
    fn stroke_scale(&self, depth_layer: f32) -> f32 {
        if depth_layer <= 0.0 || !depth_layer.is_finite() {
            self.zoom
        } else {
            (self.zoom / (1.0 + depth_layer * 0.35)).max(0.28 * self.zoom)
        }
    }
}

/// Coarse rendering layer embedded into the top 8 bits of [`DepthSortKey`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RenderLayer {
    Skyline = 0,
    Ground = 1,
    GroundShockwave = 2,
    Shadow = 3,
    WorldY = 4,
    ForegroundVfx = 5,
    DiegeticHud = 6,
}

/// Deterministic 64-bit painter's-order sort key:
/// `RenderLayer (8b) | DepthQuantizedY (32b) | SubOrderInLayer (24b)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DepthSortKey(pub u64);

impl DepthSortKey {
    /// Builds a 64-bit depth sort key from layer, world isometric depth (`x + y`), and tie-breaker.
    #[inline]
    pub fn new(layer: RenderLayer, depth_y: f32, sub_order: u32) -> Self {
        let q_depth = quantize_depth(depth_y) as u64;
        let packed =
            ((layer as u64) << 56) | (q_depth << 24) | ((sub_order as u64) & 0x00FF_FFFF);
        Self(packed)
    }

    /// Extracts the [`RenderLayer`] tag.
    #[inline]
    pub fn layer(self) -> u8 {
        (self.0 >> 56) as u8
    }

    /// Extracts the quantized 32-bit depth value.
    #[inline]
    pub fn quantized_depth(self) -> u32 {
        ((self.0 >> 24) & 0xFFFF_FFFF) as u32
    }

    /// Extracts the 24-bit deterministic sub-order tie-breaker.
    #[inline]
    pub fn sub_order(self) -> u32 {
        (self.0 & 0x00FF_FFFF) as u32
    }
}

/// Order-preserving IEEE-754 float-to-`u32` quantization for radix sorting.
#[inline]
fn quantize_depth(depth: f32) -> u32 {
    let clean = if depth.is_finite() {
        if depth == 0.0 {
            0.0
        } else {
            depth
        }
    } else if depth.is_nan() {
        0.0
    } else if depth.is_sign_negative() {
        f32::MIN
    } else {
        f32::MAX
    };
    let bits = clean.to_bits();
    if (bits & 0x8000_0000) != 0 {
        !bits
    } else {
        bits ^ 0x8000_0000
    }
}
