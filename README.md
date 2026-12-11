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

# Run full workspace test suite (87 tests across all 7 crates)
cargo test --workspace

# Run 4K / 120 FPS GPU vector + rain + particles + bloom stress benchmark
cargo run -p vector_render --release --bin perf_bench -- --res 3840x2160 --paths 5000 --frames 60

# Run automated Iteration 3 playtest screenshot suite (5-Act Menu, Fixed 2D Studio, Bitwig 4-Bar DAW, Stage Corkboard + Spectrum Monitor, Anechoic Chamber, Stages 1/4/6/8)
cargo run -p app_runner -- --playtest-session target/playtest_v3

# Render headless 2.5D Side-Scrolling & Ortho CAD Level Editor snapshots
cargo run -p level_editor -- --level assets/levels/anechoic_chamber.level.ron --editor-screenshot target/iter3_previews/editor_sidescroll_anechoic.png
cargo run -p level_editor -- --level assets/levels/anechoic_chamber.level.ron --cad --editor-screenshot target/iter3_previews/editor_cad_anechoic.png
```

### Controls (Keyboard + Mouse / Gamepad / Hardware USB-DIN MIDI)
- **Fixed 2D Illustrated Studio Hub (Between Stages):**
  - Click any room hardware station directly: **Lead Synth (`1`)**, **Bass Synth (`2`)**, **Pad Synth (`3`)**, **4-Bar Drum Machine (`4`)**, **Studio Monitors** (live 3-Band Spectrum Preview), **Stage Corkboard** (Stages 1–8 sequential unlocks), **Upgrades Rack**, or the **Anechoic Chamber** door.
  - Inside the Bitwig/Ableton DAW drawer: **`Space`** Play/Stop preview · **`0`/`` ` ``** Drums (4-Bar 64-step / 1-Bar zoom, click-drag velocity painting, Mute/Solo) · **`1`–`4`** Synths (`1 Lead`, `2 Bass`, `3 Pads`, `4 Parry`) · **`B`** Hide/Show DAW.
- **Anechoic Chamber & 2.5D Side-Scrolling Stages (*Gris*-Inspired Traversal & Live Mixing):**
  - **`A` / `D` (or Left/Right):** Fluid momentum run
  - **`Space`:** Variable Jump (Coyote Time + Jump Buffer) · **`Space → Space` mid-air:** **On-Beat Double Jump** (executes only when timed on-beat!) · Hold mid-air with `3` Pads ON for **Slow-Fall Glide**
  - **`W` / `S`:** Climb **Ladders** up/down · **Ledge Grab & Fluid Vault** (`W`/`Space`) · **`S + Space`** Drop through one-way ledges · **`S` mid-air (`2` Bass ON):** **Bass Fast-Fall Slam** (shatters brittle grates!)
  - **`Shift`:** Momentum-conserving Dash (`70%` velocity carry)
  - **`LMB` / `J`:** `1` Lead Weapon Fire | **`RMB` / `K`:** `2` Bass Guard / Saw Projectile Reflect | **`Q`:** `3` Pad Cast | **`E`:** `4` Active Parry & Heat Vent | **`R`:** Half-Time Drop Overload
  - **`1`–`8` (or `Z/X/C/V` / Gamepad D-Pad):** Live Sound Channel Activators (`1 Lead`, `2 Bass`, `3 Pads`, `4 Beat`, `5–8` reserved for Acts II–V) — balance `LOW / MID / HIGH / SUM` into **Mastered Flow** or charge **THE DROP**!
  - **`B` (Anechoic Chamber only):** Hot-Edit DAW live | **`Esc`:** Pause | **`F11`:** Fullscreen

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
