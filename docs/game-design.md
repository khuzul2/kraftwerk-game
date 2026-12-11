# KRAFTWERK — Game Design Document (GDD)

> **Status:** Rev 2.0 — *Iteration 3 Evolution* (Fixed 2D Studio Hub + Anechoic Chamber, 5-Act Sequential Campaign, *Gris*-Inspired 2.5D Horizontal & Vertical Side-Scrolling, Beat & Pad Reactive Worlds, Live `1–8` Stem Toggles, Overall Frequency Spectrum Gameplay)  
> **Original Concept Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Executive Summary & Core Vision

### High Concept

*KRAFTWERK* is a standalone **2.5D side-scrolling procedural vector synth action-platformer & RPG** where **sound design is combat engineering and live mixing reshapes the world**. Players step into the boots of **Aoi Takahashi**, a 20-year-old Tokyo-born aspiring electronic music producer relocating to Berlin with a battered backpack synthesizer, high-impedance headphones, and an obsession with analog waveforms.

### Core Thesis: Code-Driven Audio-Visual-Spatial Unity

Traditional games separate rendering, level mechanics, and audio into disconnected pipelines. *KRAFTWERK* unifies them cleanly:

1. **Zero Raster Textures, Analytical GPU Vectors (*Gris* Minimalism × Berlin Noir):** Every visual element—from SVG-backed vector character rigs and minimalist multi-layer parallax Berlin vistas to procedural combat beams—is evaluated at runtime as analytical Bézier curves via GPU compute (`vello` + `wgpu`), scaling natively to 4K/8K at 120 FPS in a tiny binary footprint.
2. **Deterministic Patch-to-Power Physics + Real-Time Lock-Free DSP:** Custom synthesizer patches and 4-bar drum patterns run on a hard real-time, zero-allocation audio thread (`cpal` + custom DSP rack). Patch parameters, deterministic 3-band spectral energy (`LOW`/`MID`/`HIGH`), active stem toggles (`1–8`), and sequencer state deterministically drive `120 Hz` platforming physics, hitboxes, world architecture, and enemy counterplay.
3. **Living Musical Backgrounds:** Clean, uncluttered multi-layer parallax vector backgrounds breathe, compress, illuminate, and physically transform in sync with every drum hit, harmonic Pad swell, and live `triple_buffer` FFT spectrum frame.

---

## 2. Narrative & Aesthetic Identity (Tokyo to Berlin)

### Protagonist & Visual Tone

**Aoi Takahashi** is a 20-year-old Tokyo-born hardware synthesizer enthusiast navigating Berlin's underground music scene. Rendered in crisp, variable-width 2.5D side-profile vector animation inspired by Japanese technical animation and *Gris*'s poetic visual restraint:

- Dynamic 2-bone IK limbs and Verlet spring-mass chains govern her oversized olive MA-1 flight jacket, asymmetrical indigo bob cut, utility headphone cable, and hip synth patch cords as she runs, leaps, glides, dashes, and wall-slides.
- Diegetic neon vector displays embedded in her synth rig and jacket trim pulse live VU meters, active stem LEDs (`1–4`), Voice Heat, and spectral headroom.
- **Visual Discipline (120–145 BPM Clarity):** Playable foreground geometry (`z = 0`) carries crisp `#0B0D14` ink outlines (`2.5–3.5 px`) and two-tone hard cel fills, while layered Berlin background monuments (`z = 0.9 .. 7.0`) use restrained slate/concrete tones and hairline strokes so reactive Beat cues, Pad ribbons, enemy telegraphs, and Aoi read instantaneously.

### Cast of Characters

- **Aoi Takahashi:** 20-year-old Tokyo-born hardware synth obsessive and Berlin newcomer. Intense, reserved, hyper-perceptive of acoustics.
- **Lukas:** Kreuzberg maker-collective engineer and cassette tape trader supplying clone boards, patch cartridges, and dry Berlin local wisdom.
- **Kira / "VOLT-09":** Elusive underground live-act performer and rival sound-clash finalist who challenges Aoi's rhythmic and spectral mastery.
- **Herr Vogel:** Antagonistic Neukölln tenement landlord whose eviction deadlines push Aoi into underground gigs, while Act I's physical threats manifest as hostile urban sonic infrastructure (faulty Altbau transformers, rogue acoustic deterrents, noise-enforcement drones).

---

## 3. Campaign Architecture: 5 Acts, Fixed 2D Studio Hub & Anechoic Chamber

### 3.1 Main Menu & Sequential 5-Act Unlock Chain

