# KRAFTWERK — Game Design Document (GDD)

> **Status:** Updated with Locked Design Decisions (Rev 1.1 — Dark Scales, Generative Arps, Signal Budget, Half-Time Drop, Act I Demo Scope)  
> **Original Concept Doc:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Executive Summary & Core Vision

### High Concept

*KRAFTWERK* is a standalone 2.5D vector synth action-RPG where **sound design is combat engineering**. Players step into the boots of **Aoi Takahashi**, a 20-year-old Japanese aspiring electronic music producer who relocates from suburban Tokyo to Berlin with nothing but a battered backpack synthesizer, high-impedance headphones, and an obsession with analog waveforms.

### Core Thesis: Code-Driven Audio-Visual Unity

Traditional games separate rendering, gameplay logic, and audio into disconnected pipelines. *KRAFTWERK* unifies them cleanly:

1. **Zero Raster Textures, Analytical GPU Vectors:** Every visual element—from SVG-backed vector character rigs and modular Berlin facades to procedural combat projectiles—is evaluated at runtime as analytical Bézier curves via GPU compute (`vello` + `wgpu`), scaling cleanly to native 4K/8K HiDPI with negligible binary footprint.
2. **Deterministic Patch-to-Power Physics + Real-Time DSP:** Custom synthesizer patches run on a hard real-time, lock-free audio thread (`fundsp` + `cpal`). Patch parameters and generative sequencer state deterministically drive `120 Hz` physics hitboxes, wind-up timing, stagger, and penetration ratings.
3. **Direct Waveform Geometry Ingestion:** Live time-domain and FFT audio telemetry from `synth_dsp` deforms visual Bézier spline geometry, floor grids, and brutalist equalizer facades in real time. Every attack is a visual oscilloscope of its exact sound.

---

## 2. Narrative & World Progression (Tokyo to Berlin)

### Protagonist & Aesthetic Identity

**Aoi Takahashi** is a 20-year-old Tokyo-born hardware synthesizer enthusiast navigating Berlin's underground music scene. Rendered in a crisp, variable-width 2:1 isometric vector aesthetic inspired by Japanese technical animation:

- Dynamic Verlet spring-mass chains govern her oversized olive MA-1 flight jacket, asymmetrical indigo bob cut, utility headphone cable, and hip synth patch cords.
- Diegetic neon vector displays embedded in her audio rig and jacket trim illuminate live VU meters, waveform traces, Voice Heat, and filter envelopes during combat.
- Visual tone shifts from cold, rain-slicked foreign transit isolation to the warm, overdriven cathode glow of underground Berlin vaults and industrial power stations.

### Cast of Characters

- **Aoi Takahashi:** 20-year-old Tokyo-born hardware synth obsessive and newcomer producer in Berlin. Intense, reserved, hyper-perceptive of acoustics.
- **Lukas:** Kreuzberg maker-collective engineer and cassette tape trader. Aoi's hardware technician supplying patch cartridges, Eurorack clone boards, and cynical Berlin local wisdom.
- **Kira / "VOLT-09":** Elusive veteran underground live-act performer and rival sound-clash finalist who tests Aoi's rhythmic discipline across abandoned industrial venues.
- **Herr Vogel:** Antagonistic Neukölln tenement landlord and property speculator. Kept grounded as a real human pressure (eviction deadlines and rent pressure pushing Aoi into illicit gigs), while Act I's combat foes manifest from hostile urban sonic infrastructure (faulty Altbau transformers, rogue acoustic deterrents, noise-enforcement drones).

---

## 3. Five-Act Progression Arc & Act I 8-Stage Structure

> **Production Scope Lock:** Every Act consists of **8 numbered Stages** (`Stage 1` .. `Stage 8`) framed by a **Studio Prep → Locked Live Stage** loop. Before each stage, Aoi prepares in the **Act Studio** (*Neukölln WG Room* in Act I; distinct studio rooms in Acts II–V), designing the **4-Bar Drum Beat** and sculpting her **4 Synths + 4-Beat × 2-Octave Piano Rolls**. Once entering a stage, the Beat and Synths are **locked** until returning to the Studio.
> **Act I Synthesis Restraint:** Act I features **Base Subtractive Synths ONLY with ZERO FX** (Delay, Overdrive, Bitcrusher, FM, Granular, Mastering unlock in Acts II–V). Across Act I's 8 stages, defeating enemies and bosses unlocks **new Base Oscillator Types** (`Triangle Sub`, `PWM Square`, `White/Pink Noise`, `Dual SuperSaw`, `Hard-Sync Acid`) and **new Drum Machine Sounds** (`Rimshot`, `808 Cowbell`, `909 Clap`, `Ride Cymbal`, `Crash Cymbal`, `Metallic Clank`, `Sub-808 Tom`).

