# KINETIC PATCH — Rust Technical Architecture

> **Status:** Initial Baseline Captured from Source Doc  
> **Source:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Target Platforms & Performance Budgets

| Metric | Target |
| :--- | :--- |
| **Target Platforms** | Standalone native desktop binaries: Windows (D3D12 / Vulkan), macOS (Metal on Apple Silicon), Linux (Vulkan) |
| **Frame Target** | Locked **120 FPS at 3840×2160 (4K)** on mid-tier modern GPUs (GeForce RTX 3060 / Apple M2 Pro or equivalent) |
| **Audio Latency** | **Sub-10 ms** round-trip hardware output latency using native audio backends (ASIO / WASAPI Exclusive, CoreAudio, ALSA / JACK) |
| **Memory Budget** | **< 256 MB** total resident RAM footprint via procedural mathematical asset generation |
| **Simulation Tick** | Deterministic **120 Hz** fixed timestep (8.33 ms per tick) |
| **Audio Buffer** | **48,000 Hz** sample rate, **128-sample** buffer (~2.67 ms processing window) |

---

## 2. System Topology & Cargo Workspace

```text
                  +----------------------------------------------+
                  |                 app_runner                   |
                  |     winit Event Loop | gilrs | midir I/O     |
                  +-----------------------+----------------------+
                                          |
                +-------------------------+-------------------------+
                |                                                   |
                v (Raw Inputs & MIDI)                               v (Window Surface)
+-------------------------------+                   +-------------------------------+
|         engine_core           |                   |         vector_render         |
|  120 Hz Fixed Sim (bevy_ecs)  |                   |    wgpu Compute Pipeline      |
|  Spatial Hashing | 2.5D Math  |                   |    vello Sparse Strips GPU    |
+---------------+---------------+                   +---------------+---------------+
                |                                                   ^
                | (Audio Triggers & Params)                         | (RenderSnapshot)
                v                                                   |
+-------------------------------+                   +---------------+---------------+
|           synth_dsp           |                   |           anim_rig            |
|  cpal Real-Time Audio (48kHz) |                   |  Procedural IK & Verlet       |
|  fundsp Graph | Lock-Free SPSC|                   |  Vector Outline Generation    |
+---------------+---------------+                   +-------------------------------+
                |                                                   ^
                +=====[ TripleBuffer Audio Telemetry Frame ]========+
```

### Crate Responsibilities

| Crate | Key Dependencies | Responsibilities |
| :--- | :--- | :--- |
| **`crates/engine_core`** | `bevy_ecs`, `glam`, `kurbo` | Deterministic 120 Hz fixed-timestep simulation runner; standalone `bevy_ecs` (stripped of default Bevy rendering/windowing plugins); uniform 2.5D spatial hash grid; core math primitives; fixed float routines and isolated state buffers for replay verification and rollback stability. |
| **`crates/synth_dsp`** | `cpal`, `fundsp`, `rustfft`, `rtrb`, `triple_buffer` | Real-time software synthesizer graph on dedicated OS audio thread; composable DSP nodes via `fundsp`; SIMD-accelerated FFT analyzers via `rustfft`. **Strict Zero-Allocation Policy:** all voice allocators, delay buffers, and sample tables pre-allocated at startup. |
| **`crates/vector_render`** | `vello`, `wgpu`, `kurbo`, `rayon`, `egui` | GPU compute-driven analytical vector rasterizer; transforms 2.5D world geometry to 2D `kurbo::BezPath` curves; GPU stroke expansion & closed-contour polygon conversion; depth-sorting; post-process vector distortion shaders; vector-styled `egui` Synth Workbench skin; headless `asset_preview` offscreen renderer binary. |
| **`crates/anim_rig`** | `glam`, `kurbo` | Analytical 2-bone inverse kinematics (IK) for limbs; multi-segment Verlet integration chains with spring dampers for secondary motion (hair, jacket, headphone wires, patch cables); foot-locking constraints; deterministic frame-independent hit-stop state tracking. |
| **`crates/game_data`** | `serde`, `ron` | Strongly typed schemas & serialization pipelines: procedural Berlin architecture grammars, synthesizer module definitions, `.patch.ron` cartridge format, animation timing metadata, and combat balance tables. |
| **`crates/app_runner`** | `winit`, `gilrs`, `midir`, `puffin`, `wgpu-profiler` | Platform entry point, OS window management, gamepad (`gilrs`) & USB/DIN MIDI (`midir`) I/O threads, and live CPU/GPU profiling instrumentation. |

