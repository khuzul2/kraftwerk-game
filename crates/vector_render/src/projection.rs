//! 2:1 isometric / 30° axonometric projection and 64-bit radix depth sorting keys.

use game_data::WorldRect;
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

/// 2.5D side-scrolling orthographic + multi-plane parallax projection.
///
/// Axes:
/// - `+X` right, `+Y` up in world meters.
/// - `z == 0.0` is pure orthographic (`58.0 px/m` at 1080p, scaled cleanly by `viewport.y / 1080.0 * zoom`).
/// - `z > 0.0` recedes into parallax background; `z < 0.0` moves into foreground framing girders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideScroll25D {
    pub camera_world: Vec2,
    pub pixels_per_unit: f32,
    pub zoom: f32,
}

impl Default for SideScroll25D {
    fn default() -> Self {
        Self {
            camera_world: Vec2::ZERO,
            pixels_per_unit: 58.0,
            zoom: 1.0,
        }
    }
}

impl SideScroll25D {
    /// Constructs a `SideScroll25D` projection with explicit camera, zoom, and 1080p scale.
    pub fn new(camera_world: Vec2, zoom: f32, pixels_per_unit: f32) -> Self {
        Self {
            camera_world,
            pixels_per_unit: pixels_per_unit.max(1.0),
            zoom: zoom.clamp(0.25, 4.0),
        }
    }

    /// Constructs a `SideScroll25D` projection with the canonical `58.0` 1080p baseline scale.
    pub fn for_viewport(camera_world: Vec2, zoom: f32) -> Self {
        Self::new(camera_world, zoom, 58.0)
    }

    /// Effective pixels-per-meter scale on the `z = 0` playable plane for `viewport`.
    #[inline]
    pub fn effective_scale(&self, viewport: Vec2) -> f32 {
        let vp_scale = (viewport.y.max(1.0) / 1080.0).clamp(0.35, 4.0);
        (self.pixels_per_unit * vp_scale * self.zoom).max(1e-4)
    }

    /// Monotonic depth parallax multiplier (`1.0` at `z = 0`, `< 1.0` behind, `> 1.0` in front).
    #[inline]
    pub fn parallax_factor(&self, z: f32) -> f32 {
        if !z.is_finite() {
            return 1.0;
        }
        if z >= 0.0 {
            1.0 / (1.0 + z * 0.65)
        } else {
            1.0 + (-z) * 0.45
        }
    }

    /// Oblique 2.5D top/side depth bevel offset in screen pixels for brutalist concrete slabs
    /// without distorting front `z = 0` collision edges.
    #[inline]
    pub fn bevel_offset(&self, depth_z: f32, viewport: Vec2) -> Vec2 {
        let d = if depth_z.is_finite() {
            depth_z.max(0.0)
        } else {
            0.0
        };
        let s = self.effective_scale(viewport) * d;
        Vec2::new(s * 0.36, -s * 0.24)
    }

    /// Projects a coordinate on the `z = 0` playable plane to a `kurbo::Point`.
    #[inline]
    pub fn project_ground(&self, world_xy: Vec2, viewport: Vec2) -> Point {
        let p = self.project(Vec3::new(world_xy.x, world_xy.y, 0.0), viewport);
        Point::new(p.x as f64, p.y as f64)
    }

    /// Projects a 3D world coordinate `(x, y, z)` to a `kurbo::Point`.
    #[inline]
    pub fn project_point(&self, world_pos: Vec3, viewport: Vec2) -> Point {
        let p = self.project(world_pos, viewport);
        Point::new(p.x as f64, p.y as f64)
    }

    /// Exact algebraic inverse of `project` on the `z = 0` playable plane.
    #[inline]
    pub fn screen_to_world_plane(&self, screen_pos: Vec2, viewport: Vec2) -> Vec2 {
        let scale = self.effective_scale(viewport);
        let dx = (screen_pos.x - viewport.x * 0.5) / scale;
        let dy = -(screen_pos.y - viewport.y * 0.5) / scale;
        Vec2::new(self.camera_world.x + dx, self.camera_world.y + dy)
    }
}