### Act I — Arrival & Static (8 Playable Stages + Optional B-Side)
1. **Stage 1 — Hermannstraße Rain** (*Hirajoshi · 124 BPM*): Späti corner, Ground Hums & Static Glitches → Unlocks `Triangle Sub` osc + `Rimshot`.
2. **Stage 2 — Späti Back-Alley** (*Hirajoshi · 126 BPM*): Introduces **Feedback Swarmers** & supply crates → Unlocks `808 Cowbell`.
3. **Stage 3 — Altbau Hinterhof** (*Hirajoshi · 128 BPM*): Cover pillars, **Noise-Gate Turrets**, interactive **Voltage Pylons** → Unlocks `PWM Square` osc + `909 Clap`.
4. **Stage 4 — Boiler House Cul-de-Sac (Mid-Boss)** (*Aeolian · 130 BPM*): **The Radiator Warden** (2-phase Altbau boiler automaton) → Unlocks `Ride Cymbal`, `White/Pink Noise` osc, and B-Side Challenge!
5. **Stage 5 — U8 Hermannplatz Tunnel** (*Aeolian · 132 BPM*): Introduces **Hi-Pass Drones** & Third-Rail Voltage Surges → Unlocks `Crash Cymbal` + `Tokyo Midnight` jacket palette.
6. **Stage 6 — Substation Perimeter** (*Aeolian · 134 BPM*): Introduces **Phase Linkers** tethering allies → Unlocks `Dual SuperSaw` osc + `Metallic Clank`.
7. **Stage 7 — Bunker Approach Gauntlet** (*Phrygian · 136 BPM*): **Sub-Golem Bouncers** + full 7-archetype combined-arms gauntlet → Unlocks `Hard-Sync Acid` osc + `Sub-808 Tom`.
8. **Stage 8 — Substation 09 (Act I Boss)** (*Phrygian · 138 BPM*): **The Eviction Transformer** (3 phases + 4 destructible Capacitor Towers + Half-Time Drop climax) → Act I Clear + `Berlin Acid` & `Sodium Industrial` palettes!
- **Optional B-Side — Kotti Underground 142** (*Phrygian Dominant · 142 BPM*): 5-wave endurance challenge unlocked after Stage 4.

### Full Campaign Vision (~10 Hours Main / ~13–15 Hours Completionist)
- **Gameplay Loop Split:** ~60% real-time combat & planar vector traversal, ~20% Synth Workbench + live Soundcheck tinkering (supported by in-combat Macro Wheel & quick-swap Rack Banks), and ~20% narrative dialogue & urban exploration.
- **3-Zone Rhythm per Act:** 1 Safe-House Studio Hub (Workbench + Live Soundcheck Dummy, dialogue, MIDI testing) → 2 Distinct District Runs → 1 Architectural Boss Setpiece.
- **B-Side Frequencies (Optional Content):** Subterranean challenge rooms, tape-trading sidequests, and hidden acoustics unlocking exotic Eurorack utility modules, alternate vector palettes, and rare patch cartridges.
- **Planar Traversal (No Isometric Vertical Jumping):** Traversal uses responsive ground-plane dashing and **Phase-Bridges** (Act IV `PAD / TEXTURE` freeze fields solidify shattered ground-grid chasms or halt sweeping feedback beams cleanly on the 2D ground plane).

### Act-by-Act Progression & Dark Tonality Arc

