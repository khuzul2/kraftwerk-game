//! Persistent campaign progression, upgrades, unlocks, Beat, and Synth Rack (`save.ron`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::beat::{BeatPattern, DrumInstrument};
use crate::patch::{PatchCartridge, WaveformKind};
use crate::zone::{Act1ZoneId, AoiPaletteId, StageRank};

/// Signal-Shard hardware upgrades purchasable in the Neukölln WG Studio.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
#[serde(default)]
pub struct PlayerUpgrades {
    /// `0..=3` — increases passive Voice Heat cooling rate.
    pub heatsink_lv: u8,
    /// `0..=3` — increases Rack Polyphony headroom budget.
    pub psu_lv: u8,
    /// `0..=3` — increases Aoi's maximum HP.
    pub preamp_hp_lv: u8,
    /// `0..=2` — widens On-Beat Resonance timing windows.
    pub clock_buffer_lv: u8,
    /// `0..=2` — shortens Tempo Dash cooldown.
    pub dash_core_lv: u8,
}

impl PlayerUpgrades {
    /// Signal Shard cost to upgrade from `current_lv` to `current_lv + 1`.
    pub const fn upgrade_cost(current_lv: u8) -> u32 {
        match current_lv {
            0 => 100,
            1 => 200,
            2 => 350,
            _ => 500,
        }
    }

    /// Flat maximum HP bonus from Preamp levels (`0..=3` -> `+0..=+75 HP`).
    pub fn max_hp_bonus(&self) -> f32 {
        f32::from(self.preamp_hp_lv.min(3)) * 25.0
    }

    /// Bonus polyphony headroom voices from PSU levels (`0..=3` -> `+0..=+6`).
    pub fn polyphony_bonus(&self) -> u8 {
        self.psu_lv.min(3) * 2
    }

    /// Passive Voice Heat cooling multiplier (`1.0..=1.6`).
    pub fn heat_cooling_mult(&self) -> f32 {
        1.0 + f32::from(self.heatsink_lv.min(3)) * 0.20
    }

    /// Additive On-Beat window tolerance in normalized beat fraction (`0.0..=+0.06`).
    pub fn beat_window_bonus(&self) -> f32 {
        f32::from(self.clock_buffer_lv.min(2)) * 0.03
    }

    /// Tempo Dash cooldown multiplier (`1.0` down to `0.70`).
    pub fn dash_cd_mult(&self) -> f32 {
        1.0 - f32::from(self.dash_core_lv.min(2)) * 0.15
    }
}

/// Best recorded clear performance for an Act I stage.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct StageRankRecord {
    pub rank: StageRank,
    pub best_time_secs: f32,
    pub beat_accuracy_pct: f32,
    pub parries: u32,
    pub damage_taken: f32,
}

/// Complete persistent player save profile (`save.ron`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct SaveProfile {
    pub highest_unlocked_stage: u8,
    pub cleared_stages: Vec<u8>,
    pub best_ranks: Vec<(u8, StageRankRecord)>,
    pub b_side_unlocked: bool,
    pub b_side_cleared: bool,
    #[serde(default = "default_one_u8")]
    pub highest_unlocked_act: u8,
    #[serde(default)]
    pub cleared_acts: Vec<u8>,
    #[serde(default = "default_channel_mask")]
    pub default_channel_mask: u8,
    pub signal_shards: u32,
    pub upgrades: PlayerUpgrades,
    pub unlocked_oscs: Vec<WaveformKind>,
    pub unlocked_drums: Vec<DrumInstrument>,
    pub unlocked_palettes: Vec<AoiPaletteId>,
    pub selected_palette: AoiPaletteId,
    pub beat: BeatPattern,
    pub rack_slots: [PatchCartridge; 4],
    #[serde(default)]
    pub rack_banks: Option<[[PatchCartridge; 4]; 3]>,
}

fn default_one_u8() -> u8 {
    1
}

fn default_channel_mask() -> u8 {
    0b0000_1111
}

