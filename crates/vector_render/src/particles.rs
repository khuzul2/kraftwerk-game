//! Pure procedural analytical vector VFX, Berlin rain & puddle ripples,
//! and directional camera shake (`kurbo` + `vello`, zero raster sprites).

use engine_core::world::{RenderSnapshot, VisualEvent};
use game_data::{Act1ZoneId, RainDensity};
use glam::{Vec2, Vec3};
use kurbo::{Affine, BezPath, Cap, Ellipse, Join, Line, Point, Stroke};
use vello::peniko::{Color, Fill};

use crate::projection::Isometric2To1;
use crate::scene_builder::palette;

const MAX_PARTICLES: usize = 256;
const MAX_RINGS: usize = 32;
const MAX_PUDDLE_SPLASHES: usize = 48;
const MAX_RAIN_DROPS: usize = 160;

/// User-facing visual effects settings passed from `GameSettings` / preview harness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderEffectsConfig {
    pub bloom_intensity: f32,
    pub screen_shake: f32,
    pub rain_density: RainDensity,
}

impl Default for RenderEffectsConfig {
    fn default() -> Self {
        Self {
            bloom_intensity: 1.0,
            screen_shake: 1.0,
            rain_density: RainDensity::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParticleShape {
    Shard,
    Spark,
}

#[derive(Debug, Clone, Copy)]
struct VectorParticle {
    pos: Vec2,
    z: f32,
    vel: Vec2,
    vz: f32,
    angle: f32,
    spin: f32,
    size: f32,
    shape: ParticleShape,
    color: [u8; 4],
    age: f32,
    lifetime: f32,
}

#[derive(Debug, Clone, Copy)]
struct ExpandingRing {
    pos: Option<Vec2>,
    max_radius: f32,
    color: [u8; 4],
    age: f32,
    lifetime: f32,
    is_beat_ring: bool,
}

#[derive(Debug, Clone, Copy)]
struct RainDrop {
    nx: f32,
    ny: f32,
    len: f32,
    speed: f32,
    alpha: f32,
    is_amber: bool,
}

#[derive(Debug, Clone, Copy)]
struct PuddleSplash {
    world_pos: Vec2,
    age: f32,
    lifetime: f32,
    max_r: f32,
    color: [u8; 4],
}

/// Bounded fixed-capacity procedural vector VFX state.
///
/// Consumes deterministic [`VisualEvent`]s from [`RenderSnapshot`] and steps
/// shatter particles, expanding EMP/Beat rings, Berlin rain, puddle ripples,
/// and directional camera shake purely visually.
#[derive(Debug, Clone)]
pub struct VisualEffectsState {
    particles: Vec<VectorParticle>,
    rings: Vec<ExpandingRing>,
    rain_drops: Vec<RainDrop>,
    puddle_ripples: Vec<PuddleSplash>,
    shake_intensity: f32,
    shake_dir: Vec2,
    shake_phase: f32,
    screen_shake_scale: f32,
    last_consumed_tick: Option<u64>,
    splash_accum: f32,
    rng_state: u64,
}

impl Default for VisualEffectsState {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualEffectsState {
    /// Initializes bounded VFX pools with deterministic PRNG state.
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_PARTICLES),
            rings: Vec::with_capacity(MAX_RINGS),
            rain_drops: Vec::with_capacity(MAX_RAIN_DROPS),
            puddle_ripples: Vec::with_capacity(MAX_PUDDLE_SPLASHES),
            shake_intensity: 0.0,
            shake_dir: Vec2::X,
            shake_phase: 0.0,
            screen_shake_scale: 1.0,
            last_consumed_tick: None,
            splash_accum: 0.0,
            rng_state: 0x4B52_4146_5457_524B, // "KRAFTWRK"
        }
    }

    /// Clears all active particles, rings, ripples, and shake state.
    pub fn reset(&mut self) {
        self.particles.clear();
        self.rings.clear();
        self.puddle_ripples.clear();
        self.shake_intensity = 0.0;
        self.shake_phase = 0.0;
        self.last_consumed_tick = None;
    }

    /// Consumes `snapshot.visual_events` (once per tick) and advances all VFX pools by `dt`.
    pub fn step(
        &mut self,
        snapshot: &RenderSnapshot,
        config: &RenderEffectsConfig,
        dt: f32,
    ) {
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            1.0 / 120.0
        };
        self.screen_shake_scale = if config.screen_shake.is_finite() {
            config.screen_shake.clamp(0.0, 2.0)
        } else {
            1.0
        };

        if self.last_consumed_tick != Some(snapshot.tick) {
            self.last_consumed_tick = Some(snapshot.tick);
            self.push_events(&snapshot.visual_events);
        }

        // Advance ballistic shatter particles
        for p in &mut self.particles {
            p.pos += p.vel * dt;
            p.z += p.vz * dt;
            p.vz -= 18.0 * dt;
            if p.z < 0.0 {
                p.z = 0.0;
                p.vz = (-p.vz * 0.38).min(4.0);
                p.vel *= 0.72;
            }
            p.angle += p.spin * dt;
            p.age += dt;
        }
        self.particles.retain(|p| p.age < p.lifetime);

        // Advance expanding EMP & Beat rings
        for r in &mut self.rings {
            r.age += dt;
        }
        self.rings.retain(|r| r.age < r.lifetime);

        // Decay directional camera shake
        self.shake_intensity *= (-12.5 * dt).exp();
        if self.shake_intensity < 0.004 {
            self.shake_intensity = 0.0;
        }
        self.shake_phase += dt * 76.0;

        // Maintain deterministic Berlin rain pool for current zone + density
        let target_drops = rain_count_for_zone(snapshot.zone, config.rain_density);
        if self.rain_drops.len() > target_drops {
            self.rain_drops.truncate(target_drops);
        }
        while self.rain_drops.len() < target_drops {
            let nx = self.next_f32();
            let ny = self.next_f32();
            let len = 0.7 + self.next_f32() * 0.75;
            let speed = 1.35 + self.next_f32() * 0.85;
            let alpha = 0.18 + self.next_f32() * 0.28;
            let is_amber = self.next_f32() < 0.22;
            self.rain_drops.push(RainDrop {
                nx,
                ny,
                len,
                speed,
                alpha,
                is_amber,
            });
        }
        for drop in &mut self.rain_drops {
            drop.nx -= drop.speed * 0.22 * dt;
            drop.ny += drop.speed * dt;
            if drop.ny > 1.05 {
                drop.ny -= 1.1;
            }
            if drop.nx < -0.05 {
                drop.nx += 1.1;
            }
        }

        // Outdoor wet puddle impact ripples
        if is_outdoor_rain_zone(snapshot.zone) {
            let splash_rate = match config.rain_density {
                RainDensity::Low => 10.0,
                RainDensity::Medium => 22.0,
                RainDensity::High => 40.0,
            };
            self.splash_accum += splash_rate * dt;
            while self.splash_accum >= 1.0 {
                self.splash_accum -= 1.0;
                let hx = (snapshot.arena_half_size.x - 0.6).max(2.0);
                let hy = (snapshot.arena_half_size.y - 0.6).max(2.0);
                let wx = (self.next_f32() * 2.0 - 1.0) * hx;
                let wy = (self.next_f32() * 2.0 - 1.0) * hy;
                let roll = self.next_f32();
                let color = if roll < 0.55 {
                    [0, 245, 212, 255]
                } else if roll < 0.82 {
                    [255, 158, 44, 255]
                } else {
                    [255, 42, 133, 255]
                };
                let max_r = 0.35 + self.next_f32() * 0.45;
                let splash_lifetime = 0.42 + self.next_f32() * 0.22;
                if self.puddle_ripples.len() >= MAX_PUDDLE_SPLASHES {
                    self.puddle_ripples.remove(0);
                }
                self.puddle_ripples.push(PuddleSplash {
                    world_pos: Vec2::new(wx, wy),
                    age: 0.0,
                    lifetime: splash_lifetime,
                    max_r,
                    color,
                });
            }
        }
        for ripple in &mut self.puddle_ripples {
            ripple.age += dt;
        }
        self.puddle_ripples.retain(|r| r.age < r.lifetime);
    }

