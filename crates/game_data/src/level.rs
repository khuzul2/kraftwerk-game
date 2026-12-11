//! Data-driven level, enemy catalog, arena fixture, and campaign manifest schemas (`*.level.ron`, `enemies.ron`).

use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::scale::DarkScale;
use crate::zone::{Act1ZoneId, EnemyKind, StageReward};

const EMBEDDED_ENEMIES_RON: &str = include_str!("../../../assets/config/enemies.ron");
const EMBEDDED_CAMPAIGN_RON: &str = include_str!("../../../assets/levels/campaign_act1.ron");
const EMBEDDED_STUDIO_RON: &str = include_str!("../../../assets/levels/studio_act1.level.ron");
const EMBEDDED_ANECHOIC_RON: &str =
    include_str!("../../../assets/levels/anechoic_chamber.level.ron");
const EMBEDDED_STAGE_01_RON: &str =
    include_str!("../../../assets/levels/stage_01_spaeti_rain.level.ron");
const EMBEDDED_STAGE_02_RON: &str =
    include_str!("../../../assets/levels/stage_02_back_alley.level.ron");
const EMBEDDED_STAGE_03_RON: &str =
    include_str!("../../../assets/levels/stage_03_altbau_hinterhof.level.ron");
const EMBEDDED_STAGE_04_RON: &str =
    include_str!("../../../assets/levels/stage_04_boiler_midboss.level.ron");
const EMBEDDED_STAGE_05_RON: &str =
    include_str!("../../../assets/levels/stage_05_ubahn_tunnel.level.ron");
const EMBEDDED_STAGE_06_RON: &str =
    include_str!("../../../assets/levels/stage_06_relay_perimeter.level.ron");
const EMBEDDED_STAGE_07_RON: &str =
    include_str!("../../../assets/levels/stage_07_switchyard_gauntlet.level.ron");
const EMBEDDED_STAGE_08_RON: &str =
    include_str!("../../../assets/levels/stage_08_substation_boss.level.ron");
const EMBEDDED_BSIDE_RON: &str = include_str!("../../../assets/levels/bside_kotti.level.ron");

fn default_one() -> f32 {
    1.0
}

fn default_gravity() -> f32 {
    34.0
}

fn default_channel_mask() -> u8 {
    0b0000_1111
}

fn default_zone_id() -> Act1ZoneId {
    Act1ZoneId::Stage1SpaetiRain
}

/// Stage camera & physics perspective (`Isometric2To1` legacy or `SideScroll25D` Berlin traversal).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StagePerspective {
    #[default]
    Isometric2To1,
    SideScroll25D,
}

/// Multi-layer Berlin parallax backdrop theme for 2.5D side-scrolling stages.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParallaxTheme {
    #[default]
    NeukoellnRain,
    AltbauShaft,
    BoilerFoundry,
    UBahnTunnel,
    RelayTower,
    SubstationOverdrive,
    AnechoicVoid,
    KottiClub,
}

/// Axis-aligned 2D world-space rectangle (`min <= max` in meters).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(default)]
pub struct WorldRect {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl WorldRect {
    /// Constructs a `WorldRect` from min and max coordinates.
    pub const fn new(min: [f32; 2], max: [f32; 2]) -> Self {
        Self { min, max }
    }

    /// Horizontal span in meters.
    #[inline]
    pub fn width(&self) -> f32 {
        (self.max[0] - self.min[0]).max(0.0)
    }

    /// Vertical span in meters.
    #[inline]
    pub fn height(&self) -> f32 {
        (self.max[1] - self.min[1]).max(0.0)
    }

    /// Center `[x, y]` coordinate of this rectangle.
    #[inline]
    pub fn center(&self) -> [f32; 2] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
        ]
    }

    /// Returns `true` if `p` lies inside or on the boundary of this rectangle.
    #[inline]
    pub fn contains_point(&self, p: Vec2) -> bool {
        p.x >= self.min[0] && p.x <= self.max[0] && p.y >= self.min[1] && p.y <= self.max[1]
    }

    /// Returns `true` if this rectangle overlaps `other`.
    #[inline]
    pub fn intersects(&self, other: &WorldRect) -> bool {
        self.min[0] <= other.max[0]
            && self.max[0] >= other.min[0]
            && self.min[1] <= other.max[1]
            && self.max[1] >= other.min[1]
    }
}

/// Platform solidity & behavior archetype for 2.5D side-scrolling stages.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlatformKind {
    #[default]
    SolidBlock,
    OneWayLedge,
    MovingRail,
    BrittleGrate,
}

/// Static, one-way, moving, or destructible platform geometry in 2.5D side-scrolling levels.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(default)]
pub struct PlatformSpec {
    pub rect: WorldRect,
    pub kind: PlatformKind,
    pub depth_z: f32,
    pub end_offset: [f32; 2],
    pub cycle_bars: u8,
}

/// Climbable vertical ladder/fire-escape shaft in 2.5D side-scrolling levels.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(default)]
pub struct LadderSpec {
    pub x: f32,
    pub y_min: f32,
    pub y_max: f32,
    pub width: f32,
}

/// Beat-synchronized platform subdivision cadence.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BeatSubdiv {
    #[default]
    Quarter,
    Eighth,
}

/// Beat-synchronized platform archetype.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BeatPlatformKind {
    #[default]
    Phasing,
    KickPiston,
    ClankAlternatingA,
    ClankAlternatingB,
}

