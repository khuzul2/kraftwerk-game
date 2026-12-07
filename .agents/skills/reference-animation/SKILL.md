---
name: reference-animation
description: >-
  Mandatory 4-stage Reference-Driven Agentic Animation Workflow for KRAFTWERK.
  Use before implementing or refining any character action, traversal cycle,
  combat combo, enemy telegraph, or cutscene motion in crates/anim_rig.
---

# Reference-Driven Agentic Animation Workflow

Never author procedural animation curves from guesswork. Ground every motion state in real-world kinematics and craft animation timing.

## Stage 1 — Motion Reference Discovery

- Search for and collect video/visual motion references matching the target action:
  - Optical motion-capture clips, sakuga anime action cuts, film scenes, or live-action movement (DJing, hardware synth patching, sprinting, martial arts strikes, heavy impact recoil).
- Record reference provenance (source title/link/clip notes).

## Stage 2 — Frame-by-Frame Kinematic & Timing Analysis

Break down the reference into concrete quantitative notes before coding:
- **Timing & Spacing:** Anticipation frames, active contact frames, smear frames, hit-stop holds, recovery windows, and easing curves (mapped to 120 Hz ticks / BPM subdivisions).
- **Weight & Center of Mass:** Hip/pelvis arcs, foot-plant lock windows, shoulder-to-hip counter-rotation, impact recoil transfer.
- **Secondary Motion & Follow-Through:** Phase delay, arc overlap, and spring damping for Aoi's 3 hair chains, oversized MA-1 jacket, headphone cable, and 2 hip synth patch cords.
- **Staging & Silhouette Clarity:** Line-of-action curvature and unambiguous readability at the 2:1 isometric / 30° axonometric camera angle.

## Stage 3 — Procedural Rig Translation (`workhorse` in `crates/anim_rig`)

- Encode the breakdown into deterministic procedural curves, 2-bone analytic IK targets, foot-locking constraints, and Verlet spring-damper parameter schedules aligned to the 120 Hz tick and master BPM clock.
- Document concise keyframe timing notes and reference provenance directly in code comments or RON metadata so future refactors preserve physicality.

## Stage 4 — Motion Strip Verification & Parity Loop (`workhorse` + `concept-artist`)

1. Export a headless multi-frame contact sheet:
   ```bash
   cargo run -p vector_render --bin asset_preview -- --asset <id> --anim <state> --frames 24 --out anim_strip.png
   ```
2. Visually inspect `anim_strip.png` via `read_file` against the Stage 2 kinematic breakdown and source reference.
3. Check weight transfer, anticipation readability, foot sliding, secondary follow-through, and hit-stop punch.
4. Iterate until the motion reads as natural, weighty, and expressive.
