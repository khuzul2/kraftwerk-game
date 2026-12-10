# KRAFTWERK — Rust Technical Architecture

> **Status:** Updated with Locked Architectural Decisions (Rev 1.1 — Determinism Split, Fixed-Topology DSP Rack, 2:1 Isometric, SVG-Backed Vello Rigs, GPU Bloom)  
> **Original Concept Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Target Platforms & Performance Budgets

| Metric | Target |
| :--- | :--- |
| **Target Platforms** | Standalone native desktop binaries: Windows (D3D12 / Vulkan), macOS (Metal on Apple Silicon), Linux (Vulkan) |
| **Frame Target** | Locked **120 FPS at 3840×2160 (4K)** on mid-tier modern GPUs (RTX 3060 / RTX 4070 Laptop / Apple M2 Pro) — **8.33 ms/frame hard budget** |
| **Audio Latency** | **~10–15 ms** default output latency on **WASAPI Shared / CoreAudio / PipeWire** (preserves Discord/OBS/system audio), with optional **sub-10 ms ASIO / WASAPI Exclusive** toggle for hardware MIDI performers |
| **Memory Budget** | **< 256 MB** total resident RAM footprint via analytical SVG + procedural vector assets |
| **Simulation Tick** | Deterministic **120 Hz** fixed timestep (`8.333 ms` per tick) |
| **Audio Buffer** | **48,000 Hz** sample rate, **128-sample** DSP render quantum (`~2.67 ms` internal processing block) |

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
|  Generative Arp/Euclid Clock  |                   |    vello SVG + Procedural     |
|  Spatial Hash | 2:1 Iso Math  |                   |    wgpu Emissive Bloom Pass   |
+---------------+---------------+                   +---------------+---------------+
                |                                                   ^
                | (SPSC Note/Accent/Slide/Param Cmds)               | (RenderSnapshot)
                v                                                   |
+-------------------------------+                   +---------------+---------------+
|           synth_dsp           |                   |           anim_rig            |
|  cpal Real-Time Audio (48kHz) |                   |  2-Bone IK & Verlet Chains    |
|  Pre-Allocated Fixed Rack     |                   |  SVG Part Deformation         |
|  fundsp + rustfft | ZeroAlloc |                   +-------------------------------+
+---------------+---------------+                                   ^
                |                                                   |
                +=====[ TripleBuffer Visual Telemetry ONLY ]========+
                      (Waveform Ring + FFT Magnitudes -> Visuals ONLY!)