/// Platform whose solidity or vertical lift locks directly to the 4-bar Drum Machine / BPM clock.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default)]
pub struct BeatPlatformSpec {
    pub rect: WorldRect,
    pub kind: BeatPlatformKind,
    pub active_beats_mask: u8,
    pub subdivision: BeatSubdiv,
    pub piston_lift: f32,
    pub one_way: bool,
}

impl Default for BeatPlatformSpec {
    fn default() -> Self {
        Self {
            rect: WorldRect::default(),
            kind: BeatPlatformKind::Phasing,
            active_beats_mask: 0b0000_1111,
            subdivision: BeatSubdiv::Quarter,
            piston_lift: 0.0,
            one_way: false,
        }
    }
}

/// Channel `3` (Pads) environmental resonance field archetype.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PadZoneKind {
    #[default]
    HarmonicBridge,
    ThermalUpdraft,
    SkyStep,
    LowGravityAura,
}

/// Acoustic traversal zone activated by Channel `3` (`Pads`) harmonic energy.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default)]
pub struct PadZoneSpec {
    pub rect: WorldRect,
    pub kind: PadZoneKind,
    pub lift_force: f32,
    pub min_cutoff_hz: f32,
}

impl Default for PadZoneSpec {
    fn default() -> Self {
        Self {
            rect: WorldRect::default(),
            kind: PadZoneKind::HarmonicBridge,
            lift_force: 18.0,
            min_cutoff_hz: 0.0,
        }
    }
}

/// Target frequency band or mix state required to open a `SpectrumGateSpec`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpectrumBandTarget {
    Low,
    Mid,
    High,
    #[default]
    TotalEnergy,
    MasteredFlow,
}

/// Puzzle gate unlocked by shaping the live 3-band Frequency Spectrum (`Low / Mid / High / Flow`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct SpectrumGateSpec {
    pub rect: WorldRect,
    pub target_band: SpectrumBandTarget,
    pub min_threshold: f32,
    pub max_threshold: Option<f32>,
    pub sustain_secs: f32,
    pub stay_open_once_breached: bool,
    pub label: String,
}

impl Default for SpectrumGateSpec {
    fn default() -> Self {
        Self {
            rect: WorldRect::default(),
            target_band: SpectrumBandTarget::TotalEnergy,
            min_threshold: 0.35,
            max_threshold: None,
            sustain_secs: 0.5,
            stay_open_once_breached: true,
            label: String::new(),
        }
    }
}

/// Poetic camera zoom-out trigger region revealing towering Berlin background monuments.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default)]
pub struct VistaZoneSpec {
    pub trigger_rect: WorldRect,
    pub zoom_scale: f32,
}

impl Default for VistaZoneSpec {
    fn default() -> Self {
        Self {
            trigger_rect: WorldRect::default(),
            zoom_scale: 0.65,
        }
    }
}

/// Enemy AI patrol/hover behavior preset for 2.5D side-scrolling encounters.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum EnemyBehaviorSpec {
    #[default]
    Stationary,
    Patrol { min_x: f32, max_x: f32 },
    HoverSine { amp_y: f32, freq_hz: f32 },
    GuardLedge,
    BossArena,
}

/// Visual environment biome preset for rendering backdrops, lighting, and props.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BiomeKind {
    WgStudio,
    #[default]
    SpaetiStreet,
    AltbauHinterhof,
    BoilerCourtyard,
    UBahnTunnel,
    RelayPerimeter,
    Switchyard,
    SubstationBoss,
    KottiClub,
}

impl BiomeKind {
    /// All canonical Act I biome themes.
    pub const ALL: [BiomeKind; 9] = [
        Self::WgStudio,
        Self::SpaetiStreet,
        Self::AltbauHinterhof,
        Self::BoilerCourtyard,
        Self::UBahnTunnel,
        Self::RelayPerimeter,
        Self::Switchyard,
        Self::SubstationBoss,
        Self::KottiClub,
    ];

    /// Human-readable biome label for editors and HUD overlays.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::WgStudio => "WG Studio",
            Self::SpaetiStreet => "Späti Street",
            Self::AltbauHinterhof => "Altbau Hinterhof",
            Self::BoilerCourtyard => "Boiler Courtyard",
            Self::UBahnTunnel => "U-Bahn Tunnel",
            Self::RelayPerimeter => "Relay Perimeter",
            Self::Switchyard => "Switchyard",
            Self::SubstationBoss => "Substation Boss",
            Self::KottiClub => "Kotti Underground",
        }
    }
}

/// Solid cover obstacle archetype shared across `game_data`, `engine_core`, `vector_render`, and `level_editor`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObstacleKind {
    ConcretePillar,
    SpaetiBollard,
    UBahnBeam,
}

/// Loot dropped when a `SupplyCrate` shatters.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum SupplyDropKind {
    SignalShards(u32),
    BatteryHp(f32),
    CryoHeatVent,
}

/// Canonical base stats for an `EnemyKind`, loaded from `assets/config/enemies.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnemyBaseStats {
    pub kind: EnemyKind,
    pub radius: f32,
    pub max_hp: f32,
    pub max_shield: f32,
    pub gate_threshold: f32,
    pub max_poise: f32,
    pub move_speed: f32,
    pub attack_damage: f32,
    pub attack_cooldown_ticks: u16,
    pub shard_drop: u32,
}