    /// Injects a slice of [`VisualEvent`]s immediately into the bounded pools.
    pub fn push_events(&mut self, events: &[VisualEvent]) {
        for &ev in events {
            match ev {
                VisualEvent::CameraShake { intensity, dir } => {
                    let clean_i = if intensity.is_finite() {
                        intensity.max(0.0)
                    } else {
                        0.0
                    };
                    self.shake_intensity = (self.shake_intensity + clean_i).min(2.4);
                    if dir.length_squared() > 1e-4 && dir.is_finite() {
                        self.shake_dir = dir.normalize();
                    } else {
                        self.shake_dir = Vec2::new(0.86, 0.5).normalize();
                    }
                }
                VisualEvent::ParticleBurst {
                    pos,
                    color,
                    count,
                    speed,
                } => {
                    let n = (count as usize).min(40);
                    let base_speed = if speed.is_finite() {
                        speed.clamp(0.5, 22.0)
                    } else {
                        5.0
                    };
                    for i in 0..n {
                        if self.particles.len() >= MAX_PARTICLES {
                            self.particles.remove(0);
                        }
                        let ang = (i as f32 / n.max(1) as f32) * std::f32::consts::TAU
                            + (self.next_f32() - 0.5) * 0.65;
                        let spd = base_speed * (0.45 + self.next_f32() * 0.85);
                        let vz = 2.6 + self.next_f32() * 5.2;
                        let shape = if i % 3 == 0 {
                            ParticleShape::Spark
                        } else {
                            ParticleShape::Shard
                        };
                        let pz = 0.45 + self.next_f32() * 0.45;
                        let pangle = self.next_f32() * std::f32::consts::TAU;
                        let pspin = (self.next_f32() - 0.5) * 16.0;
                        let psize = 0.75 + self.next_f32() * 0.9;
                        let plifetime = 0.34 + self.next_f32() * 0.28;
                        self.particles.push(VectorParticle {
                            pos,
                            z: pz,
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                            vz,
                            angle: pangle,
                            spin: pspin,
                            size: psize,
                            shape,
                            color,
                            age: 0.0,
                            lifetime: plifetime,
                        });
                    }
                }
                VisualEvent::EmpRing { pos, radius, color } => {
                    if self.rings.len() >= MAX_RINGS {
                        self.rings.remove(0);
                    }
                    self.rings.push(ExpandingRing {
                        pos: Some(pos),
                        max_radius: radius.clamp(0.6, 16.0),
                        color,
                        age: 0.0,
                        lifetime: 0.46,
                        is_beat_ring: false,
                    });
                }
                VisualEvent::BeatRing { color, radius } => {
                    if self.rings.len() >= MAX_RINGS {
                        self.rings.remove(0);
                    }
                    self.rings.push(ExpandingRing {
                        pos: None,
                        max_radius: radius.clamp(0.5, 10.0),
                        color,
                        age: 0.0,
                        lifetime: 0.34,
                        is_beat_ring: true,
                    });
                }
            }
        }
    }

