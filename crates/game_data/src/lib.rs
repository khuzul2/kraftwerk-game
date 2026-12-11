//! KRAFTWERK game data schemas: Dark Scales, `.patch.ron` cartridges, 4-Bar Drum Machine,
//! Act I 8-Stage progression, settings, and persistent save profiles.

pub mod beat;
pub mod campaign;
pub mod level;
pub mod patch;
pub mod save;
pub mod scale;
pub mod settings;
pub mod zone;

pub use beat::{
    BeatGrooveTier, BeatPattern, DrumInstrument, StepVelocity, BEAT_BARS, BEAT_TOTAL_STEPS,
    STEPS_PER_BAR,
};
pub use campaign::{ActId, ActInfo, ChannelId};
pub use level::{
    BeatPlatformKind, BeatPlatformSpec, BeatSubdiv, BiomeKind, CampaignManifest, CratePlacement,
    EnemyBaseStats, EnemyBehaviorSpec, EnemyCatalog, EnemySpawnSpec, LadderSpec, LevelDefinition,
    LevelRegistry, ObstacleKind, ObstaclePlacement, OwnedDialogueBeat, PadZoneKind, PadZoneSpec,
    ParallaxTheme, PickupPlacement, PlatformKind, PlatformSpec, PylonPlacement, RailSurgeConfig,
    SpectrumBandTarget, SpectrumGateSpec, StagePerspective, StudioMarkers, SupplyDropKind,
    VistaZoneSpec, WaveDefinition, WorldRect,
};
pub use patch::{
    ArpMode, EnvelopeConfig, EuclideanConfig, FilterConfig, FxNode, GroovePreset, LfoConfig,
    LfoTarget, MacroControls, OscConfig, PatchCartridge, PianoRollPattern, PianoRollStep,
    SequencerConfig, SlotType, SynthEngine, VisualPalette, Waveform, WaveformKind,
};
pub use save::{PlayerUpgrades, SaveProfile, StageRankRecord};
pub use scale::{midi_to_hz, DarkScale, DistrictAudioProfile};
pub use settings::{GameSettings, RainDensity};
pub use zone::{
    Act1ZoneId, AoiAnimState, AoiExpression, AoiPaletteId, DialogueBeat, Difficulty, EnemyKind,
    SoundcheckMode, StageRank, StageReward,
};

