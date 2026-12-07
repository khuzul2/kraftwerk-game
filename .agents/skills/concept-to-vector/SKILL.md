---
name: concept-to-vector
description: >-
  Mandatory 4-stage Agentic Concept-to-Vector Asset Workflow for KRAFTWERK.
  Use before implementing SVG-backed or procedural Rust (kurbo/vello) geometry
  for any new character, enemy, boss, prop, UI skin, or 2:1 isometric environment.
---

# Agentic Concept-to-Vector Asset Workflow

Never write procedural Rust vector primitives "code-first" for a new visual asset. Every asset must pass through all four stages.

## Prerequisites

1. Read [docs/art-bible.md](../../../docs/art-bible.md) for ink weights, two-tone hard cel-shading, permitted vector neon gradients, color tokens, and 2:1 isometric layering rules.
2. Check local canonical references in `assets/concept_refs/` (mirrored from Google Drive).

## Stage 1 — Reference-Conditioned Concept Generation (`concept-artist`)

- Select the relevant anchor sheets from `assets/concept_refs/` (e.g., `04_ModelSheet_Aoi...` for characters, `05_ModelSheet_Enemy...` for enemies, `06_EnvRef...` / `07_EnvRef...` for environments).
- Invoke `image-generator` conditioned on those references and the Art Bible rules:
  - Strict two-tone hard cel-shading on characters & architecture (clean vector linear/radial gradients allowed only for neon light cones and emissive spill).
  - Deep obsidian ink hierarchy (`#0B0D14` primary, `#151926` secondary).
  - Approved palette tokens (`#121624`, `#2A3040`, `#00F5D4`, `#FF2A85`, `#FF9E2C`, etc.).
  - Standardized **2:1 Isometric / 30° Axonometric** projection matching `05` & `06`.

## Stage 2 — Multi-Variation Exploration & User Selection Gate (`concept-artist` + `coordinator`)

- Produce **3–4 distinct concept variations** exploring silhouette readability, architectural massing, or audio-reactive motifs.
- Present all candidates to the user.
- **HARD GATE:** Do NOT author SVG rigs or Rust geometry code until the user selects candidate(s) or gives explicit approval/refinements.

## Stage 3 — Analytical Vector Implementation (SVG Rig/Tile + Procedural `kurbo` / `vello`) (`workhorse`)

- Translate the approved concept into zero-raster analytical vector assets inside `crates/vector_render` (and Verlet/IK rigs in `crates/anim_rig` if animated):
  - **SVG-backed vector rigs & modular tiles** (ingested via `usvg`/`vello_svg`) for expressive character parts, expressions, and ornate Berlin facades.
  - **Pure procedural Rust `kurbo::BezPath`** for waveforms, Static Glitches, equalizer columns, floor grids, and VFX.
- Implement:
  - Tapered ink contours (`2.5–3.5px` tapering to `0.4px`), two-tone hard cel-shadow offset bands, and emissive routing to the `wgpu` screen-space bloom pass.
  - Proper 64-bit depth sorting keys (`RenderLayer | DepthQuantizedY | SubOrderInLayer`).

## Stage 4 — Visual Diff & Iterative Parity Loop (`workhorse` + `concept-artist`)

1. Render an offscreen headless snapshot via the preview harness:
   ```bash
   cargo run -p vector_render --bin asset_preview -- --asset <id> --out preview.png
   ```
2. Visually inspect `preview.png` alongside the approved Stage 2 concept image using `read_file`.
3. Verify silhouette proportions, ink weight hierarchy, cel-shadow crispness, color token accuracy, and 2:1 isometric camera angle.
4. Iterate on SVG paths, curves, tapers, and offsets until parity is achieved. Save approved reference metadata alongside the asset definition.