impl EnemyBaseStats {
    /// Built-in fallback defaults if an entry is missing from `enemies.ron`.
    pub const fn fallback_for(kind: EnemyKind) -> Self {
        match kind {
            EnemyKind::SoundcheckDummy => Self {
                kind,
                radius: 0.65,
                max_hp: 500.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 100.0,
                move_speed: 0.0,
                attack_damage: 0.0,
                attack_cooldown_ticks: 9999,
                shard_drop: 0,
            },
            EnemyKind::GroundHum => Self {
                kind,
                radius: 0.55,
                max_hp: 65.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 45.0,
                move_speed: 1.7,
                attack_damage: 12.0,
                attack_cooldown_ticks: 90,
                shard_drop: 3,
            },
            EnemyKind::StaticGlitch => Self {
                kind,
                radius: 0.48,
                max_hp: 52.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 30.0,
                move_speed: 2.2,
                attack_damage: 10.0,
                attack_cooldown_ticks: 75,
                shard_drop: 3,
            },
            EnemyKind::NoiseGateTurret => Self {
                kind,
                radius: 0.62,
                max_hp: 95.0,
                max_shield: 0.0,
                gate_threshold: 32.0,
                max_poise: 60.0,
                move_speed: 0.0,
                attack_damage: 14.0,
                attack_cooldown_ticks: 110,
                shard_drop: 6,
            },
            EnemyKind::SubGolemBouncer => Self {
                kind,
                radius: 0.85,
                max_hp: 160.0,
                max_shield: 110.0,
                gate_threshold: 0.0,
                max_poise: 90.0,
                move_speed: 1.45,
                attack_damage: 18.0,
                attack_cooldown_ticks: 100,
                shard_drop: 10,
            },
            EnemyKind::HiPassDrone => Self {
                kind,
                radius: 0.50,
                max_hp: 68.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 38.0,
                move_speed: 2.9,
                attack_damage: 11.0,
                attack_cooldown_ticks: 72,
                shard_drop: 5,
            },
            EnemyKind::FeedbackSwarmer => Self {
                kind,
                radius: 0.42,
                max_hp: 38.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 24.0,
                move_speed: 3.2,
                attack_damage: 9.0,
                attack_cooldown_ticks: 62,
                shard_drop: 3,
            },
            EnemyKind::PhaseLinker => Self {
                kind,
                radius: 0.68,
                max_hp: 115.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 70.0,
                move_speed: 0.0,
                attack_damage: 10.0,
                attack_cooldown_ticks: 145,
                shard_drop: 8,
            },
            EnemyKind::RadiatorWardenMidBoss => Self {
                kind,
                radius: 1.15,
                max_hp: 460.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 130.0,
                move_speed: 0.0,
                attack_damage: 16.0,
                attack_cooldown_ticks: 78,
                shard_drop: 30,
            },
            EnemyKind::EvictionTransformerBoss => Self {
                kind,
                radius: 1.28,
                max_hp: 720.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 180.0,
                move_speed: 0.0,
                attack_damage: 16.0,
                attack_cooldown_ticks: 74,
                shard_drop: 60,
            },
            EnemyKind::CapacitorTower => Self {
                kind,
                radius: 0.72,
                max_hp: 85.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                max_poise: 65.0,
                move_speed: 0.0,
                attack_damage: 10.0,
                attack_cooldown_ticks: 180,
                shard_drop: 5,
            },
        }
    }
}

/// Complete enemy archetype balance catalog (`assets/config/enemies.ron`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnemyCatalog {
    pub enemies: Vec<EnemyBaseStats>,
}

impl Default for EnemyCatalog {
    fn default() -> Self {
        Self::from_ron_str(EMBEDDED_ENEMIES_RON).expect("embedded enemies.ron must parse")
    }
}

impl EnemyCatalog {
    /// Returns base stats for `kind`, falling back to canonical defaults if absent.
    pub fn get(&self, kind: EnemyKind) -> EnemyBaseStats {
        self.enemies
            .iter()
            .find(|e| e.kind == kind)
            .cloned()
            .unwrap_or_else(|| EnemyBaseStats::fallback_for(kind))
    }

    /// Returns a mutable reference to `kind`'s stats (inserting defaults if missing).
    pub fn get_mut(&mut self, kind: EnemyKind) -> &mut EnemyBaseStats {
        if let Some(idx) = self.enemies.iter().position(|e| e.kind == kind) {
            &mut self.enemies[idx]
        } else {
            self.enemies.push(EnemyBaseStats::fallback_for(kind));
            self.enemies.last_mut().expect("just pushed")
        }
    }

    /// Validates that all enemy base stats are finite and within safe gameplay bounds.
    pub fn validate(&self) -> Result<(), String> {
        for (idx, e) in self.enemies.iter().enumerate() {
            if !e.radius.is_finite() || e.radius <= 0.05 {
                return Err(format!(
                    "EnemyCatalog entry {idx} ({:?}) has invalid radius: {}",
                    e.kind, e.radius
                ));
            }
            if !e.max_hp.is_finite() || e.max_hp <= 0.0 {
                return Err(format!(
                    "EnemyCatalog entry {idx} ({:?}) has invalid max_hp: {}",
                    e.kind, e.max_hp
                ));
            }
            for (field, val) in [
                ("max_shield", e.max_shield),
                ("gate_threshold", e.gate_threshold),
                ("max_poise", e.max_poise),
                ("move_speed", e.move_speed),
                ("attack_damage", e.attack_damage),
            ] {
                if !val.is_finite() || val < 0.0 {
                    return Err(format!(
                        "EnemyCatalog entry {idx} ({:?}) has invalid {field}: {val}",
                        e.kind
                    ));
                }
            }
        }
        Ok(())
    }