---

## 3. Threading & Lock-Free Data Flow

```text
[ Input Thread / MIDI ]
          |
          | SPSC Queue (rtrb)
          v
[ Audio Thread (cpal @ 48kHz) ]
          |
          | Lock-free synthesis (fundsp)
          | Render 128 samples (~2.67ms)
          |
          +---> [ TripleBuffer ] ---> (Telemetry: FFT Magnitudes + Waveform Ring)
                                                |
[ Fixed Sim Thread (120Hz) ] <------------------+
          |
          | Read Telemetry -> Deform Hitboxes -> Step Verlet -> ECS Update
          | Produce RenderSnapshot
          v
[ Render Thread (wgpu/vello @ VSync) ]
          |
          | Consume RenderSnapshot -> Dynamic Bezier Construction -> Dispatch Compute
          v
[ GPU Frame Presentation (Swapchain) ]
```

### Thread Contracts

1. **Audio Real-Time Thread (`cpal` callback):**
   - Runs at maximum OS scheduler priority with hard real-time guarantees.
   - **Zero Heap Allocations:** No `malloc`, `free`, `Box::new`, `Vec::push` reallocations, or formatting allocations.
   - **Zero Mutex Contention:** Receives commands solely through lock-free SPSC ring buffers (`rtrb`).
   - **Buffer Target:** 48,000 Hz sample rate, 128-sample blocks (~2.67 ms window).
   - **Telemetry Output:** Writes instantaneous time-domain waveform windows and FFT frequency buckets into a wait-free `triple_buffer`.
2. **Fixed-Timestep Simulation Thread (`120 Hz`):**
   - Consumes buffered input/MIDI events and steps the world in deterministic 8.33 ms slices.
   - Reads latest telemetry snapshot from `triple_buffer` without stalling the audio thread.
   - Dynamically scales entity collision shapes and combat stats from active audio frequency amplitudes & patch parameters.
   - Solves 2-bone analytic IK targets and steps Verlet secondary physics chains.
   - Publishes an immutable, thread-safe `RenderSnapshot` struct.
3. **GPU Render Thread (`wgpu` + `vello`):**
   - Consumes the latest `RenderSnapshot` during presentation.
   - Projects 3D simulation coordinates through the active `Projection25D` model into screen-space `kurbo::BezPath` primitives.
   - Applies dynamic normal displacement to strokes using audio waveform telemetry.
   - Parallelizes CPU path generation across cores via `rayon`.
   - Encodes and submits compute command buffers to the GPU via `vello` for anti-aliased path rasterization.

---

## 4. 2.5D Vector Rendering Pipeline

### Projection Interface

The engine abstracts 2.5D projection behind a trait supporting runtime blending between projection modes:

```rust
pub trait Projection25D {
    /// Projects a 3D simulation coordinate into a 2D screen-space coordinate with depth factor.
    fn project(&self, world_pos: glam::Vec3, viewport: glam::Vec2) -> glam::Vec3;
    /// Returns the perspective scale factor applied to stroke widths at a given depth.
    fn stroke_scale(&self, z_depth: f32) -> f32;
}
```

- **Hybrid RPG Tilt:** True parallel horizontal ground planes with a **30° isometric pitch**, providing crisp readability for circular ground-plane audio hitboxes.
- **Oblique Extrusion (Cavalier/Cabinet):** Projects vertical surfaces of Berlin brutalist architecture upwards and backwards at fixed angles (**45° extrusion angle, 0.5 depth factor**), allowing building facades to function as vertical graphic equalizer visualizers.

### Deterministic 64-Bit Depth Sorting Key

Primitives are radix-sorted without a floating-point depth buffer or depth-prepass using an unsigned 64-bit key:

```text
+------------------+-----------------------+-----------------------+
| RenderLayer (8b) | DepthQuantizedZ (32b) | SubOrderInLayer (24b) |
+------------------+-----------------------+-----------------------+
```

