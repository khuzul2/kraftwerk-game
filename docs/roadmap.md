# KINETIC PATCH — Production Roadmap & Decision Log

> **Status:** Initial Baseline Captured from Source Doc  
> **Source:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Original 20-Week Phased Development Roadmap

*(Note: See [docs/design-review.md](design-review.md) for a critical viability & scope reassessment of this timeline and a recommended revised milestone gating strategy.)*

### Milestone 1: Core Engine & Audio-Visual Bridge (Weeks 1–4)
- Establish Cargo workspace topology (`engine_core`, `synth_dsp`, `vector_render`, `anim_rig`, `game_data`, `app_runner`).
- Implement baseline `winit` + `wgpu` + `vello` frame loop with locked VSync presentation.
- Spin up high-priority `cpal` audio loop with lock-free SPSC command pipeline (`rtrb`) and `fundsp` voice graph.
- Build `triple_buffer` telemetry bridge; render a live audio oscilloscope deforming a Bézier ground plane at 120 FPS.
- *(Added from Section 5 engineering requirement)* Build headless `asset_preview` offscreen PNG harness in `vector_render` early so visual/animation parity loops work from Milestone 2 onward.

### Milestone 2: Heroine Rig & Patch-to-Power Combat (Weeks 5–8)
- Implement analytical 2-bone IK solver and Verlet secondary spring chains for hair, jacket, headphones, and patch cables.
- Construct the 4-slot Synth Workbench UI using a vector-styled `egui` skin.
- Implement the deterministic DSP-to-Physics parameter translation matrix.
- Validate attack execution: trigger attacks via input, evaluate hitboxes scaled by audio filter settings, and deal damage to basic training dummies.

### Milestone 3: Berlin Act I Vertical Slice (Weeks 9–14)
- Build the Neukölln WG hub area and procedural street level grammar using Cavalier oblique vector extrusion.
- Implement 3 baseline enemy archetypes: Ground Hums (Sine/Sub), Static Glitches (Noise/Piercing), and Club Bouncers (Square/Shielded).
- Build the Act I mini-boss: **The Eviction Drone** (overdriven industrial transformer boss).
- Finalize the rhythmic quantization engine and Crowd Resonance / Drop Overload mechanics.

### Milestone 4: Progression, Hardware MIDI & Polish (Weeks 15–20)
- Expand synthesis algorithms across Acts II–V:
  - Act II: LFO modulation matrix & BBD tape delays
  - Act III: 4-operator FM synthesis & sidechain routing
  - Act IV: Granular audio buffer slicing & freeze reverbs
  - Act V: Master bus mastering chain & chaotic feedback loops
- Wire up `midir` for real-time USB/DIN MIDI keyboard and pad controller input.
- Implement `.patch.ron` serialization and base64 clipboard-sharing mechanics.
- Optimize GPU compute shaders, profile audio thread determinism using `puffin` + `wgpu-profiler`, and package standalone desktop distributions for Steam on Linux, Windows, and macOS.

---

## 2. Open Architectural & Design Decisions (ADR Tracker)

| ID | Topic | Status | Owner Role | Notes |
| :--- | :--- | :--- | :--- | :--- |
| ADR-001 | Real-time `fundsp` graph mutation vs. pre-allocated fixed modular slot topology | **Open — Critical** | Advisor (`Carbon (High)`) | Dynamic arbitrary graph patching on `cpal` thread risks allocation; need fixed-topology pre-allocated voice pool with parameter routing matrix. |
| ADR-002 | Audio-to-Sim feedback determinism vs. replay/rollback | **Open — High** | Advisor (`Carbon (High)`) | Reading asynchronous `triple_buffer` audio telemetry into physics hitboxes breaks bit-exact sim determinism unless gameplay math reads deterministic patch parameters while visual deformation reads live audio telemetry. |
| ADR-003 | `vello` 4K/120 FPS budget & closed-contour stroke expansion cost | **Open — High** | Advisor (`Carbon (High)`) | Must benchmark `vello` compute + CPU `rayon` contour expansion at 3840×2160 with dense Berlin facades + additive bloom + wet puddle reflections in Milestone 1. |
| GDD-001 | Onboarding non-synthesists & combat-pacing friction of Workbench tinkering | **Open — High** | Game Designer (`Neon (Extra High)`) | See proposed "Macro Knobs + Deep Patch Rack" and live-play preset cartridges in `docs/design-review.md`. |
| GDD-002 | Rhythmic quantization vs. responsive action-RPG combat feel | **Open — High** | Game Designer (`Neon (Extra High)`) | Clarify input-bonus quantization vs. delayed-execution quantization (e.g., *Hi-Fi Rush* model vs. *Crypt of the NecroDancer*). |
| GDD-003 | Scope vs. 20-week roadmap (Acts II–V crammed into 6 weeks) | **Open — Critical** | Coordinator (`Neon (High)`) + Game Designer | Re-scope Milestone 4 into a playable Act I Vertical Slice / Demo first, then episodic or realistic multi-quarter Act II–V production. |