    /// Serializes this catalog to human-readable pretty RON, returning an error on failure.
    pub fn try_to_ron_pretty(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialize EnemyCatalog RON: {e}"))
    }

    /// Serializes this catalog to human-readable pretty RON.
    pub fn to_ron_pretty(&self) -> String {
        self.try_to_ron_pretty()
            .unwrap_or_else(|e| format!("/* serialize error: {e} */"))
    }

    /// Deserializes and validates an `EnemyCatalog` from a RON string.
    pub fn from_ron_str(s: &str) -> Result<Self, String> {
        let cat = ron::from_str::<Self>(s)
            .map_err(|e| format!("Failed to parse EnemyCatalog RON: {e}"))?;
        cat.validate()?;
        Ok(cat)
    }

    /// Loads an `EnemyCatalog` from a RON file on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_ron_str(&text)
    }

    /// Saves this `EnemyCatalog` atomically to a RON file on disk.
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let ron = self.try_to_ron_pretty()?;
        crate::write_atomic(path, &ron)
    }
}

/// Single enemy placement inside a wave with optional per-instance stat overrides.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnemySpawnSpec {
    pub kind: EnemyKind,
    pub pos: [f32; 2],
    #[serde(default)]
    pub hp_override: Option<f32>,
    #[serde(default)]
    pub shield_override: Option<f32>,
    #[serde(default)]
    pub poise_override: Option<f32>,
    #[serde(default)]
    pub gate_threshold_override: Option<f32>,
    #[serde(default = "default_one")]
    pub damage_mult: f32,
    #[serde(default = "default_one")]
    pub speed_mult: f32,
    #[serde(default)]
    pub custom_tag: Option<String>,
    #[serde(default)]
    pub behavior: EnemyBehaviorSpec,
}

impl EnemySpawnSpec {
    /// Creates a standard enemy spawn spec with no overrides (`1.0x` multipliers).
    pub fn new(kind: EnemyKind, pos: [f32; 2]) -> Self {
        Self {
            kind,
            pos,
            hp_override: None,
            shield_override: None,
            poise_override: None,
            gate_threshold_override: None,
            damage_mult: 1.0,
            speed_mult: 1.0,
            custom_tag: None,
            behavior: EnemyBehaviorSpec::Stationary,
        }
    }
}

/// One combat wave of enemy spawns.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct WaveDefinition {
    pub enemies: Vec<EnemySpawnSpec>,
    #[serde(default)]
    pub trigger_bounds: Option<WorldRect>,
}

/// Solid cover obstacle placement in arena world coordinates.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct ObstaclePlacement {
    pub kind: ObstacleKind,
    pub pos: [f32; 2],
    pub radius: f32,
}

/// Interactive EMP Voltage Pylon placement in arena world coordinates.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct PylonPlacement {
    pub pos: [f32; 2],
}

/// Destructible Supply Crate placement in arena world coordinates.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct CratePlacement {
    pub pos: [f32; 2],
    pub hp: f32,
    pub drop: SupplyDropKind,
}

/// World cartridge pickup placement.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PickupPlacement {
    pub pos: [f32; 2],
    pub cartridge_index: usize,
    pub label: String,
}

/// Periodic third-rail hazard band configuration (used in U-Bahn tunnels).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct RailSurgeConfig {
    pub y_min: f32,
    pub y_max: f32,
    pub period_bars: u8,
}

/// Interactive studio hub markers (Workbench, Eviction Notice, Soundcheck Dummy).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct StudioMarkers {
    pub workbench_pos: [f32; 2],
    pub eviction_notice_pos: [f32; 2],
    pub dummy_pos: [f32; 2],
}

/// Owned diegetic dialogue or notice beat stored inside a `.level.ron` file.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct OwnedDialogueBeat {
    pub speaker: String,
    pub text: String,
}