impl Projection25D for SideScroll25D {
    #[inline]
    fn project(&self, world_pos: Vec3, viewport: Vec2) -> Vec3 {
        let scale = self.effective_scale(viewport);
        let pf = self.parallax_factor(world_pos.z);
        let dx = world_pos.x - self.camera_world.x;
        let dy = world_pos.y - self.camera_world.y;
        let cx = viewport.x * 0.5;
        let cy = viewport.y * 0.5;
        let screen_x = cx + dx * scale * pf;
        let screen_y = cy - dy * scale * pf;
        Vec3::new(screen_x, screen_y, -world_pos.z)
    }

    #[inline]
    fn stroke_scale(&self, z: f32) -> f32 {
        if z <= 0.0 || !z.is_finite() {
            1.0
        } else {
            (1.0 / (1.0 + z * 0.25)).max(0.32)
        }
    }
}

/// Stateful smooth *Gris*-inspired 2.5D side-scrolling camera with velocity look-ahead,
/// platform-snap vertical anchor (eliminating micro-hop jitter), vista zoom pull, and bounds clamping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideScrollCamera {
    pub pos: Vec2,
    pub zoom: f32,
    pub anchor_y: f32,
    pub look_ahead_x: f32,
}

impl Default for SideScrollCamera {
    fn default() -> Self {
        Self::new(Vec2::ZERO)
    }
}

impl SideScrollCamera {
    /// Initializes the side-scroll camera centered slightly above `initial_pos`.
    pub fn new(initial_pos: Vec2) -> Self {
        let anchor_y = initial_pos.y + 1.8;
        Self {
            pos: Vec2::new(initial_pos.x + 2.0, anchor_y),
            zoom: 1.0,
            anchor_y,
            look_ahead_x: 2.0,
        }
    }

    /// Advances camera smoothing, look-ahead, platform-snap anchor, vista zoom, and bounds clamping.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        player_pos: Vec2,
        player_vel: Vec2,
        facing_sign: f32,
        grounded: bool,
        vista_zoom_target: f32,
        bounds: Option<WorldRect>,
        dt: f32,
    ) {
        let safe_dt = if dt.is_finite() && dt > 0.0 {
            dt.min(0.1)
        } else {
            1.0 / 120.0
        };
        let face = if facing_sign >= 0.0 { 1.0 } else { -1.0 };

        // Horizontal velocity + facing look-ahead
        let target_look = face * 2.0 + (player_vel.x * 0.16).clamp(-1.6, 1.6);
        let look_alpha = 1.0 - (-safe_dt * 4.5).exp();
        self.look_ahead_x += (target_look - self.look_ahead_x) * look_alpha;

        // Vertical platform-snap anchor: locks during small hops, tracks climbs & deep drops
        let desired_anchor_y = player_pos.y + 1.8;
        let vert_delta = desired_anchor_y - self.anchor_y;
        if grounded || vert_delta > 2.6 || vert_delta < -1.8 {
            let rate = if grounded { 8.5 } else { 6.0 };
            let y_alpha = 1.0 - (-safe_dt * rate).exp();
            self.anchor_y += vert_delta * y_alpha;
        }

        let target_pos = Vec2::new(player_pos.x + self.look_ahead_x, self.anchor_y);
        let pos_alpha = 1.0 - (-safe_dt * 7.5).exp();
        self.pos += (target_pos - self.pos) * pos_alpha;

        // Smooth vista zoom lerp (1.0x <-> 0.62x)
        let target_zoom = if vista_zoom_target.is_finite() {
            vista_zoom_target.clamp(0.45, 1.6)
        } else {
            1.0
        };
        let zoom_alpha = 1.0 - (-safe_dt * 2.8).exp();
        self.zoom += (target_zoom - self.zoom) * zoom_alpha;

        if let Some(b) = bounds {
            let min_x = b.min[0].min(b.max[0]);
            let max_x = b.min[0].max(b.max[0]);
            let min_y = b.min[1].min(b.max[1]);
            let max_y = b.min[1].max(b.max[1]);
            self.pos.x = self.pos.x.clamp(min_x, max_x);
            self.pos.y = self.pos.y.clamp(min_y, max_y);
        }
    }

    /// Builds a [`SideScroll25D`] projection from the current smooth camera state.
    #[inline]
    pub fn projection(&self, _viewport: Vec2) -> SideScroll25D {
        SideScroll25D::for_viewport(self.pos, self.zoom)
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