- **Main Menu → New Game / Campaign** presents the **5-Act Berlin Release Rail** (vinyl/cassette sleeve selector).
- **Act I (`Arrival & Static`)** is playable immediately; **Acts II–V** appear as polished, inspectable **Locked Placeholders** displaying each Act's title, distinct Studio preview, Dark Scale, BPM range, Boss silhouette, reserved Stem teaser (`5–8`), and `[LOCKED — CLEAR ACT N-1]` seal.
- **Sequential Unlock Rules:**
  - Within every Act, **8 numbered Stages** (`Stage 1` → `Stage 8`) unlock strictly sequentially: **completing Stage 1 unlocks Stage 2**, Stage 2 unlocks Stage 3, ..., up to Stage 8 (plus an optional `B-Side` challenge after Stage 4).
  - **Completing Stage 8 of Act N unlocks Act N+1** (`Act 1` → `Act 2` → ... → `Act 5`).

| Act | Title & Status | Fixed 2D Studio Hub | Aesthetic & Acoustic Mood | BPM & Dark Scales | Core Synth & Stem Focus | Boss Setpiece |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Act I** | **Arrival & Static** *(Current Playable Focus)* | **Neukölln WG Room** (Rain-streaked Altbau window, cast-iron radiator, red eviction slip, synth desk, warm sodium lamp cone) | Cold twilight slate, sodium amber, wet Späti neon cyan (`#00F5D4`), thin drywall bleed | `124–138 BPM` • *Hirajoshi → Aeolian → Phrygian* | Base Subtractive Synths (**Zero FX in Act I**) + 11-Voice Drum Machine + Active Stems **`1–4`** (`Lead`, `Bass`, `Pads`, `Beat`) | **The Eviction Transformer** *(Stage 4 Mid-Boss: The Radiator Warden)* |
| **Act II** | **Underground Current** *(Menu Placeholder)* | **Kreuzberg Canal Loft** (Cassette wall, soldering bench, CRT scopes, DIY Euro-skiff) | Concrete slapback, diode saturation, magenta tape trails | `128–136 BPM` • *Minor Pentatonic → Dorian* | Unlocks **Stem `5` (ARP / Follower)** + LFO Mod Matrix & BBD Tape Delay | **The Resistor Baron** |
| **Act III** | **Subterranean Pressure** *(Menu Placeholder)* | **Kraftwerk Vault Greenroom** (Acoustic foam wall, patchbay matrix, rumbling slab) | Claustrophobic bunker verb, rib-cage sub pressure | `132–140 BPM` • *Phrygian → Phrygian Dominant* | Unlocks **Stem `6` (FX / Echo Send)** + 4-Op FM & Sidechain | **The Monolith** |
| **Act IV** | **Burnout & Feedback** *(Menu Placeholder)* | **Turbine Control Booth** (Cracked observation glass over dark thermal turbines) | Cavernous 4 s decay, industrial light shafts, crystalline grains | `134–142 BPM` • *Locrian → In Sen* | Unlocks **Stem `7` (MOD / Sidechain)** + Granular Freeze | **Kira / "VOLT-09"** |
| **Act V** | **The Headliner Set** *(Menu Placeholder)* | **Euclid Arena Flightcase** (Dual master flightcases, strobe haze, arena sub rumble) | High-SPL cathedral dispersion, warm analog mastering | `138–145 BPM` • *Harmonic Minor → Phrygian Dom* | Unlocks **Stem `8` (MASTER / Granular)** + Master Bus Chain | **The Euclid Mainframe** |

### 3.2 Fixed 2D Illustrated Studio Hub (Interactive Menu-Like Workstation)

Instead of walking around an empty 2.5D room between stages, each Act's Studio is a **fixed-camera 2D illustrated interactive room** — styled as an atmospheric cutaway of Aoi's workspace where live audio subtly animates lamp cones, window rain, VU LEDs, and Aoi swaying at her desk.

Clicking interactive hardware hotspots (or using quick keys) opens focused Bitwig/Ableton Live-style editors directly:
1. **Lead Synth (`1`), Bass Synth (`2`), Pad Synth (`3`) Modules** *(plus visible locked `5–8` rack bays for future Acts)* — opens each instrument's **Rotary Knob Device Strip** + **4-Beat × 2-Octave Dark-Scale Piano Roll** + Preset / Base64 Share tools.
2. **4-Bar Drum Machine (`4` Beat)** — opens the full-width **64-step (4-Bar) Bitwig/Ableton Beat Grid** with `4-BAR` / `1-BAR` zoom, click-and-drag velocity painting, Velocity Stem Lane, Mute/Solo, and Beat Headroom meter.
3. **Studio Monitors (3-Band Spectrum Preview)** — live `LOW / MID / HIGH` spectral balance readout letting players toggle `1–4` right in the Studio to preview mix headroom before entering a stage.
4. **Hardware Upgrades & Wardrobe Pinboard** — spend Signal Shards on rig upgrades and select unlocked Aoi jacket palettes.
5. **Acoustic Chamber Door → `[ ANECHOIC CHAMBER ]`** — launches the dedicated 2.5D acoustic testing sandbox.
6. **Stage Corkboard → `[ STAGES 1–8 ]`** — displays sequential Act stages (Stage 1..8), BPM/Scale/enemy intel, unlock rewards, and **`[ ▶ LOCK RIG & LAUNCH STAGE N ]`**.