- **`RenderLayer` (8 bits):** Background architecture, dynamic shadows, primary actors, attack vectors, UI overlays.
- **`DepthQuantizedZ` (32 bits):** Normalized floating-point Z-depth quantized to an ordered `u32`.
- **`SubOrderInLayer` (24 bits):** Deterministic submission tie-breaker assigned during ECS iteration.

### Live Waveform Geometry Deformation

Attack vectors, shockwaves, and diegetic rig accents sample the lock-free audio telemetry buffer directly to displace curve vertices along path normals:

```rust
use kurbo::{BezPath, PathEl, Point, Vec2};

pub fn construct_waveform_slash(
    origin: Point,
    target: Point,
    samples: &[f32],
    amplitude_scale: f64,
) -> BezPath {
    let mut path = BezPath::new();
    let segment_count = samples.len().min(64);
    if segment_count < 2 {
        return path;
    }

    let delta = target - origin;
    let length = delta.hypot();
    let normal = Vec2::new(-delta.y, delta.x) / length;

    path.move_to(origin);

    for i in 1..segment_count {
        let t = i as f64 / (segment_count - 1) as f64;
        let base_point = origin + delta * t;
        let displacement = samples[i] as f64 * amplitude_scale;
        let displaced_point = base_point + normal * displacement;

        // Construct smooth curve segments between displaced audio points
        path.line_to(displaced_point);
    }

    path
}
```

### Variable-Width Ink & Cel-Shading

Vector lines are converted into closed polygon contours prior to `vello` submission. Lineweights scale dynamically via:

- **Taper Functions:** Quadratic velocity decay at curve endpoints for manga ink quality.
- **Audio Transients:** High-energy percussion impulses widen stroke bounds up to **300%** for 2–3 frames.
- **Depth Attenuation:** Predictable Z-distance falloff preventing visual clutter in dense scenes.

### Offscreen Headless Preview Harness (Agent Support Requirement)

To support automated visual diffing and animation strip verification by coding agents:

```bash
# Single asset / lighting / camera snapshot
cargo run -p vector_render --bin asset_preview -- --asset <id> --out preview.png

# Multi-frame animation contact sheet
cargo run -p vector_render --bin asset_preview -- --asset <id> --anim <state> --frames 24 --out anim_strip.png
```

---

## 5. Hardware MIDI & Patch Cartridge Schema

### Hardware MIDI (`midir`)

- Runs on a dedicated input thread polling connected USB and 5-pin DIN MIDI interfaces.
- **Live Performance Mode:** Maps MIDI note triggers / drum pads / rotary encoders directly to the 4 Portable Rack weapon slots and real-time synth controls.
- **Studio Automation:** Maps MIDI CC knobs directly to filter cutoff, envelope decay, and effect wet/dry mixes in the safe-house Synth Workbench.

### Shareable Patch Cartridges (`.patch.ron`)

Stored as human-readable RON files, exportable/shareable via base64 clipboard strings, and hot-loadable at runtime:

```ron
(
    patch_name: "Acid_Spree_Slicer_V2",
    author: "Aoi_303",
    slot_type: LeadArp,
    engine: Subtractive(
        osc1: ( waveform: Sawtooth, detune_cents: -7.0, phase_reset: true ),
        osc2: ( waveform: Square(pulse_width: 0.35), detune_cents: 7.0, phase_reset: false ),
        filter: (
            filter_type: LadderLowPass4Pole,
            cutoff_hz: 1850.0,
            resonance_q: 0.88,
            key_tracking: 0.5,
        ),
        envelope: ( attack_ms: 2.0, decay_ms: 180.0, sustain_level: 0.2, release_ms: 45.0 ),
        fx_chain: [
            DiodeClipper(drive_db: 14.5),
            StereoPingPongDelay(time_ms: 214.28, feedback: 0.45, mix: 0.3)
        ]
    ),
    physics_profile: (
        damage_type: SlashingPiercing,
        base_knockback: 12.0,
        crit_multiplier: 2.4,
        vector_stroke_weight: 3.5,
        color_palette: (stroke: "#00FFCC", glow: "#007755")
    )
)
```