/// Complete data-driven level definition loaded from `assets/levels/*.level.ron`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LevelDefinition {
    pub id: String,
    #[serde(default = "default_zone_id")]
    pub zone_id: Act1ZoneId,
    #[serde(default)]
    pub stage_number: Option<u8>,
    pub display_name: String,
    pub subtitle: String,
    #[serde(default)]
    pub biome: BiomeKind,
    pub bpm: f32,
    pub root_midi: u8,
    pub scale: DarkScale,
    #[serde(default)]
    pub rain_level: f32,
    pub arena_half_size: [f32; 2],
    pub entry_point: [f32; 2],
    #[serde(default)]
    pub exit_point: Option<[f32; 2]>,
    #[serde(default)]
    pub studio_markers: Option<StudioMarkers>,
    #[serde(default)]
    pub rail_surge: Option<RailSurgeConfig>,
    #[serde(default)]
    pub obstacles: Vec<ObstaclePlacement>,
    #[serde(default)]
    pub pylons: Vec<PylonPlacement>,
    #[serde(default)]
    pub crates: Vec<CratePlacement>,
    #[serde(default)]
    pub pickups: Vec<PickupPlacement>,
    #[serde(default)]
    pub waves: Vec<WaveDefinition>,
    #[serde(default)]
    pub intel_enemies: String,
    #[serde(default)]
    pub intel_reward: String,
    #[serde(default)]
    pub dialogue: Vec<OwnedDialogueBeat>,
    #[serde(default)]
    pub reward: StageReward,
    #[serde(default)]
    pub perspective: StagePerspective,
    #[serde(default)]
    pub camera_bounds: Option<WorldRect>,
    #[serde(default = "default_gravity")]
    pub gravity: f32,
    #[serde(default)]
    pub parallax_theme: ParallaxTheme,
    #[serde(default = "default_channel_mask")]
    pub initial_channel_mask: u8,
    #[serde(default)]
    pub platforms: Vec<PlatformSpec>,
    #[serde(default)]
    pub ladders: Vec<LadderSpec>,
    #[serde(default)]
    pub beat_platforms: Vec<BeatPlatformSpec>,
    #[serde(default)]
    pub pad_zones: Vec<PadZoneSpec>,
    #[serde(default)]
    pub spectrum_gates: Vec<SpectrumGateSpec>,
    #[serde(default)]
    pub vista_zones: Vec<VistaZoneSpec>,
}

fn check_finite_vec2(label: &str, v: [f32; 2]) -> Result<(), String> {
    if !v[0].is_finite() || !v[1].is_finite() {
        return Err(format!("{label} has non-finite coordinates: [{}, {}]", v[0], v[1]));
    }
    Ok(())
}

fn check_opt_nonneg(label: &str, v: Option<f32>) -> Result<(), String> {
    if let Some(val) = v {
        if !val.is_finite() || val < 0.0 {
            return Err(format!("{label} must be finite and >= 0.0, got {val}"));
        }
    }
    Ok(())
}

fn validate_world_rect(label: &str, r: &WorldRect, max_span: f32) -> Result<(), String> {
    if !r.min[0].is_finite()
        || !r.min[1].is_finite()
        || !r.max[0].is_finite()
        || !r.max[1].is_finite()
    {
        return Err(format!(
            "{label} has non-finite coordinates: min={:?}, max={:?}",
            r.min, r.max
        ));
    }
    if r.min[0] >= r.max[0] || r.min[1] >= r.max[1] {
        return Err(format!(
            "{label} must have min < max on both axes, got min={:?}, max={:?}",
            r.min, r.max
        ));
    }
    let span_x = r.max[0] - r.min[0];
    let span_y = r.max[1] - r.min[1];
    if span_x > max_span || span_y > max_span {
        return Err(format!(
            "{label} span ({span_x:.2} x {span_y:.2}) exceeds max {max_span:.1} m"
        ));
    }
    Ok(())
}

