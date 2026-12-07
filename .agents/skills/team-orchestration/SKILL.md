---
name: team-orchestration
description: >-
  Multi-model studio delegation playbook for KINETIC PATCH. Use when breaking
  down milestones, running a /swarm or /teamwork session, spawning workers with
  specific models (Neon High, Neon Extra High, Neon Medium, Carbon High), or
  deciding when to escalate tough architecture/DSP/GPU problems to the advisor.
---

# KINETIC PATCH — Multi-Model Studio Orchestration

## Roster & Exact Model Assignments

| Role | Roster / Agent Name | Target Model | Scope | Workspace |
| :--- | :--- | :--- | :--- | :--- |
| **Coordinator** | `coordinator` (lead) | **Neon (High)** | Decomposition, integration, doc sync, user gates | `inherit` |
| **Concept Artist** | `concept-artist` | **Neon (High)** | Art Bible enforcement, concept variations, headless visual-diff reviews | `inherit` |
| **Game Designer** | `game-designer` | **Neon (Extra High)** | Combat systems, Patch-to-Power balance, pacing, enemy/boss mechanics, narrative | `inherit` |
| **Workhorse** | `workhorse` (`workhorse-1..N`) | **Neon (Medium)** | Scoped Rust coding, `kurbo`/`vello` paths, `anim_rig`, RON data, tests, preview runs | `share` |
| **Advisor** | `advisor` | **Carbon (High)** | Escalation for lock-free DSP, `wgpu`/`vello` perf, 2.5D projection math, ECS determinism, tough bugs | `inherit` |

## Mode 1: `/swarm` or `/teamwork` Sessions (Exact Model Pinning)

> **Guardrail:** Only invoke the `swarm` tool when the user has explicitly invoked `/swarm` or `/teamwork` or a swarm is already active.

1. Run `swarm(action="models")` first to verify the exact display names exposed by the host for:
   - `Neon (High)`
   - `Neon (Extra High)`
   - `Neon (Medium)`
   - `Carbon (High)`
2. Confirm the coordinator is running on `Neon (High)` (or switch via `swarm(action="model", ...)` if requested).
3. Spawn only the roles needed for the current milestone using `swarm(action="add", ...)`:
   - **Game Designer:** `name="game-designer"`, `model="<Neon Extra High>"`, `workspace="inherit"` — brief points to `docs/game-design.md`, `docs/design-review.md`, and the specific design question or balance spec to produce.
   - **Concept Artist:** `name="concept-artist"`, `model="<Neon High>"`, `workspace="inherit"` — brief points to `docs/art-bible.md`, `assets/concept_refs/`, and `.agents/skills/concept-to-vector/SKILL.md`.
   - **Workhorse(s):** `name="workhorse"`, `model="<Neon Medium>"`, `workspace="share"` (or `tasks=[...]` for parallel crate slices) — brief specifies exact crate, files owned, acceptance tests (`cargo test`, `asset_preview`), and forbids touching unowned crates.
   - **Advisor:** `name="advisor"`, `model="<Carbon High>"`, `workspace="inherit"` — spawn on demand for hard architectural reviews, lock-free real-time audio verification, GPU frame-budget triage, or bugs surviving 2 failed attempts.
4. Before killing any `share`-workspace worker, merge/integrate its edits into the main workspace and run verification (`cargo check` / `cargo test`).

## Mode 2: Standard Single-Session Conversations (`invoke_subagent`)

Outside `/swarm`, use the bundled subagent types from `.agents/plugins/kraftwerk-studio/agents/` (`concept-artist`, `game-designer`, `workhorse`, `advisor`):

- `concept-artist` -> `Model: "inherit"` (Neon High)
- `game-designer` -> `Model: "pro"` (or `"inherit"`; recommend `/swarm` when exact `Neon (Extra High)` pinning is desired)
- `workhorse` -> `Model: "flash"` (or `"inherit"`; recommend `/swarm` for exact `Neon (Medium)` pinning)
- `advisor` -> `Model: "pro"` (recommend `/swarm` for exact `Carbon (High)` pinning)

## Escalation Checklist (When to Call `advisor` / Carbon High)

Always escalate to `advisor` when:
- Designing or modifying `crates/synth_dsp` real-time callback paths (`cpal` / `fundsp` / `rtrb` / `triple_buffer`).
- Investigating `vello` / `wgpu` GPU compute frame times exceeding the 8.33 ms (120 FPS @ 4K) budget.
- Resolving determinism conflicts between 120 Hz fixed-timestep simulation and live audio telemetry.
- Designing 2.5D projection blending, oblique occlusion, or 64-bit radix depth-sort edge cases.
- Any workhorse hits 2 consecutive failed fix attempts on the same bug.
