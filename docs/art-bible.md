# KINETIC PATCH — Procedural Vector Art Bible & Visual Workflows

> **Status:** Initial Baseline Captured from Source Doc  
> **Source:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Procedural Vector Art Bible

All procedural Rust (`vello` + `kurbo`) rendering modules must strictly adhere to the following mathematical ink, lighting, color, and projection rules — with **zero raster textures and zero sprites**.

### Line Weight & Ink Hierarchy

Evaluated as analytical closed-contour offset paths (`kurbo::BezPath`) with velocity-scaled quadratic endpoint tapering:

| Layer / Element | Stroke Width | Color / Behavior |
| :--- | :--- | :--- |
| **Primary Silhouettes & Interactive Props** | `2.5px – 3.5px` (tapering to `0.4px` at motion termination points) | `#0B0D14` (Deep Obsidian Ink) |
| **Secondary Details & Seams** | `1.2px – 1.8px` | `#151926` (Clothing folds, hair separation strands, concrete panel joints) |
| **Distant Parallax Layers** | `0.6px – 1.0px` | Exponentially attenuated by camera Z-depth fog equations |
| **Diegetic Audio Outlines & Waveforms** | `1.5px – 4.0px` core stroke | `#00F5D4` (Electric Cyan) or `#FF2A85` (Acid Magenta) + additive secondary bloom stroke (`3.0×` width, alpha `0.25–0.45`) |

*Audio Transient Modulation:* High-energy percussion impulses dynamically widen stroke bounds by up to **300%** for 2–3 frames.

### Cel-Shading & Color Palette Specification

All surfaces use **strict two-tone hard cel-shading**: a base fill plus one crisp geometric shadow band offset along the dominant scene light vector. **Soft airbrush gradients and blurred drop-shadows are strictly prohibited.**

| Token | Primary Hex | Secondary / Shadow / Highlight | Usage |
| :--- | :--- | :--- | :--- |
| `INK_PRIMARY` | `#0B0D14` | — | Primary silhouette contours |
| `INK_SECONDARY` | `#151926` | — | Folds, hair separation, architectural panel joints |
| `BG_NIGHT_SLATE` | `#121624` | — | Berlin twilight sky, wet asphalt ground base |
| `CONCRETE_BRUTAL` | `#2A3040` | Shadow `#1B202C` | Altbau brickwork, concrete bunker slabs, industrial columns |
| `AOI_JACKET_OLIVE` | `#2F3A36` | Shadow `#1D2422` | Oversized MA-1 flight jacket body |
| `AOI_HAIR_INDIGO` | `#241E42` | Highlight `#4B3F82` | Asymmetrical bob haircut |
| `NEON_CYAN_OSC` | `#00F5D4` | — | Sub/lead oscilloscope trails, HUD telemetry, Späti exterior neon |
| `ACID_MAGENTA` | `#FF2A85` | — | High-resonance critical slashes, overdrive distortion, club strobes |
| `SODIUM_AMBER` | `#FF9E2C` | — | Streetlights, vacuum tube filaments, industrial transformer glows |

### 2.5D Environmental Layering Rules

Scenes are composed across three geometric depth planes:

1. **Far Parallax (`z = 200..500`):** Skyline vector silhouettes (Fernsehturm, gasometers, construction cranes) with reduced contrast and thin `0.6px` hairlines.
2. **Midground Architecture (`z = 40..180`):** Oblique Cavalier/Cabinet extruded architecture (**45° extrusion angle, 0.5 depth factor**) featuring procedural window arrays, vector graffiti tags, and vertical graphic equalizer columns.
3. **Playable Ground Plane (`z = 0`):** **30° tilted RPG ground perspective** with wet-puddle planar reflections (inverted alpha-clipped duplicates of overhead vector lights) and dynamic vertex displacement driven by sub-bass audio buffers.

---

## 2. Character & Enemy Vector Sheet Specifications