impl LevelDefinition {
    /// Validates all numeric bounds, coordinates, and wave overrides for this level definition.
    pub fn validate(&self) -> Result<(), String> {
        for (axis, dim) in [("arena_half_size[0]", self.arena_half_size[0]), ("arena_half_size[1]", self.arena_half_size[1])] {
            if !dim.is_finite() || !(2.0..=80.0).contains(&dim) {
                return Err(format!("{axis} must be finite and within 2.0..=80.0, got {dim}"));
            }
        }
        if !self.bpm.is_finite() || !(40.0..=240.0).contains(&self.bpm) {
            return Err(format!("bpm must be finite and within 40.0..=240.0, got {}", self.bpm));
        }
            if !self.rain_level.is_finite() || !(0.0..=1.0).contains(&self.rain_level) {
            return Err(format!(
                "rain_level must be finite and within 0.0..=1.0, got {}",
                self.rain_level
            ));
        }
        if !self.gravity.is_finite() || !(1.0..=120.0).contains(&self.gravity) {
            return Err(format!(
                "gravity must be finite and within 1.0..=120.0, got {}",
                self.gravity
            ));
        }
        if let Some(bounds) = self.camera_bounds {
            validate_world_rect("camera_bounds", &bounds, 400.0)?;
        }
        check_finite_vec2("entry_point", self.entry_point)?;
        if let Some(exit) = self.exit_point {
            check_finite_vec2("exit_point", exit)?;
        }
        let bound_min = [-self.arena_half_size[0] - 2.0, -self.arena_half_size[1] - 2.0];
        let bound_max = [self.arena_half_size[0] + 2.0, self.arena_half_size[1] + 2.0];
        let check_point_in_bounds = |label: &str, pt: [f32; 2]| -> Result<(), String> {
            if pt[0] < bound_min[0]
                || pt[0] > bound_max[0]
                || pt[1] < bound_min[1]
                || pt[1] > bound_max[1]
            {
                return Err(format!(
                    "{label} ({:.2}, {:.2}) lies outside arena bounds ({:.2}..={:.2}, {:.2}..={:.2})",
                    pt[0], pt[1], bound_min[0], bound_max[0], bound_min[1], bound_max[1]
                ));
            }
            Ok(())
        };
        check_point_in_bounds("entry_point", self.entry_point)?;
        if let Some(exit) = self.exit_point {
            check_point_in_bounds("exit_point", exit)?;
        }
        if let Some(markers) = self.studio_markers {
            check_finite_vec2("studio_markers.workbench_pos", markers.workbench_pos)?;
            check_finite_vec2(
                "studio_markers.eviction_notice_pos",
                markers.eviction_notice_pos,
            )?;
            check_finite_vec2("studio_markers.dummy_pos", markers.dummy_pos)?;
        }
        if let Some(rs) = self.rail_surge {
            if !rs.y_min.is_finite() || !rs.y_max.is_finite() || rs.y_min > rs.y_max {
                return Err(format!(
                    "rail_surge must have finite y_min <= y_max, got {}..={}",
                    rs.y_min, rs.y_max
                ));
            }
            if rs.period_bars < 1 {
                return Err("rail_surge.period_bars must be >= 1".to_string());
            }
        }
        for (idx, obs) in self.obstacles.iter().enumerate() {
            check_finite_vec2(&format!("obstacles[{idx}].pos"), obs.pos)?;
            if !obs.radius.is_finite() || obs.radius <= 0.05 {
                return Err(format!(
                    "obstacles[{idx}].radius must be finite and > 0.05, got {}",
                    obs.radius
                ));
            }
        }
        for (idx, pylon) in self.pylons.iter().enumerate() {
            check_finite_vec2(&format!("pylons[{idx}].pos"), pylon.pos)?;
        }
        for (idx, cr) in self.crates.iter().enumerate() {
            check_finite_vec2(&format!("crates[{idx}].pos"), cr.pos)?;
            if !cr.hp.is_finite() || cr.hp <= 0.0 {
                return Err(format!(
                    "crates[{idx}].hp must be finite and > 0.0, got {}",
                    cr.hp
                ));
            }
            if let SupplyDropKind::BatteryHp(heal) = cr.drop {
                if !heal.is_finite() || heal < 0.0 {
                    return Err(format!(
                        "crates[{idx}].drop BatteryHp must be finite and >= 0.0, got {heal}"
                    ));
                }
            }
        }
        for (idx, pk) in self.pickups.iter().enumerate() {
            check_finite_vec2(&format!("pickups[{idx}].pos"), pk.pos)?;
        }
        for (w_idx, wave) in self.waves.iter().enumerate() {
            if let Some(bounds) = wave.trigger_bounds {
                validate_world_rect(&format!("waves[{w_idx}].trigger_bounds"), &bounds, 400.0)?;
            }
            for (e_idx, enemy) in wave.enemies.iter().enumerate() {
                let prefix = format!("waves[{w_idx}].enemies[{e_idx}]");
                check_finite_vec2(&format!("{prefix}.pos"), enemy.pos)?;
                check_opt_nonneg(&format!("{prefix}.hp_override"), enemy.hp_override)?;
                check_opt_nonneg(&format!("{prefix}.shield_override"), enemy.shield_override)?;
                check_opt_nonneg(&format!("{prefix}.poise_override"), enemy.poise_override)?;
                check_opt_nonneg(
                    &format!("{prefix}.gate_threshold_override"),
                    enemy.gate_threshold_override,
                )?;
                if !enemy.damage_mult.is_finite() || enemy.damage_mult < 0.0 {
                    return Err(format!(
                        "{prefix}.damage_mult must be finite and >= 0.0, got {}",
                        enemy.damage_mult
                    ));
                }
                if !enemy.speed_mult.is_finite() || enemy.speed_mult < 0.0 {
                    return Err(format!(
                        "{prefix}.speed_mult must be finite and >= 0.0, got {}",
                        enemy.speed_mult
                    ));
                }
                match enemy.behavior {
                    EnemyBehaviorSpec::Patrol { min_x, max_x } => {
                        if !min_x.is_finite() || !max_x.is_finite() || min_x > max_x {
                            return Err(format!(
                                "{prefix}.behavior Patrol must have finite min_x <= max_x, got {min_x}..={max_x}"
                            ));
                        }
                    }
                    EnemyBehaviorSpec::HoverSine { amp_y, freq_hz } => {
                        if !amp_y.is_finite()
                            || amp_y < 0.0
                            || !freq_hz.is_finite()
                            || freq_hz < 0.0
                        {
                            return Err(format!(
                                "{prefix}.behavior HoverSine must have finite non-negative amp_y/freq_hz"
                            ));
                        }
                    }
                    EnemyBehaviorSpec::Stationary
                    | EnemyBehaviorSpec::GuardLedge
                    | EnemyBehaviorSpec::BossArena => {}
                }
            }
        }
        for (idx, plat) in self.platforms.iter().enumerate() {
            validate_world_rect(&format!("platforms[{idx}].rect"), &plat.rect, 400.0)?;
            if !plat.depth_z.is_finite() {
                return Err(format!(
                    "platforms[{idx}].depth_z must be finite, got {}",
                    plat.depth_z
                ));
            }
            check_finite_vec2(&format!("platforms[{idx}].end_offset"), plat.end_offset)?;
        }
        for (idx, lad) in self.ladders.iter().enumerate() {
            if !lad.x.is_finite()
                || !lad.y_min.is_finite()
                || !lad.y_max.is_finite()
                || !lad.width.is_finite()
            {
                return Err(format!("ladders[{idx}] has non-finite values"));
            }
            if lad.y_min >= lad.y_max {
                return Err(format!(
                    "ladders[{idx}] must have y_min < y_max, got {}..={}",
                    lad.y_min, lad.y_max
                ));
            }
            if lad.width <= 0.1 {
                return Err(format!(
                    "ladders[{idx}].width must be > 0.1, got {}",
                    lad.width
                ));
            }
        }
        for (idx, bp) in self.beat_platforms.iter().enumerate() {
            validate_world_rect(&format!("beat_platforms[{idx}].rect"), &bp.rect, 400.0)?;
            if bp.active_beats_mask == 0 {
                return Err(format!(
                    "beat_platforms[{idx}].active_beats_mask must be non-zero"
                ));
            }
            if !bp.piston_lift.is_finite() {
                return Err(format!(
                    "beat_platforms[{idx}].piston_lift must be finite, got {}",
                    bp.piston_lift
                ));
            }
        }
        for (idx, pz) in self.pad_zones.iter().enumerate() {
            validate_world_rect(&format!("pad_zones[{idx}].rect"), &pz.rect, 400.0)?;
            if !pz.lift_force.is_finite() {
                return Err(format!(
                    "pad_zones[{idx}].lift_force must be finite, got {}",
                    pz.lift_force
                ));
            }
            if !pz.min_cutoff_hz.is_finite() || pz.min_cutoff_hz < 0.0 {
                return Err(format!(
                    "pad_zones[{idx}].min_cutoff_hz must be finite and >= 0.0, got {}",
                    pz.min_cutoff_hz
                ));
            }
        }
        for (idx, sg) in self.spectrum_gates.iter().enumerate() {
            validate_world_rect(&format!("spectrum_gates[{idx}].rect"), &sg.rect, 400.0)?;
            if !sg.min_threshold.is_finite() || !(0.0..=1.5).contains(&sg.min_threshold) {
                return Err(format!(
                    "spectrum_gates[{idx}].min_threshold must be within 0.0..=1.5, got {}",
                    sg.min_threshold
                ));
            }
            if let Some(max_t) = sg.max_threshold {
                if !max_t.is_finite()
                    || !(0.0..=1.5).contains(&max_t)
                    || max_t < sg.min_threshold
                {
                    return Err(format!(
                        "spectrum_gates[{idx}].max_threshold must be finite within min_threshold..=1.5, got {max_t}"
                    ));
                }
            }
            if !sg.sustain_secs.is_finite() || sg.sustain_secs < 0.0 {
                return Err(format!(
                    "spectrum_gates[{idx}].sustain_secs must be finite and >= 0.0, got {}",
                    sg.sustain_secs
                ));
            }
        }
        for (idx, vz) in self.vista_zones.iter().enumerate() {
            validate_world_rect(&format!("vista_zones[{idx}].trigger_rect"), &vz.trigger_rect, 400.0)?;
            if !vz.zoom_scale.is_finite() || !(0.35..=1.5).contains(&vz.zoom_scale) {
                return Err(format!(
                    "vista_zones[{idx}].zoom_scale must be finite within 0.35..=1.5, got {}",
                    vz.zoom_scale
                ));
            }
        }
        Ok(())
    }

