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
│   └── concept_refs/                # Local mirror of canonical Google Drive concept art & model sheets
└── .agents/
    ├── skills/
    │   ├── team-orchestration/      # Multi-model studio delegation & /swarm playbook
    │   ├── concept-to-vector/       # 4-stage Agentic Concept-to-Vector asset workflow
    │   └── reference-animation/     # 4-stage Reference-Driven Animation workflow
    └── plugins/
        └── kraftwerk-studio/        # Typed subagents: concept-artist, game-designer, workhorse, advisor
```

*(Rust Cargo workspace crates: `crates/game_data`, `crates/engine_core`, `crates/synth_dsp`, `crates/anim_rig`, `crates/vector_render`, `crates/app_runner`.)*

---

## Quick Start — Play Act I

```powershell
# Run standalone playable Act I directly:
.\dist\kraftwerk.exe

# Or build & launch from Cargo (Release build recommended for locked 120+ FPS):
cargo run -p app_runner --release

# Run full workspace test suite (47 tests: 8-stage progression, Beat Headroom, Piano Roll, zero-alloc 11-drum DSP, 10k-tick determinism, IK/Verlet, 24 SVGs)
cargo test --workspace

# Run 4K / 120 FPS GPU vector + rain + particles + bloom stress benchmark
cargo run -p vector_render --release --bin perf_bench -- --res 3840x2160 --paths 5000 --frames 60

# Run full 10-screenshot automated Act I playtest session (Main Menu, Settings, Studio Drum Machine, Rotary Knobs + Piano Roll, Stages 1/4/5/8, Pause, S-Rank)
cargo run -p app_runner -- --playtest-session target/playtest_shots

# Render headless asset or animation contact-sheet PNG previews
cargo run -p vector_render --bin asset_preview -- --asset stage8_boss --width 1280 --height 720 --out preview.png
cargo run -p vector_render --bin asset_preview -- --asset aoi --anim run --frames 12 --out anim_strip.png
```

### Controls (Keyboard + Mouse / Gamepad / Hardware USB-DIN MIDI)
- **`WASD` / Arrows / Left Stick:** Move (screen-aligned 2:1 isometric)
- **Mouse / Right Stick:** Aim on isometric ground plane
- **`LMB` / `2` / `J`:** Slot 2 — `LEAD / ARP` (Euclidean + Turing + TB-303 slide slicer)
- **`RMB` / `1` / `K`:** Slot 1 — `SUB / BASS` (Heavy breaker / Noise-Gate charge cannon)
- **`Q` / `3`:** Slot 3 — `PAD / TEXTURE` (Time-dilation & regen field dome)
- **`E` / `Shift` / `4`:** Slot 4 — `PERC / TRIGGER` (Active parry & Voice Heat vent — works even when overheated!)
- **`Space`:** Tempo-Synced Dash | **`R`:** Half-Time Drop Overload (at 100% Crowd Resonance)
- **`Tab`:** Cycle Rack Banks (`1/2/3`) | **`[` / `]` / Wheel:** Live Macro Cutoff | **`-` / `=`:** Live Macro Overdrive
- **`B`:** Toggle Two-Layer Synth Workbench (`Macro Mode` + `Eurorack Patch Bay` + Base64 `.patch.ron` import/export) | **`T`:** Fire Soundcheck Test Pulse | **`F` / `Enter`:** Interact / Portals | **`F11`:** Fullscreen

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