### Protagonist — Aoi Takahashi
- **Proportions:** 6.5 heads tall anime athletic build.
- **Hair:** Asymmetrical dark indigo bob cut (`#241E42` / `#4B3F82`) driven by **3 Verlet spring-mass dynamic chains**.
- **Outerwear:** Oversized olive MA-1 flight jacket (`#2F3A36` / `#1D2422`) with glowing `#00F5D4` oscilloscope traces embroidered into the collar and cuffs.
- **Gear:** High-impedance open-back monitor headphones around her neck; modular pocket synth holstered at her right hip with **2 loose patch cables** swinging with Verlet physics.
- **Lower Body:** High-mobility cargo shorts, dark thigh-high knit socks, chunky technical sneakers.
- **Canonical Facial Expression Presets (5):** Focused, Ecstatic, Surprised, Exhausted, Smug/Determined.

### Enemy Archetype 1 — Ground Hum (Acts I–II)
- **Silhouette:** Low-profile hovering electrical transformer drone; heavy cast-iron cylindrical housing with exposed copper inductor coils.
- **VFX & Combat Read:** Emits pulsing concentric `#FF9E2C` sine-wave rings expanding outward across the ground plane to create radial kinetic knockback zones.

### Enemy Archetype 2 — Static Glitch (Acts I–IV)
- **Silhouette:** Unstable, erratic humanoid made of horizontally jittering scanline slices and sharp triangular noise shards in `#FF2A85`.
- **VFX & Combat Read:** Flickering CRT scanline eye slits; teleports instantaneously between discrete vector coordinates on sixteenth-note musical ticks.

### Enemy Archetype 3 — Club Bouncer / Sub-Golem (Acts III–V)
- **Silhouette:** 9-foot-tall brutalist golem constructed from reinforced concrete bunker chunks and dual 18-inch front-loaded sub-bass speaker cabinets embedded in its chest.
- **VFX & Combat Read:** Projects wide, opaque `#00F5D4` square-wave barrier shields that absorb attacks unless staggered by overdriven low-frequency square hits.

---

## 3. Canonical Concept Art & Visual Reference Library