```

### Crate Responsibilities

| Crate | Key Dependencies | Responsibilities |
| :--- | :--- | :--- |
| **`crates/engine_core`** | `bevy_ecs`, `glam`, `kurbo` | Deterministic `120 Hz` fixed-timestep simulation runner; standalone `bevy_ecs`; Master BPM transport & Dark Scale quantizer; deterministic **Euclidean (`Bjorklund`), Arpeggiator, Turing Machine, and Accent/Slide** trigger engine; deterministic Patch-to-Physics stat/hitbox evaluation; Voice Heat & Rack Polyphony tracking; uniform 2D/2.5D spatial hash grid. |
| **`crates/synth_dsp`** | `cpal`, `fundsp`, `rustfft`, `rtrb`, `triple_buffer` | Hard real-time audio engine on dedicated `cpal` thread. **Pre-allocated fixed-topology polyphonic voice rack** (4 combat slots + backing stems + perceptual mastering/sidechain bus). Lock-free SPSC command ingestion (`rtrb`), per-sample smoothed parameter modulation (zero clicks/zipper noise), SIMD FFT via `rustfft`, and wait-free `triple_buffer` telemetry output. **Strict Zero-Allocation Policy.** |
| **`crates/vector_render`** | `vello`, `vello_svg` / `usvg`, `wgpu`, `kurbo`, `rayon`, `egui` | GPU compute analytical vector rasterizer (`vello` + `wgpu`). **2:1 Isometric** camera projection; static chunked `vello::Scene` caching for Berlin architecture; dynamic SVG-rig + procedural `kurbo::BezPath` waveform/VFX emission; 64-bit radix depth sorting; dedicated `wgpu` screen-space emissive bloom pass; vector-styled `egui` Synth Workbench UI; headless `asset_preview` offscreen PNG binary. |
| **`crates/anim_rig`** | `glam`, `kurbo` | Analytical 2-bone inverse kinematics (IK) for limbs; multi-segment Verlet spring-damper chains (Aoi's 3 hair chains, MA-1 jacket, headphone cable, 2 synth patch cords); foot-locking constraints; bone-driven transforms for layered SVG vector parts; deterministic hit-stop state tracking. |
| **`crates/game_data`** | `serde`, `ron`, `base64` | Strongly typed schemas & serialization: `.patch.ron` cartridges, `BeatPattern`, `PianoRollPattern`, `GameSettings`, `SaveProfile`, Dark Scale definitions, and **data-driven external level & enemy configs** (`assets/config/enemies.ron`, `assets/levels/*.level.ron`, `campaign_act1.ron`) loaded at startup via `LevelRegistry`. |
| **`crates/app_runner`** | `winit`, `gilrs`, `midir`, `egui` | Platform entry point (`kraftwerk.exe`), window/swapchain lifecycle, Bitwig/Ableton-inspired Studio DAW UI, `--level <path>` quick-play loader, gamepad (`gilrs`), USB/DIN MIDI (`midir`), and audio backend selection. |
| **`crates/level_editor`** | `winit`, `wgpu`, `egui`, `vector_render`, `game_data` | Standalone visual 2:1 isometric + top-down Map & Level Editor (`kraftwerk_editor.exe`) authoring external `.level.ron` maps (entry/exit points, waves, per-enemy HP/shield/poise/gate overrides, obstacles, pylons, crates, rails) and `enemies.ron` global defaults, with direct `▶ PLAYTEST MAP` handoff to `kraftwerk.exe`. |

---

## 3. Threading & Determinism Split (ADR-001 & ADR-002 Locked)

```text
[ Input / Gamepad / MIDI Thread ]
          |
          v
[ Fixed Sim Thread (120 Hz — 100% DETERMINISTIC) ]
          |--- Steps BPM Clock, Euclidean/Arp/Turing Sequencer, Dark Scale Quantizer
          |--- Evaluates Hitboxes, Damage, Voice Heat, Polyphony purely from .patch.ron + Sim State
          |--- Steps 2-bone IK & Verlet Chains -> Publishes RenderSnapshot
          |
          +--- SPSC Queue (rtrb): NoteOn/Off, Pitch, Accent, Slide, Smoothed Param Targets
          v
[ Audio Real-Time Thread (cpal @ 48 kHz, 128-sample blocks) ]
          |--- Pre-allocated Fixed Rack (Zero alloc, zero mutex, zero panic)
          |--- Perceptual Mastering Bus + Sidechain Ducking
          +--- TripleBuffer (Visual Telemetry: Waveform Ring + 64-band FFT)
          |
          v
[ Render Thread (wgpu / vello @ VSync / 120 FPS) ]
          |--- Combines RenderSnapshot (Sim) + Latest Visual Telemetry (Audio)
          |--- Reuses Cached Static Env Scenes + Parallel Dynamic Bezier Build (rayon)
          |--- Dispatches vello Compute -> wgpu Emissive Bloom Post-Process -> Swapchain
```

### Key Architectural Guarantees

1. **ADR-001 (Fixed-Topology Pre-Allocated DSP Rack):**
   - Instead of dynamically allocating or rewiring arbitrary `fundsp` node graphs on the `cpal` thread, each of the 4 Portable Rack slots owns a **pre-allocated voice pool** (e.g., 8 voices/slot) with a fixed, supersonic signal chain:
     `Dual Osc / FM / Noise / Granular Selector -> 4-Pole Ladder Filter -> Amp/Filter ADSR -> LFO Mod Matrix -> Switchable FX Bus (Overdrive/Bitcrush -> BBD Delay -> Freeze Reverb) -> Slot Sidechain/Gain -> Master Perceptual Limiter`.
   - Switching waveforms, engines, or presets updates lock-free smoothed parameters or selects pre-allocated DSP branches with **zero heap allocations and zero audio clicks**.
2. **ADR-002 (Strict Sim-vs-Visual Determinism Split):**
   - `engine_core` **NEVER** reads `triple_buffer` audio telemetry for gameplay physics, hitboxes, or damage. Hardware audio clock jitter cannot contaminate simulation determinism or replay verification.
   - `vector_render` reads both `RenderSnapshot` and `triple_buffer` audio telemetry to drive **visual-only** waveform spline displacement, emissive intensity, wet-floor bass ripples, and architectural equalizer columns.

---

## 4. 2:1 Isometric Vector Rendering Pipeline (ADR-003 Locked)

### Projection Model (Standardized to Concept Art `05` & `06`)

Standardized on **2:1 Isometric / 30° Axonometric Orthographic** projection (replacing the earlier hybrid Cavalier oblique spec so characters, enemies, and Berlin street corners share one unified geometric space):

```rust
pub trait Projection25D {
    /// Projects a 3D world coordinate (x, y ground plane, z height) into 2D screen space + sort depth.
    fn project(&self, world_pos: glam::Vec3, viewport: glam::Vec2) -> glam::Vec3;
    /// Returns stroke scale factor for depth attenuation (constant for pure ortho; attenuated for far parallax).
    fn stroke_scale(&self, depth_layer: f32) -> f32;
}
```

- **Playable World (`z_layer = 0`):** True 2:1 isometric axes (`screen_x = (x - y) * cos(30°)`, `screen_y = (x + y) * sin(30°) - z`). Circular ground-plane sine shockwaves project cleanly as exact 2:1 ellipses.
- **Far Parallax (`z_layer = far`):** Distant Berlin skyline silhouettes (Fernsehturm, gasometers, cranes) scrolling at reduced parallax factors with attenuated hairline strokes.

### Hybrid Vector Asset Pipeline (Still Zero Raster!)
- **SVG-Backed Analytical Rigs & Architectural Kits:** Expressive character parts (Aoi's head, 5 expression overlays, torso, limbs, sneakers, hip synth) and modular Berlin Altbau/Späti/Bunker architectural tiles are authored as clean, layered **SVG vector paths** loaded via `usvg` / `vello_svg` into `kurbo::BezPath` buffers at startup and transformed/deformed live by `anim_rig`.
- **Pure Procedural `kurbo` Geometry:** Live oscilloscope waveform attacks, TB-303 slide arcs, sub-bass floor grids, Static Glitch scanline slices, Verlet hair/cables, equalizer columns, and diegetic HUD meters are constructed procedurally in Rust every frame.
- **Static Scene Caching + `wgpu` Emissive Bloom:**
  - Static environment tiles are encoded into cached `vello::Scene` fragments (only rebuilt on camera chunk streaming or reactive equalizer strip updates).
  - Instead of tripling every neon vector path as a `3.0×` translucent vector bloom stroke (which multiplies `vello` tile overdraw at 4K), emissive audio geometry renders to a secondary half-resolution emissive target and composites via a fast **`wgpu` separable Kawase/Gaussian bloom shader**!

### Deterministic 64-Bit Depth Sorting Key

```text
+------------------+-----------------------+-----------------------+
| RenderLayer (8b) | DepthQuantizedY (32b) | SubOrderInLayer (24b) |
+------------------+-----------------------+-----------------------+
```

- **`RenderLayer` (8 bits):** Far skyline, ground tiles & wet puddles, ground shockwaves, shadows, actors/props/walls (Y-sorted), foreground waveform VFX, diegetic HUD/UI.
- **`DepthQuantizedY` (32 bits):** Isometric screen-depth (`world.x + world.y`, quantized to `u32`) for exact painter's-order occlusion.
- **`SubOrderInLayer` (24 bits):** Deterministic tie-breaker from ECS entity/part order.

### Live Waveform Slash & TB-303 Slide Geometry

```rust
use kurbo::{BezPath, Point, Vec2};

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
    let length = delta.hypot().max(1e-6);
    let normal = Vec2::new(-delta.y, delta.x) / length;

    path.move_to(origin);
    for i in 1..segment_count {
        let t = i as f64 / (segment_count - 1) as f64;
        let base_point = origin + delta * t;
        // Taper displacement to zero at endpoints for clean emitter/impact anchoring
        let env = (t * std::f64::consts::PI).sin();
        let displacement = samples[i] as f64 * amplitude_scale * env;
        path.line_to(base_point + normal * displacement);
    }
    path
}
```

### Offscreen Headless Preview Harness (Built in Milestone 1)

```bash
# Single asset / lighting / isometric camera snapshot
cargo run -p vector_render --bin asset_preview -- --asset <id> --out preview.png

# Multi-frame animation contact sheet
cargo run -p vector_render --bin asset_preview -- --asset <id> --anim <state> --frames 24 --out anim_strip.png

# 4K / 120 FPS synthetic stress benchmark
cargo run -p vector_render --release --bin perf_bench -- --res 3840x2160 --paths 5000
```

---

## 5. Hardware MIDI & Patch Cartridge Schema (`.patch.ron`)

Patch cartridges serialize both DSP synthesis settings and generative combat sequencer rules, shareable as RON files or base64 clipboard strings:

```ron
(
    patch_name: "Acid_Spree_Slicer_V2",
    author: "Aoi_303",
    slot_type: LeadArp,
    sequencer: (
        euclidean: ( pulses: 5, steps: 16, rotation: 0 ),
        arp_mode: PedalRoot,
        turing_mutate: 0.25,
        accent_mask: 0b1000_1001_0010_0100,
        slide_mask:  0b0010_0000_0100_0010,
        scale_override: None, // Inherits district Dark Scale (e.g. Hirajoshi / Phrygian)
    ),
    engine: Subtractive(
        osc1: ( waveform: Sawtooth, detune_cents: -7.0, phase_reset: true ),
        osc2: ( waveform: Square(pulse_width: 0.35), detune_cents: 7.0, phase_reset: false ),
        filter: (
            filter_type: LadderLowPass4Pole,
            cutoff_hz: 1850.0,
            resonance_q: 0.72,
            key_tracking: 0.5,
        ),
        envelope: ( attack_ms: 2.0, decay_ms: 180.0, sustain_level: 0.2, release_ms: 45.0 ),
        fx_chain: [
            DiodeClipper(drive_db: 12.0),
            StereoPingPongDelay(time_ms: 214.28, feedback: 0.45, mix: 0.3)
        ]
    ),
    visual_palette: (stroke: "#00F5D4", emissive: "#007755")
)
```
*(Note: Combat stats such as damage type, range, width, knockback, crit multiplier, Voice Heat cost, and Rack Polyphony weight are derived deterministically at load/edit time by `engine_core`'s Patch-to-Physics compiler so players cannot tamper with `.patch.ron` files to cheat stats.)*
