# KRAFTWERK

**A standalone 2.5D vector synth action-RPG built in Rust, where sound design is combat engineering.**

Players step into the boots of **Aoi Takahashi**, a 20-year-old Tokyo-born aspiring electronic music producer relocating to Berlin with a battered pocket synthesizer, high-impedance headphones, and an obsession with analog waveforms.

---

## Core Pillars

1. **Zero Raster Textures, Analytical GPU Vectors** — SVG-backed vector rigs/tiles and procedural `kurbo` geometry evaluated at runtime via GPU compute (`vello` + `wgpu`), scaling natively to 4K/8K at 120 FPS in <256 MB RAM.
2. **Patch-to-Power & Generative Combat Synthesis** — Live patches on a lock-free `cpal` + `fundsp` synth rack drive deterministic combat stats, Euclidean rhythms, Turing Machine arpeggiators, and TB-303 accent/slide attacks quantized to dark Berlin district scales (Hirajoshi, Phrygian, Locrian, In Sen, Harmonic Minor).
3. **Direct Waveform Geometry Ingestion** — Real-time time-domain and FFT audio telemetry deforms Bézier splines, ground grids, and brutalist equalizer facades directly: every attack is a visual oscilloscope of its exact sound.

---

## Repository & Documentation Map

```text
kraftwerk_game/
├── AGENTS.md                        # Always-on agent rules, studio model roster & invariants
├── README.md                        # This file
├── docs/
│   ├── game-design.md               # Complete GDD: narrative, 5-act arc, Patch-to-Power, Dark Scales, Generative Arps
│   ├── architecture.md              # Rust crate topology, lock-free fixed-rack DSP, 2:1 isometric vello pipeline, MIDI, RON
│   ├── art-bible.md                 # Vector art bible, color tokens, SVG-rig + procedural workflow, reference library
│   ├── roadmap.md                   # Re-baselined 20-week Act I Vertical Slice / Demo plan & locked decision log
│   └── design-review.md             # Game design critique, implementation viability audit & decision record
├── assets/
│   ├── config/                      # External global balance configs (enemies.ron) loaded at startup
│   ├── levels/                      # External RON maps (campaign_act1.ron + studio & stage_01..08 + bside_kotti)
│   ├── patches/                     # External .patch.ron synth cartridges
│   ├── svg/                         # 24 analytical SVG vector rig parts & tiles
│   └── concept_refs/                # Local mirror of canonical Google Drive concept art & model sheets
└── .agents/
    ├── skills/
    │   ├── team-orchestration/      # Multi-model studio delegation & /swarm playbook
    │   ├── concept-to-vector/       # 4-stage Agentic Concept-to-Vector asset workflow
    │   └── reference-animation/     # 4-stage Reference-Driven Animation workflow
    └── plugins/
        └── kraftwerk-studio/        # Typed subagents: concept-artist, game-designer, workhorse, advisor
```

*(Rust Cargo workspace crates: `crates/game_data`, `crates/engine_core`, `crates/synth_dsp`, `crates/anim_rig`, `crates/vector_render`, `crates/app_runner`, `crates/level_editor`.)*

---

## Quick Start — Play Act I & Design Custom Maps

The standalone `dist/` folder ships **both** executables side-by-side with live editable RON config files (`dist/assets/config/enemies.ron` and `dist/assets/levels/*.level.ron`). Saving a map or enemy balance tweak in `kraftwerk_editor.exe` immediately takes effect when launching `kraftwerk.exe` — no recompilation required!