| Act | Duration & Location | Narrative & Boss Setpiece | Core Synth & Gameplay Unlocks | Acoustic Environment |
| :--- | :--- | :--- | :--- | :--- |
| **Act I: Arrival & Static** *(Weeks 1–20 Demo Target)* | ~1.0–1.5 hrs \| Neukölln WG & Späti Streets | Rainy arrival at Berlin Hauptbahnhof; drafty Neukölln WG under eviction rent pressure from Herr Vogel; fighting faulty urban sonic infrastructure & rogue acoustic deterrents through neon Späti alleys. **Boss: The Eviction Transformer** (overdriven industrial alley transformer rig). | Dual-osc subtractive synth (Sine/Saw/Square), 4-pole ladder LPF, ADSR, Euclidean + basic Arp firing, tempo-synced dash. | Thin drywall, radiator hum, rain on glass, muted sub-bass bleed, distant U-Bahn rumbles. |
| **Act II: Underground Current** | ~2.0 hrs \| Mauerpark & Kreuzberg DIY Shops | Meets Lukas at canal DIY collective; trades bootleg cassettes for scavenged clone boards; clashes with dogmatic audio purists and territorial buskers. **Boss: The Resistor Baron** (derelict boatyard). | LFO modulation matrix, diode-clipper overdrive, BBD tape delay, PWM, Turing Machine mutation, phantom afterimage combos. | Open-air flea chatter, concrete amphitheater slapback, cassette flutter, warm analog saturation. |
| **Act III: Subterranean Pressure** | ~2.5 hrs \| U-Bahn Tunnels & Bunker Clubs | Breaks into illicit basement parties inside Cold War vaults and damp U-Bahn tunnels; battles Sub-Golem Bouncers and predatory booking sharks. **Boss: The Monolith** (4-cabinet sound system). | 4-operator FM synthesis, dynamic sidechain compression routing, metallic shrapnel attacks, precision parry counters. | Heavy vault dampening, claustrophobic tunnel slapback, pipe resonances, rib-cage sub pressure. |
| **Act IV: Burnout & Feedback** | ~2.5 hrs \| Abandoned Thermal Power Plant | Creative burnout, blown voice cards, impostor syndrome inside a colossal power station sound clash; feedback warps the floor grid into planar chasms. **Boss: Kira / "VOLT-09"** (modular rival duel). | Granular sampler, infinite-decay freeze reverb, localized time-dilation domes, planar Phase-Bridges & ghost dashes. | Cavernous 4-second concrete decay, industrial transformer hum, metallic grain clouds. |
| **Act V: The Headliner Set** | ~1.5 hrs \| Monolithic Mainstage / Euclid Arena | Marathon 140 BPM live set inside a decommissioned power cathedral where geometry dissolves into an audio-reactive Euclidean plane; routes all four synth engines into a mastering finale. | Master bus mastering chain, chaotic feedback matrix, multi-band splitting, instant cartridge morphing. | High-SPL peak-time dispersion, master-compressed analog warmth, roaring crowd resonance. |

---

## 4. Dark Scale Architecture & Musical Guardrails

To guarantee that combat always sounds like an authentic, atmospheric Berlin electronic performance — never an ugly discordant screech — every stage enforces a **Dark Scale Profile** plus musical bus protection:

### District Dark Scale Map

| District / Encounter | Canonical Scale(s) | Semitone Offsets (from Root) | Emotional & Sonic Signature |
| :--- | :--- | :--- | :--- |
| **Act I: Neukölln WG & Späti Streets** | **Hirajoshi** (primary) / **Aeolian (Natural Minor)** | Hirajoshi: `[0, 2, 3, 7, 8]`<br>Aeolian: `[0, 2, 3, 5, 7, 8, 10]` | Melancholic, cybernetic, rain-slicked twilight — Hirajoshi's Japanese pentatonic `♭3` and `♭6` bridges Aoi's Tokyo origin directly with cold Berlin electronics. |
| **Act I Boss: The Eviction Transformer** | **Phrygian** (Root F / E) | `[0, 1, 3, 5, 7, 8, 10]` | Menacing half-step `♭2` grind against industrial 50 Hz transformer buzz. |
| **Act II: Mauerpark & Kreuzberg DIY** | **Minor Pentatonic** / **Dorian** | Minor Pent: `[0, 3, 5, 7, 10]`<br>Dorian: `[0, 2, 3, 5, 7, 9, 10]` | Dark, hypnotic acid-funk propulsion; zero-clash intervals ideal for heavy BBD tape delay trails. |
| **Act III: U-Bahn & Bunker Clubs** | **Phrygian** (rooms) / **Phrygian Dominant** (*The Monolith*) | Phrygian: `[0, 1, 3, 5, 7, 8, 10]`<br>Phrygian Dom: `[0, 1, 4, 5, 7, 8, 10]` | Classic dark Berlin warehouse techno — relentless root-to-`♭2` bassline tension and ritualistic bunker authority. |
| **Act IV: Thermal Power Plant** | **Locrian** (hazard rooms) / **In Sen** (*Kira / VOLT-09* duel) | Locrian: `[0, 1, 3, 5, 6, 8, 10]`<br>In Sen: `[0, 1, 5, 7, 10]` | Locrian's tritone `♭5` delivers unstable burnout dread; Japanese **In Sen** (`1, ♭2, 4, 5, ♭7`) gives Kira's duel icy, razor-sharp Phrygian intensity. |
| **Act V: Euclid Arena Finale** | **Harmonic Minor** → **Phrygian Dominant** | Harmonic Minor: `[0, 2, 3, 5, 7, 8, 11]` | Monumental cathedral tension with dramatic leading-tone lift during the final Drop Overload — dark, powerful, never cheesy major. |

