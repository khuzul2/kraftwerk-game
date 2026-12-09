//! Pre-allocated deterministic Verlet spring-damper chains for secondary motion.
//!
//! Drives Aoi's 3 asymmetrical hair strands, oversized MA-1 rear jacket hem,
//! 2 looped hip synth patch cables, and monitor headphone cord without any
//! heap allocations during simulation ticks.

use glam::Vec2;
use kurbo::{BezPath, Point};

/// Multi-segment Verlet chain with pre-allocated node buffers.
#[derive(Debug, Clone, PartialEq)]
pub struct VerletChain {
    /// Current node positions in rig space (`nodes[0]` is the pinned root).
    pub nodes: Vec<Vec2>,
    /// Previous tick node positions used for implicit Verlet velocity.
    pub prev_nodes: Vec<Vec2>,
    /// Rest length between consecutive nodes.
    pub seg_len: f32,
    /// Velocity retention per tick (`0.0..=1.0`, e.g. `0.90`).
    pub damping: f32,
    /// Constant gravitational acceleration in rig space (`+Y` downward).
    pub gravity: Vec2,
    /// Multiplier applied to external wind/velocity inertia acceleration.
    pub wind_sensitivity: f32,
    /// Previous step `dt` used for frame-rate-independent Verlet velocity scaling.
    pub prev_dt: f32,
}

impl VerletChain {
    /// Creates a pre-allocated chain of `node_count` nodes starting at `anchor`
    /// extending along `initial_dir`.
    pub fn new(
        anchor: Vec2,
        node_count: usize,
        seg_len: f32,
        initial_dir: Vec2,
        damping: f32,
        gravity: Vec2,
        wind_sensitivity: f32,
    ) -> Self {
        let count = node_count.max(2);
        let safe_len = seg_len.max(0.5);
        let dir = if initial_dir.length_squared() > 1e-6 {
            initial_dir.normalize()
        } else {
            Vec2::Y
        };

        let mut nodes = Vec::with_capacity(count);
        for i in 0..count {
            nodes.push(anchor + dir * (safe_len * i as f32));
        }
        let prev_nodes = nodes.clone();

        Self {
            nodes,
            prev_nodes,
            seg_len: safe_len,
            damping: damping.clamp(0.0, 0.995),
            gravity,
            wind_sensitivity,
            prev_dt: 1.0 / 120.0,
        }
    }

    /// Resets all nodes cleanly along `dir` from `anchor` with zero velocity.
    pub fn reset(&mut self, anchor: Vec2, dir: Vec2) {
        let safe_dir = if dir.length_squared() > 1e-6 {
            dir.normalize()
        } else {
            Vec2::Y
        };
        for i in 0..self.nodes.len() {
            let p = anchor + safe_dir * (self.seg_len * i as f32);
            self.nodes[i] = p;
            self.prev_nodes[i] = p;
        }
        self.prev_dt = 1.0 / 120.0;
    }

    /// Advances the Verlet integrator by `dt` seconds with `anchor` pinned at index `0`
    /// and relaxes distance constraints for `iterations` passes.
    ///
    /// Performs zero heap allocations.
    pub fn step(&mut self, anchor: Vec2, external_accel: Vec2, dt: f32, iterations: usize) {
        if self.nodes.len() < 2 || !dt.is_finite() || dt <= 0.0 || !anchor.is_finite() {
            return;
        }

        let safe_ext = if external_accel.is_finite() {
            external_accel
        } else {
            Vec2::ZERO
        };
        let safe_grav = if self.gravity.is_finite() {
            self.gravity
        } else {
            Vec2::ZERO
        };

        let dt2 = dt * dt;
        let damp = self.damping.clamp(0.0, 0.995);
        let safe_prev_dt = if self.prev_dt.is_finite() && self.prev_dt > 1e-6 {
            self.prev_dt
        } else {
            dt
        };
        let vel_scale = (dt / safe_prev_dt).clamp(0.25, 4.0) * damp.powf(dt * 120.0);
        let total_accel = safe_grav + safe_ext * self.wind_sensitivity;
        let max_step_disp = (self.seg_len * 2.5).max(8.0);

        self.nodes[0] = anchor;
        self.prev_nodes[0] = anchor;

        for i in 1..self.nodes.len() {
            let cur = self.nodes[i];
            let prev = self.prev_nodes[i];
            let vel = ((cur - prev) * vel_scale).clamp_length_max(max_step_disp);
            let next = cur + vel + total_accel * dt2;
            self.prev_nodes[i] = cur;
            self.nodes[i] = if next.is_finite() { next } else { cur };
        }

        let passes = iterations.max(1);
        for _ in 0..passes {
            self.nodes[0] = anchor;
            for i in 0..(self.nodes.len() - 1) {
                let a = self.nodes[i];
                let b = self.nodes[i + 1];
                let delta = b - a;
                let dist = delta.length();
                let dir = if dist > 1e-6 {
                    delta / dist
                } else {
                    Vec2::Y
                };
                let error = dist - self.seg_len;
                if i == 0 {
                    self.nodes[1] = a + dir * self.seg_len;
                } else {
                    let half = dir * (error * 0.5);
                    self.nodes[i] = a + half;
                    self.nodes[i + 1] = b - half;
                }
            }
        }
        self.nodes[0] = anchor;
        self.prev_nodes[0] = anchor;
        self.prev_dt = dt;
    }

