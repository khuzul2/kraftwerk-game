# KRAFTWERK — Re-Baselined 20-Week Act I Demo Roadmap & Decision Log

> **Status:** Re-Baselined per Locked Decisions 1–6 (Rev 1.1)  
> **Primary Delivery Target:** A complete, shippable **45–60 minute Act I Vertical Slice / Playable Demo** (*Neukölln WG Hub + Live Soundcheck Workbench + 2 Späti/Alley Runs + 4 Enemy Archetypes + Eviction Transformer Boss + MIDI + `.patch.ron` Sharing*) running at locked 120 FPS (4K) before scheduling Acts II–V full campaign production.

---

## 1. Locked Architecture & Design Decisions

| ID | Decision | Status | Owner |
| :--- | :--- | :--- | :--- |
| **DEC-01** | **Game Title = `KRAFTWERK`** across all docs, crates, branding, and UI. | **Locked** | Coordinator |
| **DEC-02** | **Strict Determinism Split (ADR-002):** `120 Hz` gameplay hitboxes, generative sequencing, and damage compute strictly from `.patch.ron` + sim state; `triple_buffer` audio waveform & FFT drive visual deformation & arena reactivity only. | **Locked** | Advisor (`Carbon High`) |
| **DEC-03** | **2:1 Isometric + SVG-Backed `vello` Rigs + GPU Bloom (ADR-003):** Standardize on 2:1 isometric matching `assets/concept_refs/05` & `06`; use layered SVG vector rigs/tiles + pure procedural `kurbo` waveforms/VFX; allow vector neon gradients + fast `wgpu` emissive bloom pass. | **Locked** | Concept Artist + Advisor |
| **DEC-04** | **Fixed-Topology Pre-Allocated DSP Rack (ADR-001):** Zero-alloc fixed polyphonic rack per slot; default WASAPI Shared/CoreAudio/PipeWire (~10–15 ms) + optional ASIO/Exclusive low-latency mode. | **Locked** | Advisor (`Carbon High`) |
| **DEC-05** | **Signal Budget + Two-Layer Workbench:** Two-sided knob trade-offs, Voice Heat + Rack Polyphony limits, Macro Mode (3 knobs + cartridges) + expandable Eurorack Bay + Live Soundcheck Target Dummy. | **Locked** | Game Designer (`Neon Extra High`) |
| **DEC-06** | **Dark Scale Architecture + Generative Firing:** District dark scales (Hirajoshi, Aeolian, Phrygian, Locrian, In Sen, Harmonic Minor), Euclidean `E(k,n)` pulses, Arp + Turing Machine mutation, TB-303 Accent/Slide arcs, perceptual limiter, Harmonic Lock bonus. | **Locked** | Game Designer + Advisor |
| **DEC-07** | **Zero-Delay Rhythm Feel & Half-Time Drop:** Frame-1 input execution; slot-specific musical sweet spots; Drop Overload = Half-Time Drop (enemies 50%, Aoi 100%, phase-locked). | **Locked** | Game Designer |
| **DEC-08** | **Act I Demo Scope & Planar Traversal:** Re-scope Weeks 1–20 to an Act I Demo with 4 acoustic-puzzle enemies + Eviction Transformer boss; use planar Phase-Bridges instead of isometric vertical jumping. | **Locked** | Coordinator + Game Designer |

---

## 2. Re-Baselined 20-Week Phased Milestones (Act I Demo)

### Milestone 0: Toolchain & Workspace Bootstrap (Week 1)
- Install/verify Rust toolchain (`rustup`, stable MSVC target on Windows) and confirm `wgpu` adapter detection on local RTX 4070 Laptop GPU.
- Scaffold Cargo workspace with all 6 crates (`engine_core`, `synth_dsp`, `vector_render`, `anim_rig`, `game_data`, `app_runner`) compiling cleanly with CI-ready `cargo check` / `cargo test`.