> **Stage Lock-In & Act I Restraint:** Beat patterns and Synth patches are edited **only** in the Studio (or hot-tweaked inside the Anechoic Chamber) and **lock in** once entering any numbered Stage. Act I contains **Base Subtractive Synths ONLY with ZERO FX**; beating Act I stages unlocks additional Base Oscillators (`Triangle Sub`, `PWM Square`, `White/Pink Noise`, `Dual SuperSaw`, `Hard-Sync Acid`) and Drum Machine voices (`Rimshot`, `808 Cowbell`, `909 Clap`, `Ride`, `Crash`, `Metallic Clank`, `Sub-808 Tom`).

### 3.3 The "Anechoic Chamber" (Separate 2.5D Playable Acoustic Test Arena)

Accessible anytime from the Studio, the **Anechoic Chamber** is a stark, *Gris*-minimalist 2.5D side-scrolling test facility lined with dark `#151926` **acoustic foam wedges**, crisp meter rulers, and a towering **3-Band Vector Spectrum Wall (`LOW` | `MID` | `HIGH`)** behind Aoi:
- **Combat Wing:** Respawning acoustic test targets — Ground Hum Drone, Noise-Gate Bolted Pillar, Aerial Skimmer, and Rhythmic Pulse Turret (for testing `1` Lead aim/DPS and `2` Bass Guard/Reflect).
- **Traversal & World-Reaction Wing:** Features a **Kick-actuated Piston**, a **Clank-driven Alternating Platform gap**, a **Pad Resonance Bridge chasm**, a **Pad Thermal Updraft shaft**, and a **Spectral Gate (`HIGH < 40%` / `LOW ≥ 65%`)** so players immediately feel how their Beat, Pads, and `1–4` toggles reshape traversal.
- **Hot-Edit Advantage:** Pressing `Tab` / `B` inside the Anechoic Chamber opens the Studio DAW drawers live so players can tweak a cutoff knob or drum step and test the physical difference on the very next jump or shot.

### 3.4 Act I — 8 Sequential 2.5D Side-Scrolling Stages (+ Optional B-Side)

1. **Stage 1 — Hermannstraße Rain** *(Hirajoshi · 124 BPM)*: Horizontal wet Späti boulevard + low rooftops; introduces fluid movement, `1` Lead, `2` Bass Guard, and Kick pistons → Unlocks `Triangle Sub` osc + `Rimshot`.
2. **Stage 2 — Späti Back-Alley Ascent** *(Hirajoshi · 126 BPM)*: Vertical fire-escape climbs + Pad Resonance Bridges; introduces Feedback Swarmers & wall-kicks → Unlocks `808 Cowbell`.
3. **Stage 3 — Altbau Hinterhof Shafts** *(Hirajoshi · 128 BPM)*: Multi-tier courtyard shafts, Noise-Gate Turrets, Rimshot keys & Voltage Pylons → Unlocks `PWM Square` osc + `909 Clap`.
4. **Stage 4 — Boiler House Cul-de-Sac (Mid-Boss)** *(Aeolian · 130 BPM)*: Multi-platform vertical boiler chamber vs. **The Radiator Warden** → Unlocks `Ride Cymbal`, `White/Pink Noise` osc, and B-Side Challenge!
5. **Stage 5 — U8 Hermannplatz Viaduct & Tunnel** *(Aeolian · 132 BPM)*: Sweeping horizontal viaduct + subterranean shafts with Hi-Pass Drones, Third-Rail Surges & Hi-Pass Spectral Laser Doors → Unlocks `Crash Cymbal` + `Tokyo Midnight` palette.
6. **Stage 6 — Substation Perimeter Towers** *(Aeolian · 134 BPM)*: Tall vertical relay towers with Phase Linkers, Pad Updrafts, and Clank Alternating Platforms → Unlocks `Dual SuperSaw` osc + `Metallic Clank`.
7. **Stage 7 — Bunker Approach Gauntlet** *(Phrygian · 136 BPM)*: Combined horizontal/vertical traversal & Sub-Golem Bouncers + Sub-Pressure Locks & Harmonic Vault Doors → Unlocks `Hard-Sync Acid` osc + `Sub-808 Tom`.
8. **Stage 8 — Substation 09 (Act I Boss)** *(Phrygian · 138 BPM)*: Multi-tier boss cathedral vs. **The Eviction Transformer** (ambient `+35% LOW` pressure phases, 4 elevated Capacitor Towers, Half-Time Drop climax) → **Unlocks Act II** + `Berlin Acid` & `Sodium Industrial` palettes!
- **Optional B-Side — Kotti Underground 142** *(Phrygian Dominant · 142 BPM)*: High-tempo vertical/horizontal endurance gauntlet unlocked after Stage 4.

---

## 4. *Gris*-Inspired 2.5D Horizontal & Vertical Movement & Camera

### 4.1 Coordinate Space & Parallax Architecture