    /// Returns the active directional screen-space camera shake offset in pixels,
    /// scaled by [`RenderEffectsConfig::screen_shake`].
    #[inline]
    pub fn camera_shake_offset_px(&self) -> Vec2 {
        if self.shake_intensity < 0.004 || self.screen_shake_scale <= 0.001 {
            return Vec2::ZERO;
        }
        let mag = self.shake_intensity * self.screen_shake_scale * 13.5;
        let primary = self.shake_phase.sin() * mag;
        let perp_dir = Vec2::new(-self.shake_dir.y, self.shake_dir.x);
        let secondary = (self.shake_phase * 1.73).cos() * (mag * 0.28);
        self.shake_dir * primary + perp_dir * secondary
    }

    /// Current active shatter/spark particle count.
    #[inline]
    pub fn active_particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Current active expanding EMP/Beat ring count.
    #[inline]
    pub fn active_ring_count(&self) -> usize {
        self.rings.len()
    }

    /// Current active raindrop count.
    #[inline]
    pub fn active_rain_count(&self) -> usize {
        self.rain_drops.len()
    }

    /// Draws expanding ground puddle impact ripples on outdoor Berlin stages.
    pub fn draw_puddle_ripples(
        &self,
        base: &mut vello::Scene,
        emissive: &mut vello::Scene,
        zone: Act1ZoneId,
        viewport: Vec2,
        iso: Isometric2To1,
    ) {
        if !is_outdoor_rain_zone(zone) || self.puddle_ripples.is_empty() {
            return;
        }
        let scale = iso.effective_scale() as f64;
        let z = iso.zoom as f64;
        for splash in &self.puddle_ripples {
            let t = (splash.age / splash.lifetime).clamp(0.0, 1.0);
            let alpha = (1.0 - t) * 0.55;
            if alpha <= 0.02 {
                continue;
            }
            let c = iso.project_ground(splash.world_pos, viewport);
            let rx = (0.12 + splash.max_r * t) as f64 * scale;
            let ry = rx * 0.5;
            let ring = Ellipse::new(c, (rx, ry), 0.0);
            let col = palette::with_alpha(palette::rgba(splash.color), alpha);
            base.stroke(&Stroke::new(1.3 * z), Affine::IDENTITY, col, None, &ring);
            if t < 0.45 {
                emissive.stroke(
                    &Stroke::new(1.6 * z),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::rgba(splash.color), alpha * 0.55),
                    None,
                    &ring,
                );
            }
        }
    }

    /// Draws expanding EMP/Beat rings and sharp geometric shatter shards & sparks.
    pub fn draw_world_vfx(
        &self,
        base: &mut vello::Scene,
        emissive: &mut vello::Scene,
        player_pos: Vec2,
        viewport: Vec2,
        iso: Isometric2To1,
    ) {
        let scale = iso.effective_scale() as f64;
        let z = iso.zoom as f64;

        // 1. Expanding EMP & Beat rings
        for ring in &self.rings {
            let t = (ring.age / ring.lifetime).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t) * (1.0 - t);
            let alpha = (1.0 - t).powf(1.35);
            if alpha <= 0.01 {
                continue;
            }
            let world_c = ring.pos.unwrap_or(player_pos);
            let c = iso.project_ground(world_c, viewport);
            let rx = (0.35 + ring.max_radius * ease) as f64 * scale;
            let ry = rx * 0.5;
            let ell = Ellipse::new(c, (rx, ry), 0.0);
            let col = palette::rgba(ring.color);
            let w_outer = if ring.is_beat_ring {
                2.4 * z * (1.0 - t * 0.45) as f64
            } else {
                4.2 * z * (1.0 - t * 0.45) as f64
            };
            base.stroke(
                &Stroke::new(w_outer),
                Affine::IDENTITY,
                palette::with_alpha(col, alpha * 0.9),
                None,
                &ell,
            );
            emissive.stroke(
                &Stroke::new(w_outer + 2.0 * z),
                Affine::IDENTITY,
                palette::with_alpha(col, alpha * 0.85),
                None,
                &ell,
            );
            if !ring.is_beat_ring && t < 0.65 {
                let inner = Ellipse::new(c, (rx * 0.86, ry * 0.86), 0.0);
                base.stroke(
                    &Stroke::new(1.6 * z),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::WHITE, alpha * 0.85),
                    None,
                    &inner,
                );
            }
        }

        // 2. Sharp geometric shatter shards & spark streaks
        for p in &self.particles {
            let t = (p.age / p.lifetime).clamp(0.0, 1.0);
            let fade = (1.0 - t).clamp(0.0, 1.0);
            if fade <= 0.02 {
                continue;
            }
            let pt = iso.project_point(Vec3::new(p.pos.x, p.pos.y, p.z), viewport);
            let col = palette::with_alpha(palette::rgba(p.color), fade);
            let ink = palette::with_alpha(palette::INK_PRIMARY, fade * 0.95);

            match p.shape {
                ParticleShape::Shard => {
                    let s = p.size as f64 * (6.5 - t as f64 * 2.5) * z;
                    let ca = (p.angle as f64).cos();
                    let sa = (p.angle as f64).sin();
                    let rot = |lx: f64, ly: f64| -> Point {
                        Point::new(pt.x + lx * ca - ly * sa, pt.y + lx * sa + ly * ca)
                    };
                    let mut poly = BezPath::new();
                    poly.move_to(rot(s * 1.35, 0.0));
                    poly.line_to(rot(-s * 0.55, -s * 0.72));
                    poly.line_to(rot(-s * 0.95, 0.15));
                    poly.line_to(rot(-s * 0.25, s * 0.68));
                    poly.close_path();
                    base.fill(Fill::NonZero, Affine::IDENTITY, col, None, &poly);
                    base.stroke(
                        &Stroke::new(1.4 * z).with_join(Join::Miter),
                        Affine::IDENTITY,
                        ink,
                        None,
                        &poly,
                    );
                    emissive.fill(
                        Fill::NonZero,
                        Affine::IDENTITY,
                        palette::with_alpha(palette::rgba(p.color), fade * 0.75),
                        None,
                        &poly,
                    );
                }
                ParticleShape::Spark => {
                    let tail_world = p.pos - p.vel.normalize_or_zero() * (0.28 * p.size);
                    let tail_pt =
                        iso.project_point(Vec3::new(tail_world.x, tail_world.y, p.z), viewport);
                    let line = Line::new(tail_pt, pt);
                    let stroke = Stroke::new(2.0 * z).with_caps(Cap::Round);
                    base.stroke(&stroke, Affine::IDENTITY, palette::with_alpha(palette::WHITE, fade), None, &line);
                    emissive.stroke(
                        &Stroke::new(2.6 * z).with_caps(Cap::Round),
                        Affine::IDENTITY,
                        col,
                        None,
                        &line,
                    );
                }
            }
        }
    }

    /// Draws diagonal Berlin rain streaks across outdoor stages, subtle tunnel drips in U8,
    /// and window-clipped rain inside `NeukoellnWgStudio`.
    pub fn draw_rain(
        &self,
        base: &mut vello::Scene,
        emissive: &mut vello::Scene,
        zone: Act1ZoneId,
        viewport: Vec2,
        iso: Isometric2To1,
    ) {
        if self.rain_drops.is_empty() || zone == Act1ZoneId::Act1Victory {
            return;
        }
        let w = viewport.x as f64;
        let h = viewport.y as f64;
        let z = iso.zoom as f64;

        if zone == Act1ZoneId::NeukoellnWgStudio {
            // Clip subtle diagonal rain inside the tall Altbau studio window polygon
            let scale = iso.effective_scale() as f64;
            let center_pt = iso.project_ground(Vec2::ZERO, viewport);
            let room_scale = (35.0 * scale) / 740.0;
            let win_xform = Affine::translate((center_pt.x, center_pt.y - 90.0 * room_scale))
                * Affine::scale(room_scale);
            let mut win_clip = BezPath::new();
            win_clip.move_to(win_xform * Point::new(-295.0, -58.0));
            win_clip.line_to(win_xform * Point::new(-195.0, -108.0));
            win_clip.line_to(win_xform * Point::new(-195.0, 8.0));
            win_clip.line_to(win_xform * Point::new(-295.0, 58.0));
            win_clip.close_path();

            let bbox = kurbo::Shape::bounding_box(&win_clip);
            base.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &win_clip);
            for drop in &self.rain_drops {
                let x0 = bbox.x0 + drop.nx as f64 * bbox.width();
                let y0 = bbox.y0 + drop.ny as f64 * bbox.height();
                let dx = -5.5 * drop.len as f64 * z;
                let dy = 24.0 * drop.len as f64 * z;
                let line = Line::new((x0, y0), (x0 + dx, y0 + dy));
                base.stroke(
                    &Stroke::new(1.1 * z).with_caps(Cap::Round),
                    Affine::IDENTITY,
                    Color::from_rgba8(140, 225, 240, (drop.alpha * 220.0) as u8),
                    None,
                    &line,
                );
            }
            base.pop_layer();
            return;
        }

        let is_tunnel = zone == Act1ZoneId::Stage5UBahnTunnel;
        for drop in &self.rain_drops {
            let x0 = drop.nx as f64 * w;
            let y0 = drop.ny as f64 * h;
            let (dx, dy) = if is_tunnel {
                (-2.0 * drop.len as f64 * z, 28.0 * drop.len as f64 * z)
            } else {
                (-10.5 * drop.len as f64 * z, 46.0 * drop.len as f64 * z)
            };
            let line = Line::new((x0, y0), (x0 + dx, y0 + dy));
            let col = if drop.is_amber {
                palette::with_alpha(palette::SODIUM_AMBER, drop.alpha * 0.52)
            } else {
                palette::with_alpha(Color::from_rgba8(168, 232, 248, 255), drop.alpha * 0.65)
            };
            base.stroke(
                &Stroke::new(1.25 * z).with_caps(Cap::Round),
                Affine::IDENTITY,
                col,
                None,
                &line,
            );
            if drop.alpha > 0.36 && !is_tunnel {
                emissive.stroke(
                    &Stroke::new(1.35 * z).with_caps(Cap::Round),
                    Affine::IDENTITY,
                    palette::with_alpha(
                        if drop.is_amber {
                            palette::SODIUM_AMBER
                        } else {
                            palette::NEON_CYAN_OSC
                        },
                        drop.alpha * 0.28,
                    ),
                    None,
                    &line,
                );
            }
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut z = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.rng_state = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

fn is_outdoor_rain_zone(zone: Act1ZoneId) -> bool {
    !matches!(
        zone,
        Act1ZoneId::NeukoellnWgStudio | Act1ZoneId::Stage5UBahnTunnel | Act1ZoneId::Act1Victory
    )
}

fn rain_count_for_zone(zone: Act1ZoneId, density: RainDensity) -> usize {
    let base = match density {
        RainDensity::Low => 40,
        RainDensity::Medium => 90,
        RainDensity::High => 160,
    };
    match zone {
        Act1ZoneId::NeukoellnWgStudio => (base / 4).max(10),
        Act1ZoneId::Stage5UBahnTunnel => (base / 3).max(12),
        Act1ZoneId::Act1Victory => 0,
        _ => base,
    }
}