### Milestone 1: Core Engine, Audio-Visual Bridge & 4K Benchmark Gate (Weeks 1–4)
- **M1.1 Rendering & Headless Harness:** `winit` + `wgpu` + `vello` 2:1 isometric frame loop + `wgpu` emissive bloom pass + headless offscreen `asset_preview` PNG exporter (`--asset`, `--anim`, `--frames`) + `perf_bench` binary.
- **M1.2 Hard Gate — 4K/120 FPS Stress Benchmark (End of Week 2):** Prove static cached `vello::Scene` Berlin chunks + 5,000 animated paths + bloom + puddle reflections stay **< 8.33 ms/frame at 3840×2160** on target GPU. Escalate to `advisor` (`Carbon High`) if over budget.
- **M1.3 Fixed-Topology Lock-Free Audio Rack:** `cpal` 48 kHz / 128-sample thread with pre-allocated subtractive voice pool, `rtrb` SPSC command queue, perceptual limiter, `rustfft`, and `triple_buffer` visual telemetry.
- **M1.4 Generative Sequencer & Live Demo:** Deterministic `120 Hz` Master BPM clock, Dark Scale quantizer (`Hirajoshi`, `Aeolian`, `Phrygian`), Euclidean `Bjorklund` + Arp + Turing Machine + Accent/Slide sequencer firing live oscilloscope Bézier slashes across a reactive isometric floor grid at 120 FPS.

### Milestone 2: Aoi Vector Rig, Patch-to-Power & Soundcheck Workbench (Weeks 5–9)
- **M2.1 SVG-Backed Aoi Rig & Reference-Driven Animation:** Author layered SVG parts anchored to `04_ModelSheet_Aoi` (idle, run, dash, slash, sub-slam, parry, 5 expression overlays); wire 2-bone IK + 3 hair / jacket / 2 cable Verlet chains; verify 24-frame strips via `asset_preview`.
- **M2.2 Deterministic Patch-to-Physics Compiler & Signal Budget:** Compile `.patch.ron` → deterministic hitbox geometry, damage, poise, Voice Heat, and Rack Polyphony; verify replay determinism via unit tests.
- **M2.3 Two-Layer Synth Workbench + Soundcheck Dummy:** Vector-styled `egui` Macro Mode (3 knobs + Groove presets + Starter Cartridges) + expandable Eurorack Bay embedded right next to an interactive holographic combat dummy in the Studio Hub.
- **M2.4 Combat Feel & Half-Time Drop:** Zero-delay inputs, slot-specific rhythmic sweet spots, Harmonic Lock synergy, Crowd Resonance meter, and Half-Time Drop slow-mo execution.

### Milestone 3: Act I Berlin Districts, Enemy Counterplay & Boss (Weeks 10–15)
- **M3.1 Neukölln WG Hub & Modular 2:1 Isometric Street Kit:** SVG-backed Altbau facade tiles, Späti neon corners (`06_EnvRef`), wet-puddle planar reflections, streetlight cones, and procedural district layout grammar.
- **M3.2 Act I Enemy Roster (4 Archetypes):** Implement **Ground Hum**, **Static Glitch**, **Noise-Gate Turret** (after Concept-to-Vector Stage 1–2 user gate), and **Club Bouncer / Sub-Golem** with BPM-synced attack telegraphs.
- **M3.3 Act I Boss — The Eviction Transformer:** Multi-phase Phrygian industrial transformer arena fight (Stage 1–2 concept gate → SVG + procedural rig → encounter scripting).
- **M3.4 Act I Narrative & Progression:** Arrival sequence, Neukölln WG eviction pressure beats (Herr Vogel), Starter Cartridge discoveries, and 2 full Späti/Alley district runs.

### Milestone 4: Hardware MIDI, `.patch.ron` Sharing, Profiling & Demo Polish (Weeks 16–20)
- **M4.1 Hardware MIDI (`midir`):** Live Performance Mode (pads/keys → 4 slots + Rack Banks) and Studio Automation (MIDI CC → Workbench knobs).
- **M4.2 Patch Cartridges & Base64 Sharing:** `.patch.ron` save/load, hot-reload, and clipboard base64 import/export with deterministic validation.
- **M4.3 Audio/GPU Profiling & Cross-Platform Packaging:** `puffin` + `wgpu-profiler` pass (verify zero audio xruns, <256 MB RAM, locked 120 FPS), audio backend toggle (Shared vs. Exclusive/ASIO), Steam Demo packaging (Windows/macOS/Linux).

---