/// Atomically writes `contents` to `path` via a sibling `.kraftwerk.tmp` file, `sync_all()`, and `rename`.
pub(crate) fn write_atomic(path: &std::path::Path, contents: &str) -> Result<(), String> {
    use std::io::Write;

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
    }

    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("file"));
    tmp_name.push(".kraftwerk.tmp");
    let tmp_path = path.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to write temporary file {}: {e}",
            tmp_path.display()
        ));
    }

    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to rename {} over {}: {e}",
            tmp_path.display(),
            path.display()
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn starter_cartridges_all_parse_and_roundtrip_base64() {
        let cartridges = PatchCartridge::starter_cartridges();
        assert_eq!(cartridges.len(), 8, "Expected all 8 starter/collectible patches");

        let expected_names = [
            "Neukoelln_Sub_Pulse",
            "Hirajoshi_Acid_Slicer",
            "Rain_Pad_Shimmer",
            "Transient_Rim_Parry",
            "Spaeti_Overdrive_Breaker",
            "Phrygian_303_Venom",
            "Gate_Crusher_Cannon",
            "Berlin_Tape_Echo_Swarm",
        ];

        for (patch, expected_name) in cartridges.iter().zip(expected_names.iter()) {
            assert_eq!(patch.patch_name, *expected_name);

            let encoded = patch
                .to_base64_string()
                .expect("base64 encode should succeed");
            let decoded = PatchCartridge::from_base64_string(&encoded)
                .expect("base64 decode should succeed");
            assert_eq!(patch, &decoded, "Round-trip mismatch for {expected_name}");

            let roll = patch.sequencer.effective_piano_roll(patch.slot_type);
            assert_eq!(roll.steps.len(), 16);
        }
    }

    #[test]
    fn load_directory_reads_all_eight_patch_files() {
        let patches_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("patches");
        let loaded = PatchCartridge::load_directory(&patches_dir);
        assert_eq!(loaded.len(), 8);
        assert_eq!(loaded[0].patch_name, "Neukoelln_Sub_Pulse");
        assert_eq!(loaded[7].patch_name, "Berlin_Tape_Echo_Swarm");
    }

    #[test]
    fn act1_base_rack_has_zero_fx_and_starter_waveforms_only() {
        let rack = PatchCartridge::starter_act1_base_rack();
        assert_eq!(rack.len(), 4);

        for (idx, cart) in rack.iter().enumerate() {
            assert_eq!(cart.slot_type.index(), idx);
            match &cart.engine {
                SynthEngine::Subtractive {
                    osc1,
                    osc2,
                    fx_chain,
                    ..
                } => {
                    assert!(
                        fx_chain.is_empty(),
                        "Act I rack slot {} must have zero FX",
                        cart.patch_name
                    );
                    assert!(osc1.waveform.kind().is_starter());
                    assert!(osc2.waveform.kind().is_starter());
                }
            }
            assert!(cart.sequencer.piano_roll.is_some());

            let encoded = cart.to_base64_string().expect("base64 encode");
            let decoded = PatchCartridge::from_base64_string(&encoded).expect("base64 decode");
            assert_eq!(cart, &decoded);
        }

        // Verify strip_fx_for_act1 clears FX on legacy cartridges
        let mut legacy = PatchCartridge::starter_cartridges().remove(1);
        legacy.strip_fx_for_act1();
        match &legacy.engine {
            SynthEngine::Subtractive { fx_chain, .. } => assert!(fx_chain.is_empty()),
        }
    }

    #[test]
    fn dark_scale_intervals_and_quantization() {
        assert_eq!(DarkScale::Hirajoshi.intervals(), &[0, 2, 3, 7, 8]);
        assert_eq!(DarkScale::Phrygian.intervals(), &[0, 1, 3, 5, 7, 8, 10]);
        assert_eq!(DarkScale::Locrian.intervals(), &[0, 1, 3, 5, 6, 8, 10]);
        assert_eq!(DarkScale::InSen.intervals(), &[0, 1, 5, 7, 10]);

        // Hirajoshi from C4 (60)
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 0, 0), 60);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 1, 0), 62);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 2, 0), 63);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 3, 0), 67);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 4, 0), 68);
        // Wraps cleanly to next octave
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 5, 0), 72);
        // Negative degree wraps downward accurately
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, -1, 0), 56);
        // Clamped to MIDI 24..=108
        assert_eq!(DarkScale::Phrygian.quantize_degree(36, 0, -5), 24);
        assert_eq!(DarkScale::InSen.quantize_degree(84, 25, 4), 108);

        assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-4);
        assert!((midi_to_hz(57.0) - 220.0).abs() < 1e-4);
    }

    #[test]
    fn hex_rgba_and_macro_controls_work() {
        assert_eq!(VisualPalette::parse_hex_rgba("#00F5D4"), [0, 245, 212, 255]);
        assert_eq!(VisualPalette::parse_hex_rgba("#FF2A8580"), [255, 42, 133, 128]);

        let mut patch = PatchCartridge::starter_cartridges().remove(1);
        let macros = MacroControls {
            edge: 0.9,
            reach: 0.85,
            tail: 0.7,
            groove: GroovePreset::EuclideanSwarm,
        };
        macros.apply_to_patch(&mut patch);
        let extracted = MacroControls::from_patch(&patch);
        assert_eq!(extracted.groove, GroovePreset::EuclideanSwarm);
        assert!((extracted.edge - 0.9).abs() < 0.05);
        assert!((extracted.reach - 0.85).abs() < 0.05);
    }

    #[test]
    fn beat_pattern_64_step_headroom_and_bar_copy() {
        let mut empty = BeatPattern::new("Empty");
        assert!(empty.headroom_percent() < 25.0);
        assert_eq!(empty.groove_tier(), BeatGrooveTier::DeadAir);
        assert!((empty.groove_tier().modifier_scale() - 0.55).abs() < f32::EPSILON);

        for preset in [
            BeatPattern::starter_berlin_4x4(),
            BeatPattern::starter_electro_syncopated(),
            BeatPattern::starter_industrial_drive(),
        ] {
            let pct = preset.headroom_percent();
            assert!(
                (35.0..=85.0).contains(&pct),
                "Preset {} headroom {pct:.1}% should sit in 35%..=85% Locked Groove sweet spot",
                preset.name
            );
            assert_eq!(preset.groove_tier(), BeatGrooveTier::LockedGroove);
            assert!((preset.groove_tier().modifier_scale() - 1.0).abs() < f32::EPSILON);
        }

        // Clipping mix > 90%
        let mut clipped = BeatPattern::new("Clipped");
        for step in 0..BEAT_TOTAL_STEPS {
            clipped.set(DrumInstrument::Kick, step, true);
            clipped.set(DrumInstrument::Snare, step, true);
        }
        assert!(clipped.headroom_percent() > 90.0);
        assert_eq!(clipped.groove_tier(), BeatGrooveTier::ClippingMix);
        assert!((clipped.groove_tier().modifier_scale() - 0.40).abs() < f32::EPSILON);

        // Bar copying and toggling
        empty.set(DrumInstrument::Kick, 0, true);
        empty.set(DrumInstrument::Snare, 4, true);
        empty.toggle(DrumInstrument::ClosedHat, 2);
        assert!(empty.get(DrumInstrument::ClosedHat, 2));
        empty.copy_bar_to_all(0);
        for bar in 0..BEAT_BARS {
            let base = bar * STEPS_PER_BAR;
            assert!(empty.get(DrumInstrument::Kick, base));
            assert!(empty.get(DrumInstrument::Snare, base + 4));
            assert!(empty.get(DrumInstrument::ClosedHat, base + 2));
        }

        empty.clear_lane(DrumInstrument::ClosedHat);
        assert!(!empty.get(DrumInstrument::ClosedHat, 2));
        assert!(empty.get(DrumInstrument::Kick, 16));
    }

    #[test]
    fn piano_roll_quantization_across_dark_scales_and_roundtrip() {
        let roll = PianoRollPattern::acid_303_pattern();

        // Step 0 is degree 0, Step 1 is degree 5, Step 2 is rest, Step 12 is degree 9
        assert_eq!(roll.quantize_step(DarkScale::Hirajoshi, 57, 0, 0), Some(57));
        assert_eq!(roll.quantize_step(DarkScale::Hirajoshi, 57, 0, 1), Some(69));
        assert_eq!(roll.quantize_step(DarkScale::Hirajoshi, 57, 0, 2), None);
        assert_eq!(roll.quantize_step(DarkScale::Aeolian, 55, 0, 12), Some(70));
        assert_eq!(roll.quantize_step(DarkScale::Phrygian, 52, 0, 4), Some(64));

        // All default/generated patterns stay strictly within 0..=9 (10-row Hirajoshi grid)
        for slot in [
            SlotType::SubBass,
            SlotType::LeadArp,
            SlotType::PadTexture,
            SlotType::PercTrigger,
        ] {
            let pat = PianoRollPattern::default_for_slot(slot);
            for step in pat.steps {
                if let Some(deg) = step.degree {
                    assert!(deg <= 9, "Slot {slot:?} degree {deg} exceeded 9");
                }
            }
        }
        for mode in [
            ArpMode::Up,
            ArpMode::Down,
            ArpMode::UpDown,
            ArpMode::OctaveBounce,
            ArpMode::PedalRoot,
        ] {
            let pat = PianoRollPattern::from_euclidean_arp(12, 1, mode, 0xFFFF, 0);
            for step in pat.steps {
                if let Some(deg) = step.degree {
                    assert!(deg <= 9, "Mode {mode:?} degree {deg} exceeded 9");
                }
            }
        }

        // RON & Base64 roundtrip on a cartridge with an explicit 16-step PianoRollPattern
        let mut rack = PatchCartridge::starter_act1_base_rack();
        rack[1].sequencer.piano_roll = Some(roll.clone());
        let ron_str = rack[1].to_ron_string().expect("RON serialize");
        let from_ron = PatchCartridge::from_ron_str(&ron_str).expect("RON parse");
        assert_eq!(from_ron.sequencer.piano_roll, Some(roll.clone()));

        let b64 = rack[1].to_base64_string().expect("base64 encode");
        let from_b64 = PatchCartridge::from_base64_string(&b64).expect("base64 decode");
        assert_eq!(from_b64.sequencer.piano_roll, Some(roll));
    }

    #[test]
    fn settings_and_save_profile_roundtrip_and_act1_unlocks() {
        let temp_dir = std::env::temp_dir().join("kraftwerk_game_data_test");
        let _ = std::fs::remove_dir_all(&temp_dir);

        // Settings roundtrip
        let settings_path = temp_dir.join("settings.ron");
        let settings = GameSettings {
            master_vol: 0.72,
            rhythm_offset_ms: -12.5,
            free_pitch_override: true,
            rain_density: RainDensity::High,
            difficulty: Difficulty::BerlinHardcore,
            rhythm_assist: true,
            ..GameSettings::default()
        };
        settings.save_to_path(&settings_path).expect("save settings");
        let loaded_settings = GameSettings::load_from_path(&settings_path);
        assert_eq!(settings, loaded_settings);

        // SaveProfile roundtrip & full 8-stage Act I progression unlocks
        let save_path = temp_dir.join("save.ron");
        let mut profile = SaveProfile::default();
        assert_eq!(profile.unlocked_oscs.len(), 3);
        assert_eq!(profile.unlocked_drums.len(), 4);
        assert_eq!(profile.unlocked_palettes.len(), 1);
        assert_eq!(profile.highest_unlocked_stage, 1);

        for stage in Act1ZoneId::ALL_STAGES {
            let announcements = profile.apply_stage_clear(
                stage,
                StageRankRecord {
                    rank: StageRank::S,
                    best_time_secs: 95.0,
                    beat_accuracy_pct: 91.5,
                    parries: 6,
                    damage_taken: 12.0,
                },
            );
            assert!(!announcements.is_empty());
        }

        // All 8 Act I base oscillators, 11 drums, 4 palettes, and B-Side unlocked!
        assert_eq!(profile.unlocked_oscs.len(), WaveformKind::ALL.len());
        for osc in WaveformKind::ALL {
            assert!(profile.unlocked_oscs.contains(&osc), "Missing osc {osc:?}");
        }
        assert_eq!(profile.unlocked_drums.len(), DrumInstrument::ALL.len());
        for drum in DrumInstrument::ALL {
            assert!(
                profile.unlocked_drums.contains(&drum),
                "Missing drum {drum:?}"
            );
        }
        assert_eq!(profile.unlocked_palettes.len(), AoiPaletteId::ALL.len());
        for pal in AoiPaletteId::ALL {
            assert!(
                profile.unlocked_palettes.contains(&pal),
                "Missing palette {pal:?}"
            );
        }
        assert!(profile.b_side_unlocked);
        assert_eq!(profile.cleared_stages, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(profile.highest_unlocked_stage, 8);
        assert!(profile.signal_shards >= 1630);

        profile.save_to_path(&save_path).expect("save profile");
        let loaded_profile = SaveProfile::load_from_path(&save_path).expect("load profile");
        assert_eq!(profile, loaded_profile);

        // Rack banks fallback & set_rack_banks mirror check
        assert_eq!(SoundcheckMode::HiPass.label(), "Hi-Pass (<600Hz Deflect)");
        let mut banks = loaded_profile.effective_rack_banks();
        banks[0][0].patch_name = "Bank0_Custom_Sub".to_string();
        banks[2][1].patch_name = "Bank2_Custom_Lead".to_string();
        profile.set_rack_banks(banks.clone());
        assert_eq!(profile.rack_slots[0].patch_name, "Bank0_Custom_Sub");
        assert_eq!(profile.effective_rack_banks(), banks);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn beat_pattern_velocity_mute_solo_and_backward_compat() {
        // Legacy RON without accent_lanes, ghost_lanes, muted, soloed must deserialize cleanly
        let legacy_ron = r#"(
            name: "Legacy Beat",
            lanes: (1, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0),
        )"#;
        let mut pat: BeatPattern =
            ron::from_str(legacy_ron).expect("Legacy BeatPattern RON must deserialize");
        assert_eq!(pat.get_velocity(DrumInstrument::Kick, 0), StepVelocity::Normal);
        assert_eq!(pat.get_velocity(DrumInstrument::Kick, 1), StepVelocity::Off);
        assert_eq!(pat.effective_velocity(DrumInstrument::Kick, 0), Some(0.92));

        // Cycle velocity: Off -> Normal -> Accent -> Ghost -> Off
        pat.cycle_velocity(DrumInstrument::ClosedHat, 2);
        assert_eq!(
            pat.get_velocity(DrumInstrument::ClosedHat, 2),
            StepVelocity::Normal
        );
        assert_eq!(
            pat.effective_velocity(DrumInstrument::ClosedHat, 2),
            Some(0.92)
        );

        pat.cycle_velocity(DrumInstrument::ClosedHat, 2);
        assert_eq!(
            pat.get_velocity(DrumInstrument::ClosedHat, 2),
            StepVelocity::Accent
        );
        assert_eq!(
            pat.effective_velocity(DrumInstrument::ClosedHat, 2),
            Some(1.22)
        );

        pat.cycle_velocity(DrumInstrument::ClosedHat, 2);
        assert_eq!(
            pat.get_velocity(DrumInstrument::ClosedHat, 2),
            StepVelocity::Ghost
        );
        assert_eq!(
            pat.effective_velocity(DrumInstrument::ClosedHat, 2),
            Some(0.45)
        );

        pat.cycle_velocity(DrumInstrument::ClosedHat, 2);
        assert_eq!(
            pat.get_velocity(DrumInstrument::ClosedHat, 2),
            StepVelocity::Off
        );
        assert_eq!(pat.effective_velocity(DrumInstrument::ClosedHat, 2), None);

        // copy_bar preserves accents & ghosts
        pat.set_velocity(DrumInstrument::Kick, 0, StepVelocity::Accent);
        pat.set_velocity(DrumInstrument::Snare, 4, StepVelocity::Ghost);
        pat.copy_bar(0, 1);
        assert_eq!(
            pat.get_velocity(DrumInstrument::Kick, 16),
            StepVelocity::Accent
        );
        assert_eq!(
            pat.get_velocity(DrumInstrument::Snare, 20),
            StepVelocity::Ghost
        );

        // Mute & Solo precedence
        pat.muted[DrumInstrument::Kick.index()] = true;
        assert!(!pat.is_lane_audible(DrumInstrument::Kick));
        assert_eq!(pat.effective_velocity(DrumInstrument::Kick, 0), None);
        assert!(pat.is_lane_audible(DrumInstrument::Snare));

        // Solo Snare -> only Snare audible (unless muted)
        pat.muted[DrumInstrument::Kick.index()] = false;
        pat.soloed[DrumInstrument::Snare.index()] = true;
        assert!(pat.is_lane_audible(DrumInstrument::Snare));
        assert!(!pat.is_lane_audible(DrumInstrument::Kick));
        assert_eq!(pat.effective_velocity(DrumInstrument::Kick, 0), None);
        assert_eq!(pat.effective_velocity(DrumInstrument::Snare, 4), Some(0.45));

        // Muted + Soloed stays muted!
        pat.muted[DrumInstrument::Snare.index()] = true;
        assert!(!pat.is_lane_audible(DrumInstrument::Snare));

        // clear_lane clears velocity tiers too
        pat.clear_lane(DrumInstrument::Kick);
        assert_eq!(pat.get_velocity(DrumInstrument::Kick, 0), StepVelocity::Off);
        assert_eq!(pat.accent_lanes[DrumInstrument::Kick.index()], 0);
    }

    #[test]
    fn level_registry_loads_all_act1_levels_and_enemies_from_disk() {
        let reg = LevelRegistry::load_from_disk_or_embedded();
        assert!(
            reg.loaded_from_disk,
            "Expected workspace assets/config/enemies.ron and assets/levels/*.level.ron to load from disk"
        );
        assert_eq!(reg.enemies.enemies.len(), 11);
        assert_eq!(reg.levels.len(), 11);
        assert!(reg
            .level_for_zone(Act1ZoneId::AnechoicChamber)
            .is_some());

        // Verify all zones have a matching LevelDefinition with exact BPM and waves
        for stage in Act1ZoneId::ALL_STAGES {
            let def = reg
                .level_for_zone(stage)
                .unwrap_or_else(|| panic!("Missing level for {stage:?}"));
            assert!(!def.waves.is_empty(), "{stage:?} must have >=1 wave");
            assert!(
                (def.bpm - stage.audio_profile().bpm).abs() < 0.01,
                "BPM mismatch for {stage:?}"
            );
        }

        let studio = reg
            .level_for_zone(Act1ZoneId::NeukoellnWgStudio)
            .expect("Studio level present");
        assert!(studio.studio_markers.is_some());
        assert_eq!(studio.biome, BiomeKind::WgStudio);

        let stage5 = reg
            .level_for_zone(Act1ZoneId::Stage5UBahnTunnel)
            .expect("Stage 5 present");
        assert!(stage5.rail_surge.is_some());

        let stage8 = reg
            .level_for_zone(Act1ZoneId::Stage8SubstationBoss)
            .expect("Stage 8 present");
        assert_eq!(stage8.waves[0].enemies.len(), 5);

        let bside = reg
            .level_for_zone(Act1ZoneId::BSideKottiUnderground)
            .expect("B-Side present");
        assert_eq!(bside.waves.len(), 5);

        // Round-trip LevelDefinition and EnemyCatalog RON
        let roundtrip_lvl = LevelDefinition::from_ron_str(&stage8.to_ron_pretty())
            .expect("LevelDefinition RON roundtrip");
        assert_eq!(stage8, &roundtrip_lvl);

        let roundtrip_cat = EnemyCatalog::from_ron_str(&reg.enemies.to_ron_pretty())
            .expect("EnemyCatalog RON roundtrip");
        assert_eq!(reg.enemies, roundtrip_cat);
    }

    #[test]
    fn level_definition_rejects_nan_bpm_and_degenerate_arena_half_size() {
        let mut base = LevelRegistry::load_from_disk_or_embedded()
            .level_for_zone(Act1ZoneId::Stage1SpaetiRain)
            .expect("Stage 1 level present")
            .clone();

        // Degenerate arena_half_size (0.2, 0.2) must be rejected by from_ron_str
        base.arena_half_size = [0.2, 0.2];
        let degen_ron = base.try_to_ron_pretty().expect("serialize degenerate level");
        let err_arena = LevelDefinition::from_ron_str(&degen_ron)
            .expect_err("Expected degenerate arena_half_size to fail validation");
        assert!(
            err_arena.contains("arena_half_size"),
            "Unexpected error: {err_arena}"
        );

        // NaN BPM must be rejected by from_ron_str
        base.arena_half_size = [12.0, 8.0];
        base.bpm = f32::NAN;
        let nan_ron = base.try_to_ron_pretty().expect("serialize NaN BPM level");
        let err_bpm = LevelDefinition::from_ron_str(&nan_ron)
            .expect_err("Expected NaN bpm to fail validation");
        assert!(err_bpm.contains("bpm"), "Unexpected error: {err_bpm}");

        // EnemyCatalog rejects invalid stats
        let mut cat = EnemyCatalog::default();
        cat.enemies[0].max_hp = 0.0;
        let bad_cat_ron = cat.try_to_ron_pretty().expect("serialize bad catalog");
        assert!(EnemyCatalog::from_ron_str(&bad_cat_ron).is_err());
    }

    #[test]
    fn write_atomic_and_save_to_path_roundtrip_without_leaving_tmp_files() {
        let temp_dir = std::env::temp_dir().join("kraftwerk_atomic_write_test");
        let _ = std::fs::remove_dir_all(&temp_dir);

        let level = LevelRegistry::load_from_disk_or_embedded()
            .level_for_zone(Act1ZoneId::Stage1SpaetiRain)
            .expect("Stage 1 level present")
            .clone();
        let level_path = temp_dir.join("nested").join("test_stage.level.ron");
        level.save_to_path(&level_path).expect("atomic save level");
        let reloaded_level = LevelDefinition::load_from_path(&level_path).expect("reload level");
        assert_eq!(level, reloaded_level);

        let enemies = EnemyCatalog::default();
        let enemies_path = temp_dir.join("nested").join("enemies.ron");
        enemies
            .save_to_path(&enemies_path)
            .expect("atomic save enemies");
        let reloaded_enemies =
            EnemyCatalog::load_from_path(&enemies_path).expect("reload enemies");
        assert_eq!(enemies, reloaded_enemies);

        // Overwrite via write_atomic and ensure no *.kraftwerk.tmp remains
        let raw_path = temp_dir.join("nested").join("raw.txt");
        crate::write_atomic(&raw_path, "first").expect("first write_atomic");
        crate::write_atomic(&raw_path, "second").expect("second write_atomic");
        assert_eq!(std::fs::read_to_string(&raw_path).unwrap(), "second");

        for entry in std::fs::read_dir(temp_dir.join("nested")).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                !name.ends_with(".kraftwerk.tmp"),
                "Found leftover tmp file: {name}"
            );
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn five_act_metadata_channel_ids_and_save_unlock_chain() {
        assert_eq!(ChannelId::ALL.len(), 8);
        assert_eq!(ChannelId::ACT1_ACTIVE.len(), 4);
        for (idx, ch) in ChannelId::ALL.iter().enumerate() {
            assert_eq!(ChannelId::from_index(idx), Some(*ch));
            assert_eq!(ch.key_digit(), (idx + 1) as u8);
            assert_eq!(ch.is_reserved(), idx >= 4);
            assert!(!ch.label().is_empty());
            assert!(!ch.role_label().is_empty());
        }
        assert_eq!(ChannelId::from_index(8), None);

        assert_eq!(ActInfo::ALL.len(), 5);
        assert!(ActId::Act1.info().is_playable);
        for act in [ActId::Act2, ActId::Act3, ActId::Act4, ActId::Act5] {
            assert!(!act.info().is_playable);
            assert!(!act.info().boss_name.is_empty());
            assert!(!act.info().reserved_stem_teaser.is_empty());
        }

        // Anechoic Chamber metadata checks
        let anechoic = Act1ZoneId::AnechoicChamber;
        assert!(anechoic.is_anechoic_chamber());
        assert!(!anechoic.is_combat_stage());
        assert!(anechoic.is_studio_or_sandbox());
        assert_eq!(anechoic.rain_level(), 0.0);
        let prof = anechoic.audio_profile();
        assert!((prof.bpm - 124.0).abs() < 0.01);
        assert_eq!(prof.root_midi, 40); // E2
        assert_eq!(prof.scale, DarkScale::Hirajoshi);

        // SaveProfile backwards compatibility (old RON missing act/channel fields)
        let legacy_save_ron = r#"(
            highest_unlocked_stage: 3,
            cleared_stages: [1, 2],
            signal_shards: 250,
        )"#;
        let mut legacy_profile: SaveProfile =
            ron::from_str(legacy_save_ron).expect("legacy SaveProfile must deserialize");
        assert_eq!(legacy_profile.highest_unlocked_act, 1);
        assert!(legacy_profile.cleared_acts.is_empty());
        assert_eq!(legacy_profile.default_channel_mask, 0b0000_1111);
        assert!(legacy_profile.is_act_unlocked(1));
        assert!(!legacy_profile.is_act_unlocked(2));

        // Clearing Stage 8 automatically calls mark_act_cleared(1) -> unlocks Act 2
        let _ = legacy_profile.apply_stage_clear(
            Act1ZoneId::Stage8SubstationBoss,
            StageRankRecord {
                rank: StageRank::A,
                best_time_secs: 110.0,
                beat_accuracy_pct: 84.0,
                parries: 3,
                damage_taken: 24.0,
            },
        );
        assert!(legacy_profile.cleared_acts.contains(&1));
        assert_eq!(legacy_profile.highest_unlocked_act, 2);
        assert!(legacy_profile.is_act_unlocked(2));
        assert!(!legacy_profile.is_act_unlocked(3));

        // Explicit 5-Act unlock chain caps cleanly at Act 5
        for act in 2..=5 {
            legacy_profile.mark_act_cleared(act);
        }
        assert_eq!(legacy_profile.cleared_acts, vec![1, 2, 3, 4, 5]);
        assert_eq!(legacy_profile.highest_unlocked_act, 5);
        assert!(legacy_profile.is_act_unlocked(5));
    }

    #[test]
    fn side_scroll_25d_level_definition_ron_roundtrip_and_validation() {
        let r1 = WorldRect::new([0.0, 0.0], [10.0, 4.0]);
        let r2 = WorldRect::new([8.0, 2.0], [14.0, 6.0]);
        let r3 = WorldRect::new([20.0, 0.0], [24.0, 2.0]);
        assert!((r1.width() - 10.0).abs() < 1e-5);
        assert!((r1.height() - 4.0).abs() < 1e-5);
        assert_eq!(r1.center(), [5.0, 2.0]);
        assert!(r1.contains_point(glam::Vec2::new(5.0, 2.0)));
        assert!(!r1.contains_point(glam::Vec2::new(12.0, 2.0)));
        assert!(r1.intersects(&r2));
        assert!(!r1.intersects(&r3));

        let mut level = LevelRegistry::load_from_disk_or_embedded()
            .level_for_zone(Act1ZoneId::Stage1SpaetiRain)
            .expect("Stage 1 present")
            .clone();
        level.perspective = StagePerspective::SideScroll25D;
        level.parallax_theme = ParallaxTheme::UBahnTunnel;
        level.camera_bounds = Some(WorldRect::new([-10.0, -5.0], [140.0, 45.0]));
        level.gravity = 34.0;
        level.initial_channel_mask = 0b0000_1111;
        level.platforms.push(PlatformSpec {
            rect: WorldRect::new([0.0, -1.0], [20.0, 0.0]),
            kind: PlatformKind::SolidBlock,
            depth_z: 0.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 4,
        });
        level.ladders.push(LadderSpec {
            x: 12.0,
            y_min: 0.0,
            y_max: 8.0,
            width: 1.2,
        });
        level.beat_platforms.push(BeatPlatformSpec {
            rect: WorldRect::new([14.0, 4.0], [18.0, 4.5]),
            kind: BeatPlatformKind::KickPiston,
            active_beats_mask: 0b0000_0101,
            subdivision: BeatSubdiv::Quarter,
            piston_lift: 3.5,
            one_way: true,
        });
        level.pad_zones.push(PadZoneSpec {
            rect: WorldRect::new([22.0, 0.0], [26.0, 6.0]),
            kind: PadZoneKind::ThermalUpdraft,
            lift_force: 24.0,
            min_cutoff_hz: 600.0,
        });
        level.spectrum_gates.push(SpectrumGateSpec {
            rect: WorldRect::new([30.0, 0.0], [31.5, 5.0]),
            target_band: SpectrumBandTarget::MasteredFlow,
            min_threshold: 0.35,
            max_threshold: Some(0.85),
            sustain_secs: 0.8,
            stay_open_once_breached: true,
            label: "FLOW LOCK".to_string(),
        });
        level.vista_zones.push(VistaZoneSpec {
            trigger_rect: WorldRect::new([40.0, 0.0], [52.0, 12.0]),
            zoom_scale: 0.62,
        });
        level.waves[0].trigger_bounds = Some(WorldRect::new([5.0, -2.0], [25.0, 10.0]));
        level.waves[0].enemies[0].behavior = EnemyBehaviorSpec::Patrol {
            min_x: 6.0,
            max_x: 16.0,
        };

        let ron_str = level.try_to_ron_pretty().expect("serialize 2.5D level");
        let parsed = LevelDefinition::from_ron_str(&ron_str).expect("parse & validate 2.5D level");
        assert_eq!(level, parsed);

        // Validation rejects invalid gravity, empty beat mask, bad ladder, and out-of-range vista zoom
        let mut bad_grav = level.clone();
        bad_grav.gravity = 150.0;
        assert!(bad_grav.validate().is_err());

        let mut bad_beat = level.clone();
        bad_beat.beat_platforms[0].active_beats_mask = 0;
        assert!(bad_beat.validate().is_err());

        let mut bad_ladder = level.clone();
        bad_ladder.ladders[0].width = 0.05;
        assert!(bad_ladder.validate().is_err());

        let mut bad_vista = level.clone();
        bad_vista.vista_zones[0].zoom_scale = 0.1;
        assert!(bad_vista.validate().is_err());

        let mut bad_gate = level;
        bad_gate.spectrum_gates[0].min_threshold = 2.0;
        assert!(bad_gate.validate().is_err());
    }
}