impl Default for SaveProfile {
    fn default() -> Self {
        Self {
            highest_unlocked_stage: 1,
            cleared_stages: Vec::new(),
            best_ranks: Vec::new(),
            b_side_unlocked: false,
            b_side_cleared: false,
            highest_unlocked_act: 1,
            cleared_acts: Vec::new(),
            default_channel_mask: 0b0000_1111,
            signal_shards: 0,
            upgrades: PlayerUpgrades::default(),
            unlocked_oscs: vec![
                WaveformKind::Sine,
                WaveformKind::Sawtooth,
                WaveformKind::Square,
            ],
            unlocked_drums: vec![
                DrumInstrument::Kick,
                DrumInstrument::Snare,
                DrumInstrument::ClosedHat,
                DrumInstrument::OpenHat,
            ],
            unlocked_palettes: vec![AoiPaletteId::OliveClassic],
            selected_palette: AoiPaletteId::OliveClassic,
            beat: BeatPattern::starter_berlin_4x4(),
            rack_slots: PatchCartridge::starter_act1_base_rack(),
            rack_banks: None,
        }
    }
}

impl SaveProfile {
    /// Returns `%APPDATA%\KRAFTWERK\save.ron` on Windows or `$HOME/.config/kraftwerk/save.ron` elsewhere.
    pub fn save_path() -> PathBuf {
        if cfg!(target_os = "windows") {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("KRAFTWERK").join("save.ron");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("kraftwerk")
                .join("save.ron");
        }
        PathBuf::from(".config").join("kraftwerk").join("save.ron")
    }

    /// Returns `true` if a save file already exists on disk.
    pub fn exists() -> bool {
        Self::save_path().exists()
    }