    /// Advances the chain with both `start` (index `0`) and `end` (last index) pinned.
    ///
    /// Ideal for Aoi's 2 looped hip synth patch cables and neck headphone cord.
    pub fn step_pinned_ends(
        &mut self,
        start: Vec2,
        end: Vec2,
        external_accel: Vec2,
        dt: f32,
        iterations: usize,
    ) {
        let len = self.nodes.len();
        if len < 3
            || !dt.is_finite()
            || dt <= 0.0
            || !start.is_finite()
            || !end.is_finite()
        {
            if len >= 2 && start.is_finite() && end.is_finite() {
                self.nodes[0] = start;
                self.nodes[len - 1] = end;
                self.prev_nodes[0] = start;
                self.prev_nodes[len - 1] = end;
            }
            return;
        }

        let safe_ext = if external_accel.is_finite() {
            external_accel
        } else {
            Vec2::ZERO
        };
        let safe_grav = if self.gravity.is_finite() {
            self.gravity
        } else {
            Vec2::ZERO
        };

        let dt2 = dt * dt;
        let damp = self.damping.clamp(0.0, 0.995);
        let safe_prev_dt = if self.prev_dt.is_finite() && self.prev_dt > 1e-6 {
            self.prev_dt
        } else {
            dt
        };
        let vel_scale = (dt / safe_prev_dt).clamp(0.25, 4.0) * damp.powf(dt * 120.0);
        let total_accel = safe_grav + safe_ext * self.wind_sensitivity;
        let max_step_disp = (self.seg_len * 2.5).max(8.0);
        let last = len - 1;

        self.nodes[0] = start;
        self.prev_nodes[0] = start;
        self.nodes[last] = end;
        self.prev_nodes[last] = end;

        for i in 1..last {
            let cur = self.nodes[i];
            let prev = self.prev_nodes[i];
            let vel = ((cur - prev) * vel_scale).clamp_length_max(max_step_disp);
            let next = cur + vel + total_accel * dt2;
            self.prev_nodes[i] = cur;
            self.nodes[i] = if next.is_finite() { next } else { cur };
        }

        let passes = iterations.max(1);
        for _ in 0..passes {
            self.nodes[0] = start;
            self.nodes[last] = end;
            for i in 0..last {
                let a = self.nodes[i];
                let b = self.nodes[i + 1];
                let delta = b - a;
                let dist = delta.length();
                let dir = if dist > 1e-6 {
                    delta / dist
                } else {
                    Vec2::Y
                };
                let error = dist - self.seg_len;
                if i == 0 {
                    self.nodes[1] = a + dir * self.seg_len;
                } else if i + 1 == last {
                    self.nodes[i] = b - dir * self.seg_len;
                } else {
                    let half = dir * (error * 0.5);
                    self.nodes[i] = a + half;
                    self.nodes[i + 1] = b - half;
                }
            }
        }
        self.nodes[0] = start;
        self.prev_nodes[0] = start;
        self.nodes[last] = end;
        self.prev_nodes[last] = end;
        self.prev_dt = dt;
    }

    /// Converts the chain nodes into a smooth C1-continuous quadratic midpoint
    /// [`kurbo::BezPath`] suitable for crisp tapered hair, jacket hems, and cables.
    pub fn to_bez_path(&self) -> BezPath {
        let mut path = BezPath::new();
        let n = self.nodes.len();
        if n == 0 {
            return path;
        }

        let pt = |v: Vec2| Point::new(v.x as f64, v.y as f64);
        path.move_to(pt(self.nodes[0]));

        if n == 1 {
            return path;
        }
        if n == 2 {
            path.line_to(pt(self.nodes[1]));
            return path;
        }

        for i in 1..(n - 1) {
            let ctrl = self.nodes[i];
            let end = if i + 1 == n - 1 {
                self.nodes[i + 1]
            } else {
                (self.nodes[i] + self.nodes[i + 1]) * 0.5
            };
            path.quad_to(pt(ctrl), pt(end));
        }

        path
    }
}