```powershell
# Play standalone Act I (loads live configs from dist/assets/ with embedded fallback):
.\dist\kraftwerk.exe

# Launch a specific custom map directly for instant playtesting:
.\dist\kraftwerk.exe --level .\dist\assets\levels\stage_03_altbau_hinterhof.level.ron

# Launch the standalone 2:1 Isometric + Top-Down Visual Level Editor:
.\dist\kraftwerk_editor.exe

# Or build & launch from Cargo (Release build recommended for locked 120+ FPS):
cargo run -p app_runner --release
cargo run -p level_editor --release

# Run full workspace test suite (65 tests across all 7 crates)
cargo test --workspace

# Run 4K / 120 FPS GPU vector + rain + particles + bloom stress benchmark
cargo run -p vector_render --release --bin perf_bench -- --res 3840x2160 --paths 5000 --frames 60

# Run automated Act I playtest screenshot suite (Main Menu, Bitwig 4-Bar Studio DAW, Synth/Piano Roll, Upgrades, Stages 1/4/8, Custom --level)
cargo run -p app_runner -- --playtest-session target/playtest_v2

# Render headless Level Editor viewport snapshots (2:1 Iso or Top-Down CAD)
cargo run -p level_editor -- --level assets/levels/stage_03_altbau_hinterhof.level.ron --editor-screenshot target/editor_shots/editor_iso_stage3.png
cargo run -p level_editor -- --level assets/levels/stage_08_substation_boss.level.ron --topdown --editor-screenshot target/editor_shots/editor_topdown_stage8.png
```

### Controls (Keyboard + Mouse / Gamepad / Hardware USB-DIN MIDI)
- **Neukölln WG Studio DAW (Between Stages):**
  - **`Space`:** Play / Stop 4-bar beat & synth audition loop
  - **`0` / `` ` ``:** Drums Track (`4-BAR` 64-step overview or `1-BAR` zoom; LMB drag paints, RMB drag erases, Shift+Click cycles velocity, `M`/`S` Mute/Solo, clickable drum audition pads)
  - **`1`–`4`:** Switch to Synth Track (`1 SUB`, `2 LEAD`, `3 PAD`, `4 PERC`) — 4-Beat × 2-Octave Dark-Scale Piano Roll (clickable scale keys, LMB paint, RMB erase, Shift+LMB accent, Euclidean pulse generator) + Bitwig-style Base Synth Device Strip (`OSC1/OSC2`, 9 rotary knobs incl. `LFO RATE`, Filter/ADSR curves, Presets & Base64 Share)
  - **`T`:** Fire Soundcheck Test Pulse at the holographic dummy | **`B`:** Hide / Show Studio DAW
- **Combat Stages (Stage Lock-In Active):**
  - **`WASD` / Arrows / Left Stick:** Move (screen-aligned 2:1 isometric) | **Mouse / Right Stick:** Aim
  - **`RMB` / `1`:** Slot 1 — `SUB` | **`LMB` / `2`:** Slot 2 — `LEAD` | **`Q` / `3`:** Slot 3 — `PAD` | **`E` / `Shift` / `4`:** Slot 4 — `PERC` (Active Parry & Heat Vent)
  - **`Space`:** Tempo-Synced Dash | **`R`:** Half-Time Drop Overload (at 100% Resonance) | **`Esc`:** Pause | **`F11`:** Fullscreen

---

## Multi-Model Agent Studio Setup

| Role | Model | Focus |
| :--- | :--- | :--- |
| **Coordinator** | Neon (High) | Orchestration, milestone integration, user gates, doc hygiene |
| **Concept Artist** | Neon (High) | Art Bible enforcement, concept generation & visual parity diffs |
| **Game Designer** | Neon (Extra High) | Systems design, Patch-to-Power balance, Dark Scales/Arps, boss & narrative design |
| **Workhorse** | Neon (Medium) | Rust implementation, vector geometry, SVG rigs, RON data, tests, preview builds |
| **Advisor** | Carbon (High) | Hard problems: lock-free DSP, GPU compute bottlenecks, 2:1 isometric math, ECS determinism |

> **Tip:** Start a `/swarm` (or `/teamwork`) session when you want workers explicitly pinned to each exact model above in parallel.

---

## Source Material

- **Original Google Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)
- **Canonical Concept Art Folder (Google Drive):** [KRAFTWERK — Concept Art References](https://drive.google.com/drive/folders/12Kp1exbS66rD1Hx0Qc6lB5EyH8YUJWas)
- **GitHub Backup:** [khuzul2/kraftwerk-game](https://github.com/khuzul2/kraftwerk-game)