### Anti-"Ugly Noise Meta" Guardrails
1. **Scale Quantization:** All pitched combat slots quantize cleanly to the active zone's Dark Scale (players can optionally unlock an **"Industrial Free-Pitch"** toggle on noise/FM patches for deliberate dissonant builds).
2. **Perceptual Combat Mastering Bus:** Transparent dynamic EQ & soft-clipping limiter in `synth_dsp` tames harsh 2–5 kHz self-oscillation spikes while keeping aggressive perceived grit; backing stems subtly sidechain-duck around Aoi's attacks.
3. **Harmonic Lock Synergy:** Tuning Slot 1 (`SUB`) and Slot 2 (`LEAD`) to complementary register bands and consonant intervals (root/octave, fifth, minor third, or `♭2` Phrygian tension on boss phases) charges Crowd Resonance **+40% faster** and triggers harmonized combo finishers.

---

## 5. Core Gameplay Loop: "Patch-to-Power" & Generative Firing

### The Portable Rack (4 Active Loadout Slots)

| Slot | Label | Combat Role | Rhythmic Sweet Spot | Generative Default |
| :--- | :--- | :--- | :--- | :--- |
| **Slot 1** | `SUB / BASS` | Heavy / Breaker (shockwaves, stagger, shield shatter) | Quarter-note **Downbeats** (1, 2, 3, 4) | Euclidean `E(3, 8)` or `E(4, 16)` pedal root + `♭2` bounce |
| **Slot 2** | `LEAD / ARP` | Primary / Slash & Beam (high-velocity cutting & arps) | **Eighth-note grooves** / syncopated off-beats (auto-arps 16ths when held) | Euclidean `E(5, 16)` + Arpeggiator (`UpDown` / `PedalRoot`) + Turing Machine |
| **Slot 3** | `PAD / TEXTURE` | Utility / Field (time-dilation domes, Phase-Bridges, barriers, regen) | **Bar / Half-bar** sustained swells | Slow polyphonic dark triad/fifth drone + LFO shimmer |
| **Slot 4** | `PERC / TRIGGER` | Parry / Counter (parry windows, deflections, EMP bursts, phase-step) | **Enemy Telegraph Beats** (visibly pulsed on the bar grid) | Transient impulse / 1-shot rhythmic counter-hit |

### The 4-Bar Drum Machine ("The Beat Engine") & Piano Roll Arpeggiator

Before each stage in the Act Studio, players program two tightly coupled musical layers that **lock in** for the upcoming stage:

1. **4-Bar Drum Machine (`64 Steps = 4 Bars × 16 Steps`, Live Preview):**
   - Players place Kicks, Snares/Claps, Closed/Open Hi-Hats, Rimshots, 808 Cowbells, Rides, Crashes, Metallic Clanks, and Sub-808 Toms over 4 bars locked to the stage's BPM.
   - **Beat-to-Gameplay Mechanics:** Every programmed drum hit drives live combat modifiers deterministically on the `120 Hz` clock: **Kick** creates On-Beat Power Windows (`+40% dmg`, `-30% heat`), **Snare/Clap** creates `+60%` Poise windows & `2×` Parry heat vents (while cueing readable enemy telegraphs), **Closed Hat** boosts movement speed & Dash recharge, **Open Hat** passively cools Voice Heat, **808 Cowbell** doubles Crowd Resonance gain, **Ride** sustains Pad domes & boosts velocity, **Crash** triggers a bar-start projectile-clearing EMP ring, **Rimshot/Clank** lowers Noise-Gate thresholds (`-25%`), and **Sub-808 Tom** adds poise tremors.
   - **Beat Headroom Budget (`35%–85%` Locked Groove Sweet Spot):** Rewards real, dynamic 4-bar Berlin grooves while penalizing empty dead air (`< 25%`) or overstuffed mix clipping (`> 90%`).
