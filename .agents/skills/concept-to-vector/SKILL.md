---
name: concept-to-vector
description: >-
  Mandatory 4-stage Agentic Concept-to-Vector Asset Workflow for KINETIC PATCH.
  Use before implementing procedural Rust (kurbo/vello) geometry for any new
  character, enemy, boss, prop, UI skin, or 2.5D environment.
---

# Agentic Concept-to-Vector Asset Workflow

Never write procedural Rust vector primitives "code-first" for a new visual asset. Every asset must pass through all four stages.

## Prerequisites

1. Read [docs/art-bible.md](../../../docs/art-bible.md) for ink weights, strict two-tone hard cel-shading, color tokens, and 2.5D layering rules.
2. Check local canonical references in `assets/concept_refs/` (mirrored from Google Drive).

## Stage 1 — Reference-Conditioned Concept Generation (`concept-artist`)

- Select the relevant anchor sheets from `assets/concept_refs/` (e.g., `04_ModelSheet_Aoi...` for characters, `05_ModelSheet_Enemy...` for enemies, `06_EnvRef...` / `07_EnvRef...` for environments).
- Invoke `image-generator` conditioned on those references and the Art Bible rules:
  - Strict two-tone hard cel-shading (NO soft airbrush gradients, NO blurred drop-shadows).
  - Deep obsidian ink hierarchy (`#0B0D14` primary, `#151926` secondary).
  - Approved palette tokens (`#121624`, `#2A3040`, `#00F5D4`, `#FF2A85`, `#FF9E2C`, etc.).
  - Correct 2.5D projection (30° tilted RPG ground plane or 45° / 0.5 Cavalier oblique facades).

## Stage 2 — Multi-Variation Exploration & User Selection Gate (`concept-artist` + `coordinator`)

- Produce **3–4 distinct concept variations** exploring silhouette readability, architectural massing, or audio-reactive motifs.
- Present all candidates to the user.
- **HARD GATE:** Do NOT write Rust geometry code until the user selects candidate(s) or gives explicit approval/refinements.

## Stage 3 — Procedural Vector Implementation (`workhorse`)

- Translate the approved concept into deterministic Rust modules (`kurbo::BezPath` + `vello`) inside `crates/vector_render` (and Verlet/IK rigs in `crates/anim_rig` if animated).
- Implement:
  - Closed-contour offset polygons for tapered ink lines (`2.5–3.5px` tapering to `0.4px`).
  - Two-tone hard cel-shadow offset bands along the scene light vector.
  - Diegetic audio-reactive outlines (`#00F5D4` / `#FF2A85` + 3.0× additive bloom stroke).
  - Proper 64-bit depth sorting keys (`RenderLayer | DepthQuantizedZ | SubOrderInLayer`).

## Stage 4 — Visual Diff & Iterative Parity Loop (`workhorse` + `concept-artist`)

1. Render an offscreen headless snapshot via the preview harness:
   ```bash
   cargo run -p vector_render --bin asset_preview -- --asset <id> --out preview.png
   ```
2. Visually inspect `preview.png` alongside the approved Stage 2 concept image using `read_file`.
3. Verify silhouette proportions, ink weight hierarchy, cel-shadow crispness, color token accuracy, and 2.5D camera angle.
4. Iterate on curves, tapers, and offsets until parity is achieved. Save approved reference metadata alongside the asset definition.