- **Playable Plane (`z = 0`):** True 2.5D side-scrolling in world meters (`+X` right, `+Y` up) with crisp orthographic collision edges and subtle 2.5D extruded top/side architectural bevels.
- **6-Band Minimalist Berlin Parallax Stack:**
  1. `z = 7.0`: Atmospheric twilight gradient + **Live Spectral Horizon Wave** (`AudioTelemetry` FFT + Pad aura).
  2. `z = 4.5`: Distant monumental silhouettes (Fernsehturm, gasometers, cranes) pulsing subtly on Kicks & sub-bass.
  3. `z = 2.2`: Mid-ground Altbau facades, viaduct arches, and architectural equalizer columns.
  4. `z = 0.9`: Near-background catenary poles, pipes, scaffold trusses, and layered vector rain.
  5. `z = 0.0`: Playable plane (platforms, beat pistons/platforms, pad bridges/updrafts, spectrum gates, Aoi, enemies, waveform beams).
  6. `z = -0.4`: Soft foreground girders & cables framing edges for depth without blocking sightlines.

### 4.2 Fluid Momentum & Traversal Controller (`120 Hz` Deterministic)

| Movement Action | Feel & Physics Spec | Musical & Stem Interaction |
| :--- | :--- | :--- |
| **Run & Momentum** | Snappy acceleration (`~60 ms`), graceful *Gris*-like coasting deceleration (`~110 ms`) — fluid, never jerky. | `Closed Hi-Hat` boosts ground speed (`+12%`); `LOW > 100%` mud slightly drags horizontal acceleration. |
| **Variable Jump + Coyote / Buffer** | **`Space`** jumps (`83–100 ms` Coyote Time; `83–120 ms` Jump Buffer; variable apex height on release + subtle apex hang). | **`2` Bass OFF:** 100% agile jump apex.<br>**`2` Bass ON:** `-15%` apex & decisive heavy fall.<br>**`3` Pads ON:** Hold `Space` mid-air for `-18%` slow-fall glide! |
| **On-Beat Double Jump** | Pressing **`Space → Space`** in mid-air executes a crisp rhythmic **Air Double Jump** **ONLY when timed on-beat** (within the active BPM beat window; off-beat air taps emit a subtle desync spark without lifting). | Rewards dancing across Berlin rooftops in tempo! **Closed Hi-Hats** and **Kick** steps widen visual beat clarity; **Clock Buffer** upgrades gently widen the on-beat grace window. |
| **Ledge Grab & Fluid Vault** | Catching the upper corner of a concrete ledge mid-air transitions seamlessly into **`LedgeHang`**; tapping `W`, `Space`, or moving toward the platform executes a smooth momentum-preserving **`LedgeVault`** straight into a run (`S` drops cleanly off). | Zero clunky lip-snagging — gives vertical climbs genuine *Gris* + parkour flow even without burning a double jump! |
| **Ladders (`W` / `S`)** | **`W`** grabs and climbs industrial Berlin fire-escape & U-Bahn ladders upward; **`S`** climbs downward or drops off; **`Space`** leaps cleanly away from the ladder at any height. | Separates vertical climbing cleanly from `Space` jumping so players never accidentally hop off a ladder while climbing. |
| **Momentum-Conserving Dash** | **`Shift`** — Frame-1 execution (`0 ms` delay), brief i-frames, **carries 70% exit velocity** seamlessly into jumps or runs. | Ground Dash resets on landing; Air Dash (`1` per jump) refreshes on Wall-Kick, Ledge Vault, or **Crash Cymbal Cleave**. |
| **Wall-Slide & Wall-Ascent** | Smooth friction slide along brutalist vertical walls + crisp `45°` wall-kick preserving horizontal momentum. | **High-Cutoff `3` Pads** extend wall-kick lift `+25%`; `Closed Hats` spark during slides. |
| **Bass Fast-Fall / Slam** | Pressing **`S`** (Down) or Bass Slam (`RMB`) mid-air with **`2` Bass ON** triggers a sub-weighted plummet emitting a radial landing shockwave. | Landing on a **Kick** or **Sub-Tom** step expands shockwave radius `+50%` and cracks marked brittle grates. |

### 4.3 Sweeping *Gris*-Style Camera

- **Velocity Look-Ahead & Vertical Platform-Snap:** Smoothly leads ahead of horizontal velocity while anchoring vertically on platform landings and tall vertical shafts (zero hop jitter!).
- **Poetic Vista Pulls:** Designated vista triggers on viaducts, tall vertical climbs, and boss rooms smoothly zoom camera scale out (`1.0× → 0.62×`) to reveal towering reactive Berlin silhouettes before tightening (`1.05×`) for intense encounters.

---

## 5. Living Musical World: Beat (`4`) & Pad (`3`) Reactivity

Every world-altering effect below runs **100% deterministically at `120 Hz`** from the programmed 4-bar Beat sequencer, Pad patch parameters, and active channel toggles (`3` / `4`), while live `triple_buffer` audio telemetry enriches visual motion and bloom.