    /// Loads and deserializes a `SaveProfile` from `path`.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("Failed to read save file: {e}"))?;
        let mut profile =
            ron::from_str::<Self>(&text).map_err(|e| format!("Failed to parse save RON: {e}"))?;
        for cart in &mut profile.rack_slots {
            cart.strip_fx_for_act1();
        }
        if let Some(banks) = &mut profile.rack_banks {
            for bank in banks {
                for cart in bank {
                    cart.strip_fx_for_act1();
                }
            }
        }
        profile.highest_unlocked_stage = profile.highest_unlocked_stage.clamp(1, 8);
        profile.highest_unlocked_act = profile.highest_unlocked_act.clamp(1, 5);
        Ok(profile)
    }

    /// Returns all 3 Rack Banks (`[Bank A, Bank B, Bank C]`), falling back to `rack_slots`
    /// for Bank A and starter Act I racks for Banks B & C if `rack_banks` is `None`.
    pub fn effective_rack_banks(&self) -> [[PatchCartridge; 4]; 3] {
        if let Some(banks) = &self.rack_banks {
            banks.clone()
        } else {
            [
                self.rack_slots.clone(),
                PatchCartridge::starter_act1_base_rack(),
                PatchCartridge::starter_act1_base_rack(),
            ]
        }
    }

    /// Stores all 3 Rack Banks and mirrors `banks[0]` into `rack_slots`.
    pub fn set_rack_banks(&mut self, banks: [[PatchCartridge; 4]; 3]) {
        self.rack_slots = banks[0].clone();
        self.rack_banks = Some(banks);
    }

    /// Serializes and writes this `SaveProfile` to `path` atomically, creating parent directories if needed.
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let ron_str = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialize save RON: {e}"))?;
        crate::write_atomic(path, &ron_str)
    }

    /// Loads `SaveProfile` from `Self::save_path()`, or creates a fresh starter profile.
    pub fn load_or_new() -> Self {
        Self::load_from_path(&Self::save_path()).unwrap_or_default()
    }

    /// Saves this `SaveProfile` to `Self::save_path()`.
    pub fn save(&self) -> Result<(), String> {
        self.save_to_path(&Self::save_path())
    }

    /// Returns `true` if campaign Act `act` (`1..=5`) is unlocked in this save profile.
    pub fn is_act_unlocked(&self, act: u8) -> bool {
        (1..=5).contains(&act) && act <= self.highest_unlocked_act.clamp(1, 5)
    }

    /// Marks campaign Act `act` (`1..=5`) cleared and unlocks `act + 1` (up to Act 5).
    pub fn mark_act_cleared(&mut self, act: u8) {
        if !(1..=5).contains(&act) {
            return;
        }
        if !self.cleared_acts.contains(&act) {
            self.cleared_acts.push(act);
            self.cleared_acts.sort_unstable();
        }
        self.highest_unlocked_act = self.highest_unlocked_act.max((act + 1).min(5));
    }

    /// Applies rewards, stage unlocks, oscillator/drum/palette unlocks, and best rank records for
    /// clearing `zone`. Returns human-readable unlock announcement strings for the Victory banner.
    pub fn apply_stage_clear(
        &mut self,
        zone: Act1ZoneId,
        record: StageRankRecord,
    ) -> Vec<String> {
        let mut announcements = Vec::new();
        let reward = zone.stage_unlock_reward();

        if reward.shards > 0 {
            self.signal_shards = self.signal_shards.saturating_add(reward.shards);
            announcements.push(format!("+{} Signal Shards", reward.shards));
        }

        if let Some(stage_num) = zone.stage_number() {
            if !self.cleared_stages.contains(&stage_num) {
                self.cleared_stages.push(stage_num);
                self.cleared_stages.sort_unstable();
            }
            let next_unlock = (stage_num + 1).min(8);
            if next_unlock > self.highest_unlocked_stage {
                self.highest_unlocked_stage = next_unlock;
                announcements.push(format!("Unlocked Stage {next_unlock}"));
            }
            self.upsert_best_rank(stage_num, record);
        } else if zone == Act1ZoneId::BSideKottiUnderground {
            self.b_side_cleared = true;
            self.upsert_best_rank(9, record);
        }

        if let Some(osc) = reward.unlock_osc {
            if !self.unlocked_oscs.contains(&osc) {
                self.unlocked_oscs.push(osc);
                announcements.push(format!("Unlocked Oscillator: {}", osc.name()));
            }
        }

        if let Some(drum) = reward.unlock_drum {
            if !self.unlocked_drums.contains(&drum) {
                self.unlocked_drums.push(drum);
                announcements.push(format!("Unlocked Drum: {}", drum.name()));
            }
        }

        if let Some(palette) = reward.unlock_palette {
            if !self.unlocked_palettes.contains(&palette) {
                self.unlocked_palettes.push(palette);
                announcements.push(format!("Unlocked Jacket Palette: {}", palette.name()));
            }
        }

        if zone == Act1ZoneId::Stage8SubstationBoss {
            self.mark_act_cleared(1);
            if !self.unlocked_palettes.contains(&AoiPaletteId::SodiumIndustrial) {
                self.unlocked_palettes.push(AoiPaletteId::SodiumIndustrial);
                announcements.push(format!(
                    "Unlocked Jacket Palette: {}",
                    AoiPaletteId::SodiumIndustrial.name()
                ));
            }
        }

        if reward.unlocks_b_side && !self.b_side_unlocked {
            self.b_side_unlocked = true;
            announcements.push("Unlocked B-Side: Kotti Underground 142".to_string());
        }

        announcements
    }

    fn upsert_best_rank(&mut self, stage_key: u8, record: StageRankRecord) {
        if let Some((_, existing)) = self.best_ranks.iter_mut().find(|(k, _)| *k == stage_key) {
            let better_rank = record.rank.is_better_than(existing.rank);
            let same_rank_faster =
                record.rank == existing.rank && record.best_time_secs < existing.best_time_secs;
            if better_rank || same_rank_faster {
                *existing = record;
            }
        } else {
            self.best_ranks.push((stage_key, record));
            self.best_ranks.sort_by_key(|(k, _)| *k);
        }
    }
}
