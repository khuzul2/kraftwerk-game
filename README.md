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

*(Rust Cargo workspace crates to be scaffolded in Milestone 1: `crates/engine_core`, `crates/synth_dsp`, `crates/vector_render`, `crates/anim_rig`, `crates/game_data`, `crates/app_runner`.)*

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