### 5.1 Base Rhythm (`4` Beat) × Background & Gameplay Matrix

Active whenever **Channel `4` (Beat) is `ON`** (muting `4` cleanly silences drum audio AND pauses Beat actuation):

| Drum Voice | Minimalist Background Visual Shift | Traversal & Combat Gameplay Effect |
| :--- | :--- | :--- |
| **Kick** | Distant Berlin monoliths subtly compress/bounce (`4–8 px`); crisp concentric floor ring ripples along the horizon. | **Piston Actuation & On-Beat Power:** Kick-linked floor pistons pop upward on Kick steps; acting within `±75 ms` grants `+35%` impact/poise + spring boost. |
| **Snare / 909 Clap** | Razor-clean horizon wires & midground shutter edges snap bright `#FF2A85`/`#FFFFFF` for 2 frames. | **Parry Snap & Air-Dash Boost:** Enemy telegraphs align with Snare beats; **Bass Guard (`2`)** or Dash on Snare fires a Sonic Clap Ring (`+25%` dash impulse, scrubs weak bullets). |
| **Closed Hi-Hat** | Vertical vector rain streaks & background suspension cables tighten and strobe cleanly at 8th/16th cadence. | **Kinetic Traction:** Buffers `+12%` run speed, tightens wall-slide grip, and sharpens Lead rapid-fire tracking. |
| **Open Hi-Hat** | Translucent `#00F5D4` steam plumes exhale gently upward from background grates and shafts. | **Thermal Vent & Buoyancy:** Cools Voice Heat `-8%` per hit and lifts gentle updraft currents extending mid-air Pad glide. |
| **Sub-808 Tom** | Background floor slab & rebar silhouette ripple with a low-frequency horizontal sine wave. | **Seismic Crack:** Shatters brittle floor grates on contact for hidden vertical drops; lightly staggers nearby grounded foes. |
| **Rimshot** | Distant relay towers & grid intersections glint with crisp diamond vector pings. | **Noise-Gate Key:** Lowers Noise-Gate Turret armor thresholds `-25%` for `250 ms` and highlights weak points. |
| **808 Cowbell** | Distant Späti signs, lamps & Fernsehturm halo rings ignite `#FF9E2C` sodium amber. | **Resonance Surge:** Hits or Bass parries on Cowbell steps award `2×` Crowd Resonance. |
| **Ride Cymbal** | High-altitude clouds & steel overhead gantries shimmer continuously across the top skyband. | **Glide Carry & Bridge Sustain:** Extends mid-air momentum conservation (`+20%`) and lengthens Pad Resonance Bridge duration. |
| **Crash Cymbal** | Monumental `400 ms` silhouette backlight sweep illuminates the far Berlin skyline. | **Bar-Start Cleave:** Short-range acoustic pulse erases nearby light projectiles and **refreshes 1 Air-Dash** (costs a sharp `HIGH` spectrum spike!). |
| **Metallic Clank** | Background cranes, counterweights & boiler gears visibly ratchet and lock into new positions. | **Alternating Beat Architecture:** Toggles **Type-A ↔ Type-B Rhythm Platforms** & laser shutters on Clank steps! *(Players compose platform cadence in Studio — or **Mute `4` Beat mid-jump to FREEZE platforms in place!**)* |

*(Anti-Crush Safety Rule: If Aoi already overlaps a `BeatPlatform` or `HarmonicBridge` the instant it solidifies, it stays pass-through for her until she clears above `top_y` or exits its bounds.)*

### 5.2 Pad Harmonics (`3` Pads) × Background & Gameplay Matrix

Active whenever **Channel `3` (Pads) is `ON`** (lingering during Envelope Release tail when toggled `OFF`):

| Pad State / Knob | Minimalist Background Visual Shift | Traversal & Combat Gameplay Effect |
| :--- | :--- | :--- |
| **`3` Pads `ON` vs `OFF`** | **`ON`:** Translucent breathing Bézier **aurora harmonic ribbons** sweep the sky; distant windows glow warmly.<br>**`OFF`:** Ribbons dissolve cleanly into stark crisp night geometry. | **`ON`:** Enables **Slow-Fall Glide (`-18%` gravity while holding Jump)**, **Pad Thermal Updrafts**, and **solidifies Pad Resonance Bridges**.<br>**`OFF`:** Immediately frees `MID`/`LOW` Spectral Headroom so Lead beams deal full unmasked damage! |
| **Filter Cutoff (`Low` ↔ `High`)** | **`Low` (`< 700 Hz`):** Deep indigo/amber ground fog bands settle along lower catwalks.<br>**`High` (`> 2.2 kHz`):** Tall cyan vertical light shafts & floating prisms pierce the upper sky. | **`Low` Cutoff:** Emits an **Acoustic Dampening Aura** (`-15%` nearby enemy projectile speed) + wider ground-level bridges.<br>**`High` Cutoff:** Boosts **Air-Dash reach (`+20%`) & Wall-Jump lift (`+25%`)** and reveals high-altitude **Sky-Step** platforms! |
| **Envelope Release (`Tail-Walk Tech`)** | **Short Tail:** Crisp rhythmic ribbon pulses.<br>**Long Release (`> 1.2 s`):** Continuous glowing aurora streams persisting smoothly after mute. | **Tail-Walk Tech:** Pad Bridges stay solid for `1.5–2.2 s` *after* muting `3` — toggle `3` ON to materialize a bridge, mute `3` mid-jump to reclaim Spectral Headroom, and land cleanly on the glowing ghost tail! |
| **Dark Scale Mood** | **Hirajoshi:** Rain-indigo & cyan ribbons; **Aeolian:** Teal & amber vapor; **Phrygian:** Jagged crimson-magenta tension arcs. | Matching Pad + Lead intervals to the stage Dark Scale adds `+25%` Crowd Resonance. |

