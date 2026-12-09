//! KRAFTWERK game data schemas: Dark Scales, `.patch.ron` cartridges, 4-Bar Drum Machine,
//! Act I 8-Stage progression, settings, and persistent save profiles.

pub mod beat;
pub mod patch;
pub mod save;
pub mod scale;
pub mod settings;
pub mod zone;

pub use beat::{
    BeatGrooveTier, BeatPattern, DrumInstrument, BEAT_BARS, BEAT_TOTAL_STEPS, STEPS_PER_BAR,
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
}
