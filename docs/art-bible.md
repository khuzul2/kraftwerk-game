# KRAFTWERK — Vector Art Bible & Visual Workflows

> **Status:** Updated with Locked Visual Decisions (Rev 1.1 — 2:1 Isometric Standard, SVG-Backed Analytical Rigs, Permitted Vector Neon Gradients, GPU Bloom)  
> **Original Concept Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Vector Art Bible

All visuals in *KRAFTWERK* are evaluated as **analytical vector geometry (`kurbo::BezPath`) rendered by `vello` + `wgpu` compute** — with **zero raster textures and zero sprite sheets**. Assets combine **SVG-authored modular vector rigs & architectural tiles** (for anime anatomy, expressions, and ornate Berlin facades) with **pure procedural Rust `kurbo` geometry** (for live audio waveforms, Static Glitches, equalizer pillars, ground grids, Verlet chains, and VFX).

### Line Weight & Ink Hierarchy

Evaluated as closed-contour offset paths / analytical strokes with velocity-scaled tapering:

| Layer / Element | Stroke Width | Color / Behavior |
| :--- | :--- | :--- |
| **Primary Silhouettes & Interactive Props** | `2.5px – 3.5px` (tapering to `0.4px` at motion tips) | `#0B0D14` (Deep Obsidian Ink) |
| **Secondary Details & Seams** | `1.2px – 1.8px` | `#151926` (Clothing folds, hair strands, Altbau brickwork & panel joints) |
| **Distant Parallax Skyline** | `0.6px – 1.0px` | Attenuated by atmospheric depth fog |
| **Diegetic Audio Outlines & Waveforms** | `1.5px – 4.0px` core stroke | `#00F5D4` (Electric Cyan) or `#FF2A85` (Acid Magenta), routed to the dedicated `wgpu` screen-space emissive bloom pass |

*Audio Transient Modulation:* High-energy percussion impulses and TB-303 Accent steps dynamically widen stroke bounds by **150–300%** for 2–3 frames.

### Cel-Shading, Gradients & Color Palette Specification

- **Surfaces & Characters:** Strict **two-tone hard cel-shading** (base fill + one crisp geometric shadow band offset along the dominant light vector). No painterly airbrush shading or blurred drop-shadows on geometry.
- **Neon Light Cones & Atmospheric Spill (Rev 1.1):** Clean analytical **vector linear/radial gradients** (`vello` native gradient brushes) are explicitly permitted for streetlight cones, Späti neon window spill, puddle fade masks, and emissive core transitions (matching `assets/concept_refs/06_EnvRef...`).

| Token | Primary Hex | Secondary / Shadow / Highlight | Usage |
| :--- | :--- | :--- | :--- |
| `INK_PRIMARY` | `#0B0D14` | — | Primary silhouette contours |
| `INK_SECONDARY` | `#151926` | — | Folds, hair separation, architectural joints |
| `BG_NIGHT_SLATE` | `#121624` | — | Berlin twilight sky, wet asphalt ground base |
| `CONCRETE_BRUTAL` | `#2A3040` | Shadow `#1B202C` | Altbau brickwork, concrete bunker slabs, industrial columns |
| `AOI_JACKET_OLIVE` | `#2F3A36` | Shadow `#1D2422` | Oversized MA-1 flight jacket body |
| `AOI_HAIR_INDIGO` | `#241E42` | Highlight `#4B3F82` | Asymmetrical bob haircut |
| `NEON_CYAN_OSC` | `#00F5D4` | — | Sub/lead oscilloscope trails, HUD telemetry, Späti exterior neon |
| `ACID_MAGENTA` | `#FF2A85` | — | High-resonance critical slashes, overdrive distortion, Static Glitch |
| `SODIUM_AMBER` | `#FF9E2C` | — | Streetlights, vacuum tube filaments, Ground Hum & transformer glows |

### 2:1 Isometric Environmental Layering Rules (Standardized to `05` & `06`)

1. **Far Parallax Skyline:** Silhouette silhouettes (Fernsehturm, gasometers, cranes) with reduced contrast and `0.6px` hairlines.
2. **Playable 2:1 Isometric World:** Unified **2:1 isometric / 30° axonometric orthographic** grid across characters, enemies, Altbau street corners, and bunker arenas. Static building facades and cobblestone chunks are cached as `vello::Scene` fragments, overlaid with dynamic audio-reactive vertical equalizer strips.
3. **Ground Plane & Wet Puddles:** Planar puddle reflections rendered via clipped inverted reflections of overhead neon light paths, plus procedural sub-bass ground-grid ripple displacement.