- **Google Drive Master Folder:** [KINETIC PATCH — Concept Art References](https://drive.google.com/drive/folders/12Kp1exbS66rD1Hx0Qc6lB5EyH8YUJWas)
- **Local Repository Mirror:** `assets/concept_refs/`

| # | Asset Name | Category | Google Drive Link | Local Mirror Path | Reference Role & Visual Anchor |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 01 | **Act I Key Art: Neukölln Twilight (Aoi & Späti)** | Mood & Lighting Key Art | [Drive File](https://drive.google.com/file/d/1h7OcDufMK4mBf9wQsr0mpAG7VVTZUakU/view) | `assets/concept_refs/01_KeyArt_Act1_Neukoelln_Twilight_Aoi_Spaeti.jpg` | Berlin twilight slate-blue palette, wet cobblestone reflections, Späti cyan/magenta neon contrast, Aoi's silhouette with diegetic jacket oscilloscope trim. |
| 02 | **Act III Key Art: Bunker Club Combat** | Combat & Sakuga VFX Key Art | [Drive File](https://drive.google.com/file/d/1crUz06_sP-gn5n7R7PAnGftrVAAR5jDY/view) | `assets/concept_refs/02_KeyArt_Act3_Bunker_Combat_Waveform_Slash.jpg` | Live sawtooth oscilloscope slash geometry, sub-bass floor-grid deformation rings, dynamic hair/jacket Verlet motion trails, equalizer-embedded concrete pillars. |
| 03 | **Act IV Key Art: Abandoned Thermal Power Plant** | Scale & Atmospheric Depth Key Art | [Drive File](https://drive.google.com/file/d/1GE2AjriWYjPh-A8k47y8rUto8c-WLv-L/view) | `assets/concept_refs/03_KeyArt_Act4_PowerPlant_Granular_Shards.jpg` | Multi-layer Z-depth parallax scale, oblique industrial turbines/catwalks, amber-vs-teal volumetric light shafts, floating crystalline granular synthesis vector shards. |
| 04 | **Character Model Sheet: Aoi Takahashi** | Orthographic Rig & Expression Sheet | [Drive File](https://drive.google.com/file/d/1XEJzMynwTQVJwj9yWrcKBfo_YtBWJeOy/view) | `assets/concept_refs/04_ModelSheet_Aoi_Turnaround_Expressions.jpg` | Canonical front, 3/4 combat, and back turnaround (6.5 heads), costume seams, hip-strapped pocket synth placement, 5 expression presets. |
| 05 | **Enemy Model Sheet: Baseline Archetypes** | 3/4 Isometric Mob Sheet | [Drive File](https://drive.google.com/file/d/1Y9Dfh0ZOxA1Qb9XyPAYlYkhZPJn-eIw3/view) | `assets/concept_refs/05_ModelSheet_Enemy_Archetypes_GroundHum_StaticGlitch_SubGolem.jpg` | Exact silhouette language, hard cel-shading, and waveform VFX for Ground Hum, Static Glitch, and Sub-Golem Bouncer. |
| 06 | **Environment Reference: Act I Neukölln Night Street** | 2.5D Oblique Level Template | [Drive File](https://drive.google.com/file/d/1-ys1nvyd2i8r-AJAmyXewpEMOtf88ssJ/view) | `assets/concept_refs/06_EnvRef_Act1_Neukoelln_Spaeti_Street_25D.jpg` | Character-free orthographic Cavalier/Cabinet oblique reference for Altbau facade extrusion, modular balconies, sodium-amber streetlight cones, planar puddle reflections. |
| 07 | **Environment Reference: Act III Underground Bunker Club** | 2.5D Tilted Arena Template | [Drive File](https://drive.google.com/file/d/1Eg7Me2SNQ_ztqGvDO4dH_GXJy0Z_pudi/view) | `assets/concept_refs/07_EnvRef_Act3_Bunker_Club_Arena_25D.jpg` | Character-free tilted 2.5D concrete arena layout: floor slab grids, vertical FFT LED strips on columns, overhead truss/line-array speaker framing, elevated DJ booth. |

---

## 4. Mandatory Agentic Visual & Animation Workflows

### Agentic Concept-to-Vector Asset Workflow
*(Operationalized in `.agents/skills/concept-to-vector/SKILL.md`)*

1. **Stage 1 — Reference-Conditioned Concept Generation:** Condition `image-generator` on the canonical sheets in `assets/concept_refs/` and the Art Bible rules above before writing any Rust geometry.
2. **Stage 2 — Multi-Variation Exploration & User Selection Gate:** Generate 3–4 distinct candidates (exploring silhouette readability, architectural massing, or audio-reactive motifs). **Implementation is strictly blocked until the user approves candidate(s).**
3. **Stage 3 — Procedural Vector Implementation (`kurbo` / `vello`):** Translate approved proportions, hard shadow planes, tapered ink contours, Verlet chains, and 2.5D projection geometry into deterministic Rust modules.
4. **Stage 4 — Visual Diff & Iterative Parity Loop:** Render headless offscreen PNGs via `cargo run -p vector_render --bin asset_preview -- --asset <id> --out preview.png`, inspect side-by-side against the approved concept, and iterate until look-and-feel parity is reached.

### Reference-Driven Agentic Animation Workflow
*(Operationalized in `.agents/skills/reference-animation/SKILL.md`)*

1. **Stage 1 — Motion Reference Discovery:** Collect video references (mocap, sakuga anime cuts, film, live-action DJing/synth patching/martial arts) before authoring any new animation state in `crates/anim_rig`.
2. **Stage 2 — Frame-by-Frame Kinematic & Timing Analysis:** Extract anticipation/contact/smear/hit-stop/recovery timing & easing, hip/pelvis arcs & foot-plant locks, secondary motion phase delay/damping, and 2.5D silhouette line-of-action.
3. **Stage 3 — Procedural Rig Translation (`anim_rig`):** Encode deterministic procedural curves, 2-bone IK targets, foot-locking constraints, and Verlet spring schedules synced to 120 Hz ticks and master BPM.
4. **Stage 4 — Motion Strip Verification & Parity Loop:** Export contact sheets via `cargo run -p vector_render --bin asset_preview -- --asset <id> --anim <state> --frames 24 --out anim_strip.png`, visually compare against source footage, and iterate. Record concise keyframe timing notes and reference provenance in code comments or RON metadata.
