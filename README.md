# KINETIC PATCH

**A standalone 2.5D procedural vector synth action-RPG built in Rust, where sound design is combat engineering.**

Players step into the boots of **Aoi Takahashi**, a 20-year-old Tokyo-born aspiring electronic music producer relocating to Berlin with a battered pocket synthesizer, high-impedance headphones, and an obsession with analog waveforms.

---

## Core Pillars

1. **Zero Raster Textures, Zero Sprites** — Analytical curves evaluated at runtime via GPU compute (`vello` + `wgpu`), scaling natively to 4K/8K at 120 FPS in <256 MB RAM.
2. **Bi-Directional DSP-Physics Coupling** — Live patches running on a lock-free `cpal` + `fundsp` audio thread directly govern hitboxes, wind-up timing, knockback, and armor penetration.
3. **Direct Waveform Geometry Ingestion** — Real-time time-domain and FFT telemetry deforms Bézier splines directly: every attack is a visual oscilloscope of its exact sound.

---

## Repository & Documentation Map

```text
kraftwerk_game/
├── AGENTS.md                        # Always-on agent rules, studio model roster & invariants
├── README.md                        # This file
├── docs/
│   ├── game-design.md               # Complete GDD: narrative, 5-act arc, Patch-to-Power, combat math
│   ├── architecture.md              # Rust crate topology, lock-free threading, 2.5D vector pipeline, MIDI, RON
│   ├── art-bible.md                 # Vector art bible, color tokens, character/enemy sheets, visual workflows
│   ├── roadmap.md                   # 20-week phased milestones & decision tracker
│   └── design-review.md             # Game design critique, implementation viability analysis & proposals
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

*(Future Rust Cargo workspace crates: `crates/engine_core`, `crates/synth_dsp`, `crates/vector_render`, `crates/anim_rig`, `crates/game_data`, `crates/app_runner`.)*

---

## Multi-Model Agent Studio Setup

| Role | Model | Focus |
| :--- | :--- | :--- |
| **Coordinator** | Neon (High) | Orchestration, milestone integration, user gates, doc hygiene |
| **Concept Artist** | Neon (High) | Art Bible enforcement, concept generation & visual parity diffs |
| **Game Designer** | Neon (Extra High) | Systems design, Patch-to-Power balance, pacing, boss & narrative design |
| **Workhorse** | Neon (Medium) | Rust implementation, vector geometry, RON data, tests, preview builds |
| **Advisor** | Carbon (High) | Hard problems: lock-free DSP, GPU compute bottlenecks, 2.5D math, ECS architecture |

> **Tip:** Start a `/swarm` (or `/teamwork`) session when you want workers explicitly pinned to each exact model above in parallel.

---

## Source Material

- **Original Google Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)
- **Canonical Concept Art Folder (Google Drive):** [KINETIC PATCH — Concept Art References](https://drive.google.com/drive/folders/12Kp1exbS66rD1Hx0Qc6lB5EyH8YUJWas)
