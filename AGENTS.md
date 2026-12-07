# KRAFTWERK — Agent Operating Manual & Workspace Rules

> **Project:** *KRAFTWERK* — 2.5D Procedural Vector Synth Action-RPG in Rust (`wgpu` + `vello` + `bevy_ecs` + `fundsp` + `cpal`).
> **Original Concept Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Documentation System (Source of Truth)

Always read the relevant document before modifying game design, engine architecture, visual assets, or animation rigs, and keep them synchronized when decisions change:

| Document | Scope |
| :--- | :--- |
| [README.md](README.md) | Project overview, directory layout, and quick links |
| [docs/game-design.md](docs/game-design.md) | Full GDD: core thesis, 5-act Berlin campaign, Patch-to-Power + Signal Budget, Dark Scale Architecture, Generative Arpeggiator/Euclidean/Turing firing engine, BPM & Half-Time Drop, enemy counterplay roster |
| [docs/architecture.md](docs/architecture.md) | Rust Cargo workspace topology, fixed-topology lock-free audio, deterministic sim vs. visual audio telemetry split, 2:1 isometric projection, SVG-backed `vello` vector rigs, GPU bloom, MIDI, `.patch.ron` |
| [docs/art-bible.md](docs/art-bible.md) | Procedural & SVG-backed Vector Art Bible, color tokens, ink hierarchy, permitted vector neon gradients, character/enemy vector sheets, concept reference library, agentic art & animation workflows |
| [docs/roadmap.md](docs/roadmap.md) | Re-baselined 20-week Act I Vertical Slice / Demo roadmap, engineering verification gates, and locked ADR/GDD decision log |
| [docs/design-review.md](docs/design-review.md) | Historical game designer critique, viability audit, and approved decision record |

---

## 2. Multi-Model Team & Delegation Policy

This project operates with a **five-role, multi-model studio roster**. Whenever coordinating multi-agent work (especially in `/swarm` / `/teamwork` sessions), enforce these exact role-to-model assignments:

| Role | Assigned Model | Responsibility | Default Workspace Mode |
| :--- | :--- | :--- | :--- |
| **Coordinator** (lead) | **Neon (High)** | Primary session lead. Orchestrates milestones, decomposes tasks, enforces user approval gates, integrates changes, keeps docs and ADRs synchronized. | `inherit` |
| **Concept Artist** (`concept-artist`) | **Neon (High)** | Visual direction, Art Bible enforcement, Stage 1–2 reference-conditioned concept generation (anchored on `assets/concept_refs/`), and Stage 4 headless visual-diff parity checks. | `inherit` |
| **Game Designer** (`game-designer`) | **Neon (Extra High)** | Deep systems design, Patch-to-Power economy & combat feel, Dark Scale & generative arp design, enemy/boss mechanics, onboarding, narrative pacing, and balance specs. | `inherit` |
| **Workhorse** (`workhorse`) | **Neon (Medium)** | High-throughput scoped implementation: Rust crate code, `kurbo`/`vello` vector geometry & SVG rig ingestion, `anim_rig` curves, RON data files, unit/integration tests, and running headless preview harnesses. | `share` (when editing in parallel) |
| **Advisor** (`advisor`) | **Carbon (High)** | Escalation & second-opinion specialist for tough tasks: real-time lock-free audio/DSP safety, `wgpu`/`vello` GPU performance cliffs, 2:1 isometric math/depth sorting, ECS determinism, or stubborn bugs. | `inherit` |

### Delegation Rules

1. **In `/swarm` or `/teamwork` sessions:**
   - First call `swarm(action="models")` to verify exact model display names available in the environment, then spawn workers with `swarm(action="add", name=..., model=...)` matching the table above (`Neon (High)`, `Neon (Extra High)`, `Neon (Medium)`, `Carbon (High)`).
   - Never start a swarm unprompted outside an active `/swarm` or `/teamwork` session.
   - See `.agents/skills/team-orchestration/SKILL.md` for ready-to-use worker briefs and handoff protocols.