2. **4-Beat × 2-Octave Dark-Scale Piano Roll Arpeggiator (Per Synth Slot):**
   - Each of the 4 synth slots (`SUB`, `LEAD`, `PAD`, `PERC`) exposes custom hardware rotary knobs (Base Subtractive parameters in Act I — no FX until Acts II–V) plus an interactive **16-step (4-beat) × 2-octave Piano Roll** quantized strictly to the upcoming stage's Dark Scale.
   - Clicking steps paints exact arpeggiator note pitches with per-step **Accent** (crit/shield-crack) and **Slide** (continuous sweeping Bézier plasma ribbon) toggles, auditioned live together with the 4-bar Drum Machine in the Studio!

### Deterministic Parameter-to-Physics Mapping (With Two-Sided Trade-Offs)

Every knob balances a gain against a tangible combat cost, bounded by two hardware resources shown diegetically on Aoi's hip rig: **Voice Heat** (thermal overload) and **Rack Polyphony / Headroom** (total simultaneous FX & pulse budget).

| Synthesis Parameter | Audio DSP Function | Gameplay / Physics Translation | Trade-Off / Cost | Visual Vector Manifestation |
| :--- | :--- | :--- | :--- | :--- |
| **Waveform: Sine** | Pure fundamental | High radial knockback, blunt omnidirectional shockwaves | Low armor penetration | Smooth circular expansion rings, uniform line weight |
| **Waveform: Sawtooth** | Rich odd + even harmonics | High armor penetration, directional slashes, bleed/DoT | Narrower AoE, low knockback | Jagged chevron arrays, razor-sharp offset splines |
| **Waveform: Square / PWM** | Hollow odd harmonics, variable duty | Wide barrier projection, structural shield crushing | Higher Rack Headroom draw | Thick rectangular beam sweeps, pulse-width line widening |
| **Waveform: Noise** | Flat Gaussian spectrum | Wide-angle scatter, chip damage, shield suppression | Cannot benefit from Harmonic Lock | Dispersed stippled vector points, jittering fragments |
| **Filter Cutoff (Hz)** | Frequency thresholding | **High:** fast, long-range, thin beam.<br>**Low:** short, slow, wide poise-breaking wave. | Range/speed vs. width/stagger | Path length extension vs. broad low-frequency waveband |
| **Filter Resonance (Q)** | Narrow-band peak at cutoff | Higher crit multiplier & armor shred | Narrows sweet-spot hitbox & builds **Voice Heat** (100% = 2s fuse cooldown unless vented by Slot 4 Parry/Duck) | Bright caustic edge glow, micro-jitter along Bézier normals |
| **Envelope: Attack** | Time to peak amplitude | **Fast:** snappy low-damage combo.<br>**Slow:** heavy charge stance with huge damage multiplier. | DPS agility vs. wind-up commitment | Converging targeting reticles, intensifying focal lines |
| **Envelope: Decay / Sustain** | Falloff & held amplitude | Hitbox persistence & continuous channel ticks | Sustains continuous Rack Polyphony drain | Lingering interior cross-hatching, sustained stroke width |
| **Envelope: Release** | Post-release tail | Trailing echo traps & lingering hazard zones | Occupies active voice slots until tail decays | Trailing ghost paths dissolving into background geometry |
| **LFO: Rate & Depth** | Periodic modulation | Oscillates hitbox scale, pulsing waves, serpentine trajectories | Harder precision aiming at high depth | Serpentine sinusoidal paths, pulsing stroke weight |
| **Euclidean `E(k,n)` / Arp** | Algorithmic pulse & pitch sequencing | Burst cadence, syncopation, accent crits, slide sweep arcs | Higher `k` lowers single-hit stagger & raises Polyphony | Rhythmic fanned waveform beams + connected slide ribbons |
| **FX: Tape Delay** | Feedback delay buffer | Spawns phantom vector duplicates repeating attacks with decaying damage | Consumes Rack Polyphony budget | Translucent afterimages trailing original stroke |
| **FX: Granular Freeze** | Micro-loop playback | Freezes enemies in time-dilation fields; solidifies planar Phase-Bridges | High Polyphony + cooldown window | Crystalline polygon fragmentation of surrounding vectors |
| **FX: Bitcrusher / Overdrive** | Sample reduction & clipping | Destroys enemy armor ratings, induces heavy stagger | Accelerates **Voice Heat** buildup | Scanline jitter, vertex discretization, erratic stroke noise |