---

## 2. Character & Enemy Vector Sheet Specifications

### Protagonist — Aoi Takahashi (`SVG-Backed Rig + Procedural Verlet`)
- **Proportions:** 6.5 heads tall anime athletic build (anchored to `04_ModelSheet_Aoi_Turnaround_Expressions.jpg`).
- **Hair:** Asymmetrical dark indigo bob cut (`#241E42` / `#4B3F82`) driven by **3 Verlet spring-mass chains**.
- **Outerwear:** Oversized olive MA-1 flight jacket (`#2F3A36` / `#1D2422`) with glowing `#00F5D4` oscilloscope traces embroidered into the collar, cuffs, and back.
- **Gear:** Open-back monitor headphones around her neck; modular pocket synth holstered at her right hip with **2 loose Verlet patch cables** + diegetic Voice Heat & Polyphony LED bar.
- **Lower Body:** High-mobility cargo shorts, dark thigh-high knit socks, chunky technical sneakers.
- **Canonical Facial Expression Presets (5 SVG Overlays):** Focused, Ecstatic/Performing, Surprised, Exhausted, Smug/Determined.

### Act I Enemy Archetypes (Anchored to `05_ModelSheet_Enemy...`)
1. **Ground Hum:** Low-profile hovering cast-iron radiator/transformer drone with exposed copper inductor coils emitting concentric `#FF9E2C` isometric sine rings.
2. **Static Glitch:** Purely procedural erratic humanoid built from horizontally jittering `#FF2A85` scanline slices and sharp triangular noise shards teleporting on musical subdivisions.
3. **Noise-Gate Turret (New — Act I):** Compact brutalist acoustic speaker bollard ringed by heavy gated shutter louvers that snap open only above a threshold attack impact (`#FF9E2C` → `#00F5D4` vulnerability flash). *(Requires Stage 1–2 Concept-to-Vector pass before implementation.)*
4. **Club Bouncer / Sub-Golem:** 9-foot-tall concrete bunker golem with dual 18-inch chest subwoofers projecting wide translucent `#00F5D4` square-wave shields.

---

## 3. Canonical Concept Art & Visual Reference Library