    /// Serializes this level to human-readable pretty RON, returning an error on failure.
    pub fn try_to_ron_pretty(&self) -> Result<String, String> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialize LevelDefinition RON: {e}"))
    }

    /// Serializes this level to human-readable pretty RON.
    pub fn to_ron_pretty(&self) -> String {
        self.try_to_ron_pretty()
            .unwrap_or_else(|e| format!("/* serialize error: {e} */"))
    }

    /// Deserializes and validates a `LevelDefinition` from a RON string.
    pub fn from_ron_str(s: &str) -> Result<Self, String> {
        let level = ron::from_str::<Self>(s)
            .map_err(|e| format!("Failed to parse LevelDefinition RON: {e}"))?;
        level.validate()?;
        Ok(level)
    }

    /// Loads a `LevelDefinition` from a `.level.ron` file on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_ron_str(&text)
    }

    /// Saves this `LevelDefinition` atomically to a `.level.ron` file on disk.
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let ron = self.try_to_ron_pretty()?;
        crate::write_atomic(path, &ron)
    }
}

/// Ordered Act I campaign manifest (`assets/levels/campaign_act1.ron`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CampaignManifest {
    pub studio_file: String,
    #[serde(default)]
    pub anechoic_file: Option<String>,
    pub stage_files: Vec<String>,
    pub b_side_file: String,
}

impl Default for CampaignManifest {
    fn default() -> Self {
        ron::from_str::<Self>(EMBEDDED_CAMPAIGN_RON).expect("embedded campaign_act1.ron must parse")
    }
}

impl CampaignManifest {
    /// Loads a `CampaignManifest` from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        ron::from_str::<Self>(&text)
            .map_err(|e| format!("Failed to parse CampaignManifest RON: {e}"))
    }

    /// Returns every level filename referenced by the manifest.
    pub fn all_files(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.stage_files.len() + 3);
        out.push(self.studio_file.clone());
        if let Some(ref anechoic) = self.anechoic_file {
            out.push(anechoic.clone());
        }
        out.extend(self.stage_files.iter().cloned());
        out.push(self.b_side_file.clone());
        out
    }
}

/// Loaded campaign registry containing `EnemyCatalog`, `CampaignManifest`, and all `LevelDefinition`s.
#[derive(Debug, Clone)]
pub struct LevelRegistry {
    pub enemies: EnemyCatalog,
    pub manifest: CampaignManifest,
    pub levels: Vec<(String, LevelDefinition)>,
    pub loaded_from_disk: bool,
    pub assets_dir: Option<PathBuf>,
}