---

## 6. Live `1–8` Channel Toggles & Roles (Lead = Weapon, Bass = Defense)

During gameplay, keys **`1`–`8`** act like live Ableton/Bitwig track activators — smoothly toggling sound stems **ON/OFF** with click-free `15 ms` zero-alloc DSP crossfades (with ergonomic Gamepad D-Pad & customizable left-hand alt-binds):

| Key | Channel | Role | Active (`ON`) Behavior | Muted (`OFF`) Benefit |
| :--- | :--- | :--- | :--- | :--- |
| **`1`** | **LEAD** | **Weapon / Offense** (`LMB` / `J`) | Fires custom subtractive Lead synth + Euclidean/Piano Roll arpeggio (`0 ms` frame-1 tap, auto-arp on hold). *(Pure synth discipline: strictly silenced while `1` is OFF; `2` Bass Guard/Reflect & `4` Beat remain active.)* | Frees `MID`/`HIGH` Spectral Headroom, vents Voice Heat fast, slips past Hi-Pass sensors. |
| **`2`** | **BASS** | **Defense / Weight / Counter** (`RMB` / `K` Guard + Fast-Fall Slam) | **Passive Anchor:** Low-frequency orbital ring (`25%` chip-damage dampening, poise resist, heavier gravity).<br>**Active Guard:** Requires `2` ON by default (flashes diegetic `"BASS OFF [2]"` cue if pressed while muted; optional `"Auto-Engage Bass on Guard"` toggle in Gameplay Settings). Barrier shape comes from Bass synth (**Sine** = 360° shockwave dome; **Square/PWM** = high-stability slab shield; **Saw** = timed `±90 ms` projectile reflector; **Cutoff** trades wall width vs. parry speed). | Drops heavy sub-weight (restores 100% agile jump height), frees `LOW` Headroom (eliminates Lead mud-masking!), charges **THE DROP**! |
| **`3`** | **PADS** | **Atmosphere & World Shaping** | Sustains harmonic aurora ribbons, Slow-Fall Glide, Pad Resonance Bridges, Thermal Updrafts, and Cutoff auras. | Frees `MID`/`LOW` Headroom, clears Mid-Range Masking, enables fast vertical drops & Tail-Walk combos. |
| **`4`** | **BEAT** | **4-Bar Rhythm Pulse & Architecture** | Drives all 11 drum voices, Kick pistons, Snare parry snaps, Hat speed, Cowbell resonance, Crash air-dash refresh, and Clank alternating platforms. | **Freezes alternating Beat platforms in place**, enters Silence Stealth, frees multi-band Headroom, charges **THE DROP**! |
| **`5`** | *(Reserved — Act II)* | **ARP / FOLLOWER** | Locked placeholder slot in Studio & HUD (autonomous harmonizing companion satellite). | — |
| **`6`** | *(Reserved — Act II/III)* | **FX / ECHO SEND** | Locked placeholder slot (BBD tape-echo dash clones & recall anchors). | — |
| **`7`** | *(Reserved — Act III/IV)* | **MOD / SIDECHAIN** | Locked placeholder slot (rhythmic ducking i-frames & phase-gates). | — |
| **`8`** | *(Reserved — Act IV/V)* | **MASTER / GRANULAR** | Locked placeholder slot (time-crystallized shrapnel platforms & master boost). | — |

---

## 7. The Overall Frequency Spectrum Gameplay System (`120 Hz` Deterministic)

Why not simply leave `1 + 2 + 3 + 4` turned `ON` forever? Because **the Overall Frequency Spectrum (`LOW` 20–250 Hz · `MID` 250–2500 Hz · `HIGH` 2500–16000 Hz + Total Mix Density)** actively governs physics, combat clarity, and environmental puzzles!

### 7.1 Deterministic Spectral Computation (Zero Audio-Thread Coupling)