- **Google Drive Master Folder:** [KRAFTWERK — Concept Art References](https://drive.google.com/drive/folders/12Kp1exbS66rD1Hx0Qc6lB5EyH8YUJWas)
- **Local Repository Mirror:** `assets/concept_refs/` *(all 7 files mirrored & tracked in Git)*

| # | Asset Name | Category | Local Mirror Path | Reference Role & Visual Anchor |
| :--- | :--- | :--- | :--- | :--- |
| 01 | **Act I Key Art: Neukölln Twilight (Aoi & Späti)** | Mood & Lighting Key Art | `assets/concept_refs/01_KeyArt_Act1_Neukoelln_Twilight_Aoi_Spaeti.jpg` | Berlin twilight slate-blue palette, wet cobblestone reflections, Späti cyan/magenta neon contrast, Aoi's silhouette. |
| 02 | **Act III Key Art: Bunker Club Combat** | Combat & Sakuga VFX Key Art | `assets/concept_refs/02_KeyArt_Act3_Bunker_Combat_Waveform_Slash.jpg` | Sawtooth oscilloscope slash geometry, sub-bass floor-grid deformation rings, Verlet motion trails, equalizer pillars. |
| 03 | **Act IV Key Art: Abandoned Thermal Power Plant** | Scale & Atmospheric Depth Key Art | `assets/concept_refs/03_KeyArt_Act4_PowerPlant_Granular_Shards.jpg` | Multi-layer parallax scale, industrial turbines/catwalks, amber-vs-teal light shafts, granular synthesis shards. |
| 04 | **Character Model Sheet: Aoi Takahashi** | Orthographic Rig & Expression Sheet | `assets/concept_refs/04_ModelSheet_Aoi_Turnaround_Expressions.jpg` | Canonical front, 3/4 combat, and back turnaround (6.5 heads), costume seams, hip synth placement, 5 expressions. |
| 05 | **Enemy Model Sheet: Baseline Archetypes** | 2:1 Isometric Mob Sheet | `assets/concept_refs/05_ModelSheet_Enemy_Archetypes_GroundHum_StaticGlitch_SubGolem.jpg` | Exact 2:1 isometric silhouette language, hard cel-shading, and waveform VFX for Ground Hum, Static Glitch, Sub-Golem. |
| 06 | **Environment Reference: Act I Neukölln Night Street** | 2:1 Isometric Street Template | `assets/concept_refs/06_EnvRef_Act1_Neukoelln_Spaeti_Street_25D.jpg` | Canonical 2:1 isometric Altbau street corner, balconies, sodium-amber streetlight cone, Späti neon spill, puddle reflections. |
| 07 | **Environment Reference: Act III Underground Bunker Club** | 2:1 Isometric Arena Template | `assets/concept_refs/07_EnvRef_Act3_Bunker_Club_Arena_25D.jpg` | Concrete arena floor slab grid, vertical FFT LED strips on columns, overhead truss/line-array speaker framing, DJ booth. |
| 08 | **Enemy Model Sheet: Noise-Gate Turret** | 2:1 Isometric Enemy Sheet | `assets/concept_refs/08_EnemyRef_NoiseGate_Turret.jpg` | Closed concrete shutter bollard with amber threshold bars vs. breached open louvers exposing cyan/magenta resonant speaker core. |
| 09 | **Boss Concept Sheet: The Eviction Transformer** | 2:1 Isometric Act I Boss Sheet | `assets/concept_refs/09_BossRef_Eviction_Transformer.jpg` | Industrial transformer-golem with oil-cooled radiator shoulders, 3 ceramic insulator spires, hinged chest subwoofer, Phase 2 shield, Phase 3 arc discharge. |
| 10 | **Environment Reference: Act I Neukölln WG Studio Hub** | 2:1 Isometric Hub Cutaway | `assets/concept_refs/10_EnvRef_Act1_Neukoelln_WG_Studio_Hub_25D.jpg` | Altbau room with rainy window, radiator, Synth Workbench + oscilloscope + amber lamp cone, red eviction notice, and holographic cyan Soundcheck Target Dummy. |
| 11 | **Animation Reference: Aoi Combat Keyframes** | 2:1 Isometric Motion Key Sheet | `assets/concept_refs/11_AnimRef_Aoi_Combat_Keyframes.jpg` | 6 canonical combat/movement keyframes: Idle, Run Stride, Tempo Dash, Lead Sawtooth Slash, Sub Ground Slam, and Perc Trigger Parry. |
| 12 | **Enemy Model Sheet: Act I Expansion Trio** | 2:1 Isometric Enemy Sheet | `assets/concept_refs/12_EnemyRef_HiPass_Feedback_PhaseLinker.jpg` | Hi-Pass Drone (cyan-fin tweeter skimmer), Feedback Swarmer (copper-coil micro-spider w/ magenta needles), Phase Linker (brutalist prism relay tower). |
| 13 | **Mid-Boss Concept Sheet: The Radiator Warden** | 2:1 Isometric Stage 4 Mid-Boss | `assets/concept_refs/13_BossRef_Radiator_Warden_MidBoss.jpg` | Altbau iron furnace boiler construct with pipe-organ stacks, cast-iron radiator shoulders, glowing amber grate core, and Phase 2 overpressure vents. |
| 14 | **Environment Reference: Stage 3 Hinterhof & Stage 5 U8 Tunnel** | 2:1 Isometric Biome Sheet | `assets/concept_refs/14_EnvRef_Act1_UBahn_Underpass_Hinterhof_25D.jpg` | Split 2-panel reference for Altbau Hinterhof Courtyard (brick arches, fire escapes, Voltage Pylon) and Berlin U8 U-Bahn Tunnel (yellow/teal tiles, steel I-beams, magenta third rail). |

---

## 4. Mandatory Agentic Visual & Animation Workflows

- **Agentic Concept-to-Vector Asset Workflow** (`.agents/skills/concept-to-vector/SKILL.md`): Stage 1 reference-conditioned concept generation → Stage 2 multi-variation user gate → Stage 3 SVG-rig / procedural `kurbo` implementation → Stage 4 headless `asset_preview` visual-diff parity loop.
- **Reference-Driven Agentic Animation Workflow** (`.agents/skills/reference-animation/SKILL.md`): Stage 1 video/mocap/sakuga reference discovery → Stage 2 frame-by-frame kinematic & timing notes → Stage 3 deterministic `anim_rig` 2-bone IK + Verlet translation → Stage 4 24-frame `asset_preview` motion strip verification.
