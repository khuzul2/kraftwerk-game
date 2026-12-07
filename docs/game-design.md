# KINETIC PATCH — Game Design Document (GDD)

> **Status:** Initial Baseline Captured from Source Doc  
> **Source:** [Kraftwerk Game Design & Rust Technical Architecture — 2.5D Vector Synth Action-RPG](https://docs.google.com/document/d/1mxXifaIoujtocbf3TeXM-22LnQbvGpunX3txE-B0K28/edit)

---

## 1. Executive Summary & Core Vision

### High Concept

*KINETIC PATCH* is a standalone 2.5D procedural vector action-RPG where **sound design is combat engineering**. Players step into the boots of a young Japanese aspiring electronic music producer who relocates from suburban Tokyo to Berlin with nothing but a battered backpack synthesizer, high-impedance headphones, and an obsession with analog waveforms.

### Core Thesis: Code-Driven Audio-Visual Unity

Traditional games separate rendering, gameplay logic, and audio into disconnected pipelines. *KINETIC PATCH* unifies them mathematically:

1. **Zero Raster Textures, Zero Sprites:** Every visual element—from character hair strands and brutalist concrete facades to combat projectiles—is evaluated at runtime as analytical curves via GPU compute shaders using `vello` and `wgpu`. The game renders at arbitrary resolutions (including native 4K/8K HiDPI) with zero pixelation and negligible binary footprint.
2. **Bi-Directional DSP-Physics Coupling:** Custom synthesizer patches built by the player run on a hard real-time, lock-free audio synthesis thread (`fundsp` + `cpal`). The audio parameters directly drive physics hitboxes, wind-up timing, and penetration ratings.
3. **Direct Waveform Geometry Ingestion:** Downsampled live time-domain and frequency-domain audio ring buffers deform Bézier spline geometry in real time. Attacks are visual oscilloscopes of their exact sound.

---

## 2. Narrative & World Progression (Tokyo to Berlin)

### Protagonist & Aesthetic Identity

The player controls **Aoi Takahashi**, a 20-year-old producer navigating Berlin's underground music scene. Rendered in a stark, variable-width vector aesthetic inspired by Japanese technical animation, her visual silhouette incorporates:

- Dynamic spring-mass chains governing her oversized flight jacket, asymmetrical bob cut, and utility headphone cable.
- Diegetic neon vector displays embedded directly into her audio rig and jacket trim, illuminating dynamic VU meters, waveform traces, and filter envelope shapes during combat.
- A visual tone transitioning from the cold, rain-slicked isolation of foreign transit terminals to the warm, overdriven cathode glow of underground club basements.

### Cast of Characters

- **Aoi Takahashi:** 20-year-old Tokyo-born hardware synthesizer enthusiast and newcomer producer in Berlin. Intense, reserved, hyper-perceptive of acoustics.
- **Lukas:** Kreuzberg maker-collective engineer and cassette tape trader. Serves as Aoi's hardware technician, providing patch cartridges, modular clone boards, and cynical local wisdom.
- **Kira / "VOLT-09":** Elusive veteran underground live-act performer and rival sound-clash finalist who tests Aoi's rhythmic discipline across abandoned industrial venues.
- **Herr Vogel:** Antagonistic Neukölln tenement landlord and property speculator whose threatening eviction notices manifest as metallic drone swarms in Act I.

---

## 3. Five-Act Progression Arc (~10-Hour Campaign)

### Time & Pacing Budget (~10 Hours Main / ~13–15 Hours Completionist)

- **Gameplay Loop Split:** ~55% real-time combat & vector platform traversal, ~25% Synth Workbench tinkering & patch tuning, and ~20% narrative dialogue & urban exploration.
- **3-Zone Rhythm per Act:**
  1. **1 Safe-House Studio Hub** (patch crafting, dialogue, MIDI hardware testing)
  2. **2 Distinct District Runs** (~35–45 minutes each, culminating in an intermediate mid-boss)
  3. **1 Architectural Boss Set** (~15–20 minute multi-phase kinetic setpiece)
- **B-Side Frequencies (Optional Content):** ~3–4 hours of optional subterranean challenge rooms, tape-trading sidequests, and hidden acoustics unlocking exotic Eurorack utility modules, alternate cosmetic vector palettes, and rare patch cartridges.

### Act-by-Act Breakdown

#### Act I — Arrival & Static (~1.5 hrs | 0:00–1:30 | Neukölln WG & Späti Streets)
- **Premise & Storyboard:** Aoi arrives at Berlin Hauptbahnhof under cold slate-grey rain. She moves into a drafty Neukölln shared flat (*Wohngemeinschaft*) with only an entry-level dual-oscillator subtractive pocket synthesizer and a battered flight jacket. Confronting paralyzing isolation, language barriers, aggressive landlord eviction threats from Herr Vogel, and noisy neighbors, she fights through nighttime neon-lit Späti alleyways against Ground Hums and Static Glitches.
- **Boss / Setpiece:** Mini-Boss — **The Eviction Drone** (an overdriven industrial transformer boss in an alley transformer station).
- **Core Unlocks:** Basic subtractive synthesis (Sine, Saw, Square waveforms), low-pass ladder filtering, ADSR amplitude envelopes, and tempo-synced dash mechanics.
- **Acoustic Environment:** Thin drywall, radiator clicks, rain against single-pane glass, muted sub-bass bleed from neighboring flats, and distant U-Bahn rumbles.

#### Act II — Underground Current (~2.0 hrs | 1:30–3:30 | Mauerpark Flea Markets & Kreuzberg DIY Shops)
- **Premise & Storyboard:** Venturing through Mauerpark flea markets, maker collectives, and DIY synth repair workshops along the Spree canal, Aoi meets Lukas and trades bootleg cassette tapes for scavenged analog components, clone boards, tape delay modules, and combat upgrades. Combat intensifies against dogmatic audio purists, hostile street buskers, and territorial DIY hackers across Kreuzberg.
- **Boss / Setpiece:** **The Resistor Baron** in a derelict boatyard.
- **Core Unlocks:** LFO modulation routing matrix, diode-clipper overdrive, bucket-brigade device (BBD) tape delay, and pulse-width modulation (PWM), unlocking multi-hit rhythmic combos and phantom afterimage clone attacks.
- **Acoustic Environment:** Gritty open-air flea market chatter, acoustic reflections from concrete amphitheaters, cassette tape flutter, and saturated analog warmth.

#### Act III — Subterranean Pressure (~2.5 hrs | 3:30–6:00 | U-Bahn Tunnels & Concrete Bunker Clubs)
- **Premise & Storyboard:** Aoi breaks into the clandestine underground club circuit, playing illicit basement parties within decommissioned Cold War vaults and damp U-Bahn maintenance tunnels. She battles aggressive Club Bouncer / Sub-Golems, exploitative booking sharks, and oppressive sub-bass installations.
- **Boss / Setpiece:** Architectural mid-game climax against **The Monolith** — a 4-cabinet acoustic sound system boss commanding sub-bass shockwaves.
- **Core Unlocks:** 4-operator FM synthesis and dynamic sidechain compression routing, introducing metallic crystalline shrapnel attacks, precise parry counters, and armor-shattering sub-bass shockwaves.
- **Acoustic Environment:** Heavy vault dampening, claustrophobic tunnel slapback delays, metallic pipe resonances, and rib-cage-rattling sub frequencies.

#### Act IV — Burnout & Feedback (~2.5 hrs | 6:00–8:30 | Abandoned Thermal Power Plant)
- **Premise & Storyboard:** Trapped between creative burnout, blown voice chips, and creeping impostor syndrome, Aoi pushes into a colossal abandoned thermal power station for a high-stakes underground sound clash to earn a headline residency slot. Brutalist architecture turns hostile as distorted feedback loops manifest as surreal kinetic vector platform hazards. Aoi confronts rival producer **Kira / "VOLT-09"** in an intense modular duel, earning her respect.
- **Boss / Setpiece:** Modular rival duel vs. **Kira / "VOLT-09"**.
- **Core Unlocks:** Granular audio sampler and infinite-decay freeze reverb, enabling localized time-dilation domes, phase-shift ghost dashes, and temporary floating 2.5D vector platform steps.
- **Acoustic Environment:** Cavernous 4-second concrete decay times, massive industrial transformer hums, metallic grain clouds, and crushing spatial acoustics.

#### Act V — The Headliner Set (~1.5 hrs | 8:30–10:00 | Monolithic Mainstage / Euclid Arena)
- **Premise & Storyboard:** The peak-time marathon live set inside a monolithic decommissioned power cathedral (Euclid Arena) where physical geometry dissolves into an abstract, 2.5D audio-reactive Euclidean plane. Stage, crowd energy, and architecture pulse as a unified visualizer locked to a 140 BPM master transport. In a multi-phase kinetic climb against physical space itself, Aoi routes all four synth engines into a mastering chain finale, triggering Drop Overload to re-sculpt Berlin's architecture into unified harmonic synthesis.
- **Boss / Setpiece:** Multi-stage architectural/spatial finale setpiece.
- **Core Unlocks:** Master bus mastering chain, matrix-routed chaotic feedback loops, multi-band dynamic splitting, and instantaneous patch cartridge morphing.
- **Acoustic Environment:** Flawless high-SPL peak-time acoustic dispersion, master-compressed analog warmth, roaring crowd resonance, and full-spectrum harmonic power.

---

## 4. Core Gameplay Loop: "Patch-to-Power"

### The Portable Rack (4 Active Loadout Slots)

Combat is real-time, directional, and rhythmically quantized. Players configure their synthesizer patch rack inside safe-house studio workbenches or via quick-switch cartridge swaps. Four distinct hardware-style slots map directly to active combat abilities:

| Slot | Hardware Label | Combat Role | Behavior & Purpose |
| :--- | :--- | :--- | :--- |
| **Slot 1** | `SUB / BASS` | Heavy / Breaker | Low-frequency kinetic shockwaves. Ground-grid displacement, structural destruction, enemy posture-meter depletion, and shattering armored shields. |
| **Slot 2** | `LEAD / ARP` | Primary / Slash & Beam | High-velocity directional cutting attacks. Focused acid laser sweeps, piercing saw-waves, and rapid multi-hit arpeggiated dashes. |
| **Slot 3** | `PAD / TEXTURE` | Utility / Field | Long-decay ambient fields. Localized time-dilation domes, phase-shifted vector platform steps, phase cancellation barriers, and health/shield regeneration buffers. |
| **Slot 4** | `PERC / TRIGGER` | Parry / Counter | Transient-heavy single-cycle impulses. Microsecond parry windows, active rhythm deflections, transient EMP bursts, and instantaneous phase-step dodges. |

### Deterministic Parameter-to-Physics Mapping

| Synthesis Parameter | Audio DSP Function | Gameplay / Physics Translation | Visual Vector Manifestation |
| :--- | :--- | :--- | :--- |
| **Waveform: Sine** | Pure fundamental harmonic (no overtones) | High radial knockback, blunt kinetic force, omnidirectional shockwaves | Smooth circular expansion rings, uniform line weight |
| **Waveform: Sawtooth** | Rich odd + even harmonic series | High armor penetration, directional slash arcs, bleed/DoT status | Jagged chevron arrays, razor-sharp offset edge splines |
| **Waveform: Square / PWM** | Hollow odd harmonics, variable duty cycle | Wide barrier projection, structural shield crushing, directional wall sweeps | Thick rectangular beam sweeps, pulse-width line widening |
| **Waveform: Noise** | Flat random Gaussian spectral distribution | Wide-angle shrapnel scatter, continuous chip damage, shield suppression | Dispersed stippled vector points, jittering line fragments |
| **Filter Cutoff (Hz)** | Frequency spectrum thresholding | Projectile velocity, effective strike reach, and beam travel distance | Path length extension, forward projection scaling |
| **Filter Resonance (Q)** | Narrow-band amplification at cutoff | Critical hit multiplier, armor shred; extreme values cause self-oscillation overload | Bright caustic edge glow, micro-jitter along Bézier normal vectors |
| **Envelope: Attack** | Time to reach peak amplitude | Wind-up frame duration; longer attacks dramatically increase damage output | Inward converging targeting reticles, intensifying focal lines |
| **Envelope: Decay / Sustain** | Falloff duration and sustained amplitude | Hitbox persistence, damage tick duration during continuous channeling | Lingering interior cross-hatching, sustained stroke width |
| **Envelope: Release** | Tail duration after key release | Trailing echo traps, hazardous lingering energy fields | Trailing ghost paths that dissolve into background geometry |
| **LFO: Rate & Depth** | Low-frequency periodic parameter cycling | Oscillates hitbox boundary scale, cyclical piercing pulses, projectile flight curves | Serpentine sinusoidal trajectory paths, pulsing stroke weight |
| **FX: Tape Delay** | Time-delayed feedback buffer | Spawns phantom vector duplicates repeating attacks with decaying damage | Semi-transparent afterimages trailing behind original stroke |
| **FX: Granular Freeze** | Micro-loop buffer playback | Freezes enemies in local time-dilation fields; locks physics velocity | Crystalline polygon fragmentation of surrounding vectors |
| **FX: Bitcrusher / Overdrive** | Sample rate / bit reduction & soft clipping | Destroys enemy armor ratings, induces interrupt stagger on heavy units | Scanline jitter, vertex discretization, erratic stroke noise |

### Master BPM Clock & Harmonic Synergy

The combat simulation operates under a global rhythmic transport running between **120 and 145 BPM** depending on the district or active track:

- **Quantization Windows:** Triggering active abilities on musical subdivisions (sixteenth notes, eighth triplets, quarter notes) grants an **On-Beat Resonance Multiplier** (up to **1.5× damage**, zero energy cost penalty, increased stroke width).
- **Crowd Resonance Meter:** Chaining quantized attacks without rhythmic drift charges the venue's Resonance Meter. At 100%, Aoi can trigger **Drop Overload**, dropping game time into **50% slow-motion** while the audio DSP runs uninterrupted at full speed, giving full improvisational control over devastating vector patch combos.

---

## 5. Enemy Archetypes (Baseline Roster)

See [docs/art-bible.md](art-bible.md) for full silhouette, color, and vector sheet specifications.

1. **Ground Hum (Acts I–II):** Low-profile hovering cast-iron electrical transformer drone with exposed copper inductor coils. Emits pulsing concentric amber (`#FF9E2C`) sine-wave rings creating radial kinetic knockback zones across the ground plane.
2. **Static Glitch (Acts I–IV):** Unstable, erratic humanoid silhouette made of horizontally jittering scanline slices and triangular noise shards (`#FF2A85`). Teleports instantaneously between discrete vector coordinates on sixteenth-note musical ticks.
3. **Club Bouncer / Sub-Golem (Acts III–V):** 9-foot-tall brutalist golem built from reinforced concrete bunker chunks and dual 18-inch front-loaded sub-bass speaker cabinets. Projects wide opaque cyan (`#00F5D4`) square-wave barrier shields that absorb attacks unless staggered by overdriven low-frequency square hits.

---

## 6. Hardware MIDI & Shareable Patch Ecosystem

- **Live Performance Mode:** Players can map physical USB or 5-pin DIN MIDI keyboards, drum pads, or rotary encoders to weapon slots and synth parameters.
- **Studio Automation:** In safe-house studio hubs, MIDI CC knobs map directly to filter cutoff, envelope decay, and effect wet/dry mixes.
- **Shareable Patch Cartridges (`.patch.ron`):** Human-readable RON files exportable and shareable via base64 clipboard strings or dynamic runtime loading (full schema in [docs/architecture.md](docs/architecture.md)).