- Every synth patch compiles a deterministic **Spectral Weight Vector `[w_low, w_mid, w_high]`** from its Oscillators, Filter Cutoff, Resonance Q, and Piano Roll octave range (`CompiledSpectralProfile`).
- Every `120 Hz` tick, `engine_core` accumulates `SpectrumState { low, mid, high, total_energy, channel_active[8] }` purely from active (`ON`) channels, deterministic ADSR envelopes, and sequenced drum band weights (`Kick/Tom → LOW`, `Snare/Clap/Cowbell → MID`, `Hats/Ride/Crash → HIGH`).
- Live `triple_buffer` FFT telemetry from `synth_dsp` drives the **visual** skyline equalizer waves and studio scopes, keeping gameplay 100% deterministic and replay-safe.

### 7.2 Spectral Mix States & Consequences

| Spectral State | Threshold | Visual & Audio Feedback | Gameplay Consequence | Player Mastery (Studio Sculpt or Live Mix) |
| :--- | :--- | :--- | :--- | :--- |
| **Breakdown / Stealth** | Total Mix `< 25%` *(e.g. 1 calm stem ON)* | Stark monochrome Berlin ink; hushed room ambience. | **Acoustic Stealth:** Surveillance turrets lose lock; **Voice Heat cools `2×` faster.** | Drop to solo `3` Pads or `1` Lead between fights to cool down or bypass sensors. |
| **MASTERED FLOW** *(Golden Sweet Spot)* | All 3 bands `≤ 85%` AND `≥ 2` bands in `25%–85%` | Crisp `#00F5D4` contour trim around Aoi; punchy balanced master bus. | **`+25%` Crowd Resonance gain, `+15%` agile move speed, `+15%` crit/poise clarity.** | Sculpt lean non-overlapping patches in Studio (`High` Lead + `Low` Bass + sparse `Mid` Pad) **OR** live-mix 2–3 active stems at a time! |
| **`LOW` Mud Clipping** | `LOW > 100%` *(Sub Bass + Low Pad + Kick + Tom)* | Thick amber floor distortion; muffled sub ducking. | **Sub-Mud Masking:** Jump height `-20%`, Dash CD `+20%`, **`1` Lead damage `-30%`** (buried by mud!). | Mute `2` Bass while firing `1` Lead or jumping; or raise Pad cutoff out of `LOW`. |
| **`MID` Boxy Clipping** | `MID > 100%` *(Dense Pad + Mid Lead + Snare/Clank)* | Congested amber haze; squashed mid pump. | **Mid Masking:** **Voice Heat builds `+50%` faster**; Noise-Gate shields regen `+40%` faster. | Mute `3` Pads after landing from a bridge; or carve Lead higher into `HIGH`. |
| **`HIGH` Shrill Clipping** | `HIGH > 100%` *(Bright Lead + 16th Hats + Ride + Crash)* | Razor magenta sparks on Aoi's headphones; sizzle. | **High Instability:** **`2` Bass Guard stability `-35%`**; wider Lead projectile spread. | Mute `1` Lead while holding `2` Bass Guard; or thin 16th Hi-Hats in Studio. |
| **Master Limiter Overload** | Total Sum `> 100%` *(all 4 heavy stems ON)* | Screen-edge crimson limiter pulse; heavy pump. | Crowd Resonance pauses, Heat surges; sustained `> 3 s` triggers a **`1.5 s` Fuse Mute**. | Burst `1+2+3+4` briefly for emergency firepower, then duck a stem cleanly before clipping! |

### 7.3 Signature Spectrum Mechanics

1. **"THE DROP" Re-Entry Burst (Breakdown → Drop Supermove):** Muting **`2` Bass** and/or **`4` Beat** for `≥ 1 full bar` (4 beats) charges Aoi's **Drop Capacitor**. Toggling `2` or `4` back **`ON` within `±100 ms` of Beat 1** unleashes **THE DROP** — a towering vertical neon bass column erupting from Aoi that staggers nearby enemies, wipes incoming bullets, boosts her vertically, and grants **`2.0 s` of Clip-Proof Master Headroom!**
2. **Spectral Gates & Environmental Puzzles:**
   - **Hi-Pass Laser Doors (`HIGH < 40%`):** Mute `1` Lead (or avoid Crash steps) to cross shrill-triggered security beams silently.
   - **Sub-Pressure Plates (`LOW ≥ 65%`):** Engage `2` Bass + `4` Kick to weigh down hydraulic bunker locks.
   - **Harmonic Vault Doors (`MID 40%–80%`, `LOW/HIGH < 30%`):** Solo `3` Pads briefly to resonate ancient substation doors open.
3. **Boss Ambient Spectral Pressure:** Bosses inject real spectral interference into the room's meter! For example, **Stage 8 — The Eviction Transformer** floods Phase 1 with `+35%` ambient `LOW` hum (so leaving `2` Bass ON constantly triggers Sub-Mud Clipping, forcing rhythmic `2`-ON parries → `2`-OFF Lead counters) and punishes `HIGH > 90%` spam in Phase 2!

---

## 8. Dark Scale Architecture & Patch-to-Power Summary

### District Dark Scale Map