2. **In standard single-session conversations (non-swarm):**
   - You act as **Coordinator** (`Neon (High)`).
   - Delegate scoped specialist roles to the workspace subagents bundled in `.agents/plugins/kraftwerk-studio/agents/` (`concept-artist`, `game-designer`, `workhorse`, `advisor`).
   - *Platform note:* Standard `invoke_subagent` exposes coarse model tiers (`inherit`, `pro`, `flash`, `flash_lite`) rather than exact named models. Map `game-designer` and `advisor` to `pro` (or `inherit`), `concept-artist` to `inherit`, and `workhorse` to `flash` — or recommend `/swarm` when strict pinning to `Neon (Extra High)` / `Neon (Medium)` / `Carbon (High)` is desired.
3. **Escalation trigger for Advisor (`Carbon (High)`):**
   - Automatically consult `advisor` before committing to architecture changes affecting: (a) the lock-free `cpal` real-time audio thread, (b) `vello`/`wgpu` compute submission budgets at 4K/120 FPS, (c) deterministic 120 Hz fixed-step simulation & replay invariants, or (d) any bug/blocker that survives 2 failed fix attempts.

---

## 3. Non-Negotiable Engineering & Craft Invariants

1. **Zero Raster Textures, Zero Bitmaps:** Every runtime visual is analytical vector geometry (`kurbo::BezPath`) rendered via `vello` + `wgpu` compute — authored either as clean layered SVGs ingested into `vello`/`kurbo` rigs & tiles, or generated procedurally in Rust (waveforms, Static Glitches, equalizer facades, ground grids, VFX). Never introduce raster sprite sheets or bitmap gameplay textures.
2. **Hard Real-Time Audio Safety (`crates/synth_dsp`):** Fixed-topology pre-allocated polyphonic rack per slot. Zero heap allocations (`malloc`/`free`/re-allocating `Vec`s), zero mutexes, zero syscalls, and zero panics inside the `cpal` audio callback. Communicate strictly via lock-free SPSC queues (`rtrb`) and wait-free `triple_buffer` telemetry.
3. **Strict Determinism Split (`120 Hz` Sim vs. Live Audio Visuals):** Gameplay physics, hitboxes, generative rhythm/arp timing, wind-up, and stagger run deterministically in 8.33 ms ticks from `.patch.ron` parameters and deterministic envelope/LFO/sequencer state. Live `triple_buffer` audio waveform & FFT frames drive **visual deformation, glow, floor ripples, and architectural equalizers only** — never physics hitboxes.
4. **2:1 Isometric Projection & Hard Cel-Shading:** Standardize on **2:1 Isometric / 30° Axonometric** projection matching `assets/concept_refs/05` & `06`. Use two-tone hard cel-shading on characters/architecture; clean vector linear/radial gradients are permitted only for neon light cones and emissive spill, plus a fast `wgpu` screen-space bloom pass.
5. **Concept-First Visual Gate:** Never author new visual assets (SVG rig parts or procedural Rust modules) without running the 4-stage **Agentic Concept-to-Vector Workflow** (`.agents/skills/concept-to-vector/SKILL.md`), including the user selection gate and headless `asset_preview` parity check.
6. **Reference-Driven Animation Gate:** Never write procedural motion in `crates/anim_rig` from guesswork. Follow the 4-stage **Reference-Driven Agentic Animation Workflow** (`.agents/skills/reference-animation/SKILL.md`), documenting timing notes and verifying exported multi-frame strips.

---

## 4. Git & GitHub Backup Workflow

- **Repository:** `https://github.com/khuzul2/kraftwerk-game` (remote `origin`, default branch `main`, GitHub account `khuzul2`).
- **Local-First Backup Policy:** Work primarily locally with clean, logical commits on `main` (or short-lived feature branches for risky experiments). Push to `origin/main` as a backup after major milestones, doc/architecture updates, or whenever the user asks to sync/backup.
- **Safety Rules:** Never force-push (`--force`), never rewrite already-pushed history without explicit user approval, and never commit build outputs (`/target/`), temporary preview renders, or secrets.