### Two-Layer Synth Workbench UX (Accessibility + Deep Mastery)
1. **Macro Mode (Default):** Clean 3-knob hardware faceplate per slot (**Edge**, **Reach**, **Tail**) + **Groove Preset** (`Tight`, `Acid 303`, `Euclidean Swarm`, `Hypnotic Turing`) + collectible **Starter Cartridges** found/traded across Berlin. Zero synthesis prerequisite to feel awesome.
2. **Eurorack Patch Bay (Expandable Toggle):** Unlocks full raw control over oscillators, Hz/Q/ms, LFO matrix, Euclidean `(k, n, rot)`, Turing Machine mutation %, Accent/Slide patterns, and `.patch.ron` import/export.
3. **Live Soundcheck Arena:** The Workbench opens as a diegetic split-screen overlay right inside the Studio Hub with an **active holographic target dummy** next to Aoi — turning any knob or MIDI CC encoder immediately fires test pulses showing live DPS, Voice Heat, hitbox geometry, and waveform traces.
4. **In-Combat Rack Banks:** Players carry **2–3 quick-swap Patch Cartridges** and a live **Master Cutoff / Overdrive Macro Wheel** usable mid-combat without pausing.

### Master BPM Clock, Rhythm Feel & Half-Time Drop

Combat runs under a global musical transport (**120–145 BPM** per district):

- **Zero Input Delay (*Hi-Fi Rush* Rule):** Every attack, dash, and parry executes on **frame 1** of input. Never stall player actions waiting for the next musical tick.
- **Slot-Specific On-Beat Windows:** Hitting each slot's rhythmic sweet spot grants an **On-Beat Resonance Multiplier** (up to **1.5× damage**, **40% energy/heat relief**, boosted stroke width, and automatic Accent pulse).
- **Crowd Resonance & Half-Time Drop:** Chaining on-beat hits and Harmonic Locks fills the venue's Resonance Meter. At 100%, triggering **Drop Overload** shifts the music into a massive **Half-Time Drop** — **enemies and projectiles slow to 50%** (locked to the half-time drums) while **Aoi remains at 100% speed** with instant cartridge morphing, zero Voice Heat, and amplified waveform trails. Everything stays mathematically phase-locked to the master BPM.

---

## 6. Enemy Acoustic Counterplay Roster

Enemies function as readable **acoustic puzzles** that organically teach synthesis mechanics:

### Act I Demo Roster (4 Archetypes + 1 Boss)
1. **Ground Hum (Sine / Spacing):** Hovering cast-iron radiator-transformer drone emitting concentric `#FF9E2C` sine knockback rings on quarter-note beats. *Teaches tempo-synced dashing & spacing.*
2. **Static Glitch (Noise / Tracking):** Horizontally jittering `#FF2A85` CRT-scanline humanoid teleporting on 8th/16th ticks. *Teaches high-cutoff `LEAD/ARP` Euclidean bursts & slide sweeps.*
3. **Noise-Gate Turret (Threshold / Charge):** Brutalist acoustic emitter sealed behind a dynamic gate that ignores weak chip hits until struck above a dB/Attack threshold. *Teaches slow-Attack charge strikes or accented `SUB` breakers.*
4. **Club Bouncer / Sub-Golem (Square / Shielded — Act I Elite & Acts III–V):** 9-foot concrete bunker golem with dual 18-inch chest subwoofers projecting opaque `#00F5D4` square-wave shields. *Teaches Overdrive/Square shield breaking & Slot 4 telegraph parries.*
5. **Act I Boss — The Eviction Transformer:** Multi-phase alley industrial transformer substation pulsing Phrygian bass grids, summoning Ground Hums, and cycling overload barriers.

### Campaign Expansion Archetypes (Acts II–IV)
- *Act II:* **Tape Echo Stalker** (delayed shadow clones), **Hi-Pass Drone** (immune to low-frequency sub strikes).
- *Act III:* **Compressor Sentinel** (clamps sustained burst DPS — countered by tight low-sustain percussive transients).
- *Act IV:* **Feedback Swarmer** (multiplies when hit by wet Reverb/Delay — demands dry tight patches), **Phase Canceller** (inverts Pad fields — countered by FM/Noise).

---

## 7. Hardware MIDI & Shareable Patch Ecosystem

- **Live Performance Mode:** Map USB or 5-pin DIN MIDI keyboards, drum pads, or rotary encoders to weapon slots, Rack Banks, and macro filter/overdrive controls.
- **Studio Automation:** MIDI CC knobs map directly to Workbench parameters in real time against the Soundcheck Dummy.
- **Shareable Patch Cartridges (`.patch.ron`):** Human-readable RON files exportable via base64 clipboard strings (full schema in [docs/architecture.md](architecture.md)).