impl Default for LevelRegistry {
    fn default() -> Self {
        Self::load_from_disk_or_embedded()
    }
}

impl LevelRegistry {
    /// Resolves the `assets/` directory, prioritizing `exe_dir/assets` before CWD and `target/` parent paths.
    pub fn resolve_assets_dir() -> Option<PathBuf> {
        let mut candidates = Vec::new();
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()));
        if let Some(ref dir) = exe_dir {
            candidates.push(dir.join("assets"));
        }
        candidates.push(PathBuf::from("assets"));
        candidates.push(PathBuf::from("../assets"));
        candidates.push(PathBuf::from("../../assets"));
        if let Some(ref dir) = exe_dir {
            candidates.push(dir.join("../assets"));
            candidates.push(dir.join("../../assets"));
            candidates.push(dir.join("../../../assets"));
        }
        candidates.into_iter().find(|p| {
            p.is_dir() && (p.join("levels").is_dir() || p.join("config").is_dir())
        })
    }

    fn embedded_level_str(filename: &str) -> Option<&'static str> {
        match filename {
            "studio_act1.level.ron" => Some(EMBEDDED_STUDIO_RON),
            "anechoic_chamber.level.ron" => Some(EMBEDDED_ANECHOIC_RON),
            "stage_01_spaeti_rain.level.ron" => Some(EMBEDDED_STAGE_01_RON),
            "stage_02_back_alley.level.ron" => Some(EMBEDDED_STAGE_02_RON),
            "stage_03_altbau_hinterhof.level.ron" => Some(EMBEDDED_STAGE_03_RON),
            "stage_04_boiler_midboss.level.ron" => Some(EMBEDDED_STAGE_04_RON),
            "stage_05_ubahn_tunnel.level.ron" => Some(EMBEDDED_STAGE_05_RON),
            "stage_06_relay_perimeter.level.ron" => Some(EMBEDDED_STAGE_06_RON),
            "stage_07_switchyard_gauntlet.level.ron" => Some(EMBEDDED_STAGE_07_RON),
            "stage_08_substation_boss.level.ron" => Some(EMBEDDED_STAGE_08_RON),
            "bside_kotti.level.ron" => Some(EMBEDDED_BSIDE_RON),
            _ => None,
        }
    }

    /// Loads `enemies.ron`, `campaign_act1.ron`, and all referenced `.level.ron` files from disk
    /// if present, falling back per-file to embedded canonical RON strings.
    pub fn load_from_disk_or_embedded() -> Self {
        let assets_dir = Self::resolve_assets_dir();
        let mut all_from_disk = assets_dir.is_some();

        let enemies = if let Some(ref dir) = assets_dir {
            let path = dir.join("config").join("enemies.ron");
            match EnemyCatalog::load_from_path(&path) {
                Ok(cat) => cat,
                Err(err) => {
                    if path.exists() {
                        log::warn!(
                            "Failed to load {} ({err}); falling back to embedded defaults",
                            path.display()
                        );
                    }
                    all_from_disk = false;
                    EnemyCatalog::default()
                }
            }
        } else {
            EnemyCatalog::default()
        };

        let manifest = if let Some(ref dir) = assets_dir {
            let path = dir.join("levels").join("campaign_act1.ron");
            match CampaignManifest::load_from_path(&path) {
                Ok(m) => m,
                Err(err) => {
                    if path.exists() {
                        log::warn!(
                            "Failed to load {} ({err}); falling back to embedded defaults",
                            path.display()
                        );
                    }
                    all_from_disk = false;
                    CampaignManifest::default()
                }
            }
        } else {
            CampaignManifest::default()
        };

        let mut levels = Vec::new();
        for filename in manifest.all_files() {
            let loaded = if let Some(ref dir) = assets_dir {
                let path = dir.join("levels").join(&filename);
                match LevelDefinition::load_from_path(&path) {
                    Ok(def) => Some(def),
                    Err(err) => {
                        if path.exists() {
                            log::warn!(
                                "Failed to load {} ({err}); falling back to embedded defaults",
                                path.display()
                            );
                        }
                        all_from_disk = false;
                        Self::embedded_level_str(&filename)
                            .and_then(|s| LevelDefinition::from_ron_str(s).ok())
                    }
                }
            } else {
                Self::embedded_level_str(&filename)
                    .and_then(|s| LevelDefinition::from_ron_str(s).ok())
            };

            if let Some(def) = loaded {
                levels.push((filename, def));
            }
        }
        levels.sort_by(|a, b| a.0.cmp(&b.0));

        let loaded_from_disk = all_from_disk && !levels.is_empty();
        Self {
            enemies,
            manifest,
            levels,
            loaded_from_disk,
            assets_dir,
        }
    }

    /// Returns the `LevelDefinition` matching `zone`, if present.
    pub fn level_for_zone(&self, zone: Act1ZoneId) -> Option<&LevelDefinition> {
        self.levels
            .iter()
            .find(|(_, def)| def.zone_id == zone)
            .map(|(_, def)| def)
    }

    /// Loads an arbitrary `.level.ron` file from disk.
    pub fn load_level_file(path: &Path) -> Result<LevelDefinition, String> {
        LevelDefinition::load_from_path(path)
    }
}