| District / Encounter | Canonical Scale(s) | Semitone Offsets | Sonic & Visual Mood |
| :--- | :--- | :--- | :--- |
| **Act I: Neukölln & Altbau** | **Hirajoshi** / **Aeolian** | Hirajoshi: `[0, 2, 3, 7, 8]` • Aeolian: `[0, 2, 3, 5, 7, 8, 10]` | Melancholic Tokyo-meets-Berlin rain twilight; cyan & deep indigo auroras. |
| **Act I Boss: Substation 09** | **Phrygian** (E / F) | `[0, 1, 3, 5, 7, 8, 10]` | Menacing `♭2` grind against 50 Hz transformer pressure; crimson-magenta tension arcs. |
| **Act II: Kreuzberg DIY** | **Minor Pentatonic** / **Dorian** | `[0, 3, 5, 7, 10]` / `[0, 2, 3, 5, 7, 9, 10]` | Hypnotic acid-funk drive built for tape delay trails. |
| **Act III: Bunker Vaults** | **Phrygian** / **Phrygian Dominant** | `[0, 1, 4, 5, 7, 8, 10]` | Dark Berlin warehouse techno & bunker authority. |
| **Act IV: Power Plant** | **Locrian** / **In Sen** | `[0, 1, 3, 5, 6, 8, 10]` / `[0, 1, 5, 7, 10]` | Tritone instability & icy Japanese In Sen duel precision. |
| **Act V: Euclid Finale** | **Harmonic Minor** → **Phrygian Dom** | `[0, 2, 3, 5, 7, 8, 11]` | Monumental cathedral tension peaking during the final Drop Overload. |

### Deterministic Patch-to-Physics Trade-Offs

- **Waveforms:** `Sine` (broad knockback / 360° Bass dome), `Sawtooth` (armor pierce / Bass projectile reflector), `Square / PWM` (shield shatter / heavy Bass slab wall), `Noise` (wide scatter / suppression).
- **Filter Cutoff (`Hz`):** High = fast long-range beam + high-altitude Pad lift + `HIGH` spectral load; Low = wide stagger wave + heavy Bass wall + dampening Pad fog + `LOW` spectral load.
- **Filter Resonance (`Q`):** Higher crit & armor shred vs. sharper spectral band spike & faster Voice Heat.
- **ADSR Envelope:** Slow Attack = heavy Noise-Gate piercing charge; Long Release = lingering echo traps & Pad **Tail-Walk** ghost bridges vs. sustained spectral occupancy.
- **Half-Time Drop Overload (`R` at 100% Crowd Resonance):** Shifts the master transport into massive Half-Time — enemies and projectiles slow to `50%` locked to half-time drums while Aoi moves at `100%` speed with zero Voice Heat and amplified vector trails.

---

## 9. Enemy Acoustic Counterplay & Hardware Ecosystem

### Act I Roster (2.5D Side-Scrolling Acoustic Puzzles)
1. **Ground Hum:** Hovering radiator drone pulsing concentric `#FF9E2C` sine rings along platforms. *Teaches tempo jumps, Bass Guard domes & spacing.*
2. **Static Glitch:** CRT-scanline silhouette blinking horizontally/vertically between ledges on 8th/16th ticks. *Teaches high-cutoff `1` Lead tracking & Closed Hat speed.*
3. **Noise-Gate Turret:** Wall/floor-mounted brutalist emitter deflecting weak chip taps until breached above its dB threshold. *Teaches slow-Attack Lead charge, Rimshot threshold key, or Bass Slam.*
4. **Feedback Swarmer:** Nimble aerial swarm darting along shafts; punishes sloppy Mid/High clipping.
5. **Hi-Pass Drone:** High-altitude patrol drone immune to heavy low-end strikes; reacts to shrill `HIGH` spikes.
6. **Phase Linker:** Elevated support beacon tethering shields onto grounded patrols until sniped or disrupted.
7. **Sub-Golem Bouncer:** Heavy platform sentinel with dual subwoofer square-wave shields. *Teaches Square/Saw Lead shred & timed `2` Bass Snare reflects.*
8. **Mid-Boss — The Radiator Warden (Stage 4):** Multi-level boiler automaton alternating steam updrafts and rhythmic slag arcs.
9. **Act I Boss — The Eviction Transformer (Stage 8):** 3-phase multi-tier substation core with 4 elevated Capacitor Towers and ambient `+35% LOW` spectral interference phases.

### Data-Driven Editor, MIDI & Shareable Patches
- **Standalone 2.5D Level Editor (`kraftwerk_editor.exe`):** Authors horizontal & vertical side-scrolling `.level.ron` maps (platforms, Beat platforms, Pad bridges/updrafts, Spectrum Gates, camera bounds, parallax themes, enemy patrols & HP overrides) + `enemies.ron`, saving directly to external RON configs loaded by `kraftwerk.exe` at startup (with live `▶ PLAYTEST MAP`).
- **Hardware MIDI & `.patch.ron` Sharing:** Full USB/DIN MIDI note & CC mapping in Studio/Anechoic Chamber + Base64 patch import/export.