## 3. Act I Full-Game Expansion ("Arrival & Static — 8-Stage Edition")
*(Active 6-sprint roadmap building on baseline `a093f4d`; full blueprint in `implementation_plan.md`)*
- **Sprint 1 (Data, Persistence & Beat/Piano-Roll Core):** `BeatPattern` (4-bar / 64-step Drum Machine + Beat Headroom + Beat-to-Gameplay engine), `PianoRollPattern` (4-beat × 2-octave Dark-Scale arpeggiator), Base-Synths-Only Act I mode (no FX in Act I; unlockable oscillators & drum sounds), `Stage 1`–`Stage 8` + `B-Side` zone schema, `GameSettings` (`settings.ron`) & `SaveProfile` (`save.ron`).
- **Sprint 2 (11-Drum + 4-Bus Lock-Free Audio):** Zero-alloc synthesized 11-instrument drum engine driven directly by the player's 4-bar Beat, 5 new unlockable base oscillators, 4-bus volume mix (`Master/Synth/Music/SFX`), Pause low-pass audio muffle, and Studio rain/pad ambience.
- **Sprint 3 (New Art & Biomes):** Concept refs (`12`–`14`) + analytical SVGs for `HiPassDrone`, `FeedbackSwarmer`, `PhaseLinker`, `RadiatorWarden` Mid-Boss, Hinterhof Courtyard, U8 U-Bahn Tunnel, cover pillars, Voltage Pylons, crates, and 4 Aoi cosmetic palettes.
- **Sprint 4 (Full 8-Stage Campaign, Arenas & Juice):** All 8 Stages + B-Side, all 9 enemy/boss archetypes, 4 Boss Capacitor Towers, cover/pylons/crates, Signal Shard upgrades, Multi-Mode Soundcheck, S/A/B/C rank grading, vector shatter particles, rain splashes, hit-stop, and directional camera shake.
- **Sprint 5 (Menus, Rotary Knobs, Drum Machine & Piano Roll UI):** Animated Main Menu, Pause Menu, Settings Modal + live Rhythm Calibrator, **Neukölln Studio Live-Set Prep Console** (4-Bar Drum Machine w/ preview, custom analytical rotary knobs + ADSR/Filter curves, 4-beat × 2-octave Piano Roll w/ Accent & Slide, Upgrades & Stage Intel, locked during stages!).
- **Sprint 6 (Audits, Visual Verification & Standalone `.exe`):** Advisor & Game Designer audits, multi-screen smoke captures visually inspected, 4K/120 FPS & zero-alloc verification, standalone `dist/kraftwerk.exe` rebuild, and GitHub backup.

## 4. Iteration 2 — Data-Driven Level Editor Architecture, Simplified UX & Bitwig/Ableton DAW UI
*(Active next phase after Full-Game Act I `aa5e8fd`; full blueprint in `implementation_plan.md`)*
- **Sprint 1 (Data-Driven Level & Enemy Configs):** External `assets/config/enemies.ron`, `assets/levels/campaign_act1.ron`, and `assets/levels/*.level.ron` (entry/exit points, per-enemy HP/Shield/Poise/Gate/Damage/Speed overrides, waves, cover/pylons/crates/rails) loaded by `engine_core` at startup + `--level <path>` flag.
- **Sprint 2 (Standalone Map/Level Editor — `crates/level_editor` → `dist/kraftwerk_editor.exe`):** Interactive 2:1 isometric & top-down editor with Entry/Exit placement, Wave manager, Enemy brush & stat inspector, Prop tools, Undo/Redo, global `enemies.ron` balance table, and `▶ PLAYTEST MAP` launcher.
- **Sprint 3 (Bitwig / Ableton Live 4-Bar Studio DAW UI):** Full-width bottom-dock Studio workspace with true 4-bar (64-step) overview + 1-bar zoom, click-and-drag painting, clickable audition pads, Mute/Solo, velocity lane, collapsed locked-drum drawer, and unified Track List switching between Drum Grid and spacious Piano Roll + 8-knob Device Strip.
- **Sprint 4 (Simplified UX & Decluttered Combat HUD):** Single focused Act I rig (no Bank clutter), clean split-horizon Studio header popovers, decluttered 2-bar Combat HUD, auto-fading dialogue toasts, and `Space` DAW preview.
- **Sprint 5 (Audits & Dual Standalone `.exe` Packaging):** Advisor + Game Designer audits, visual inspection of editor & new DAW screenshots, and shipping `dist/kraftwerk.exe` + `dist/kraftwerk_editor.exe` + editable `dist/assets/` configs.

## 5. Post-Demo Expansion (Acts II–V — Scoped After Act I Iteration 2)
Once the Act I Demo validates combat feel, onboarding, and community `.patch.ron` reception:
- Act II (Mauerpark / Kreuzberg DIY + LFO/BBD + Resistor Baron + Minor Pentatonic/Dorian)
- Act III (U-Bahn / Bunker Clubs + 4-op FM/Sidechain + The Monolith + Phrygian/Phrygian Dominant)
- Act IV (Thermal Power Plant + Granular/Freeze/Phase-Bridges + Kira / VOLT-09 + Locrian/In Sen)
- Act V (Euclid Arena 140 BPM Finale + Mastering Chain + Harmonic Minor)
