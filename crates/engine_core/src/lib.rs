//! KRAFTWERK deterministic 120 Hz simulation engine.

pub mod audio_cmd;
pub mod beat_engine;
pub mod clock;
pub mod physics_compiler;
pub mod sequencer;
pub mod sidescroll_sim;
pub mod world;

pub use audio_cmd::{AudioCommand, SfxKind};
pub use beat_engine::{BeatEngine, BeatModifiers, BeatPulseEvents};
pub use clock::{BeatQuality, MasterClock, SIM_DT, SIM_DT_F64, SIM_HZ};
pub use physics_compiler::{CompiledPatchStats, CompiledSpectralProfile};
pub use sequencer::{bjorklund, mask_step, SequencerEvent, SlotSequencer, TuringRegister};
pub use world::{
    ArenaObstacle, AttackSnapshot, BeatPlatformSnapshot, ClockSnapshot, EnemySnapshot,
    FloatingTextSnapshot, GameWorld, HazardKind, HazardSnapshot, ObstacleKind, PadFieldSnapshot,
    PadZoneSnapshot, PhaseTetherSnapshot, PickupKind, PickupSnapshot, PlatformSnapshot,
    PlayerSnapshot, RailSurgeSnapshot, RenderSnapshot, SideScrollSnapshot, SimInput,
    SlideRibbonSnapshot, SlotHudSnapshot, SoundcheckTelemetry, SpectralMixState,
    SpectrumGateSnapshot, SpectrumState, StageClearSummary, SupplyCrate, SupplyDropKind,
    UpgradeKind, VisualEvent, VoltagePylon,
};

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::{
        Act1ZoneId, AoiPaletteId, BeatGrooveTier, BeatPattern, BiomeKind, DarkScale,
        DrumInstrument, EnemyKind, EnemySpawnSpec, LevelDefinition, OwnedDialogueBeat,
        PatchCartridge, PianoRollPattern, PianoRollStep, SaveProfile, SoundcheckMode, StageRank,
        StepVelocity, SynthEngine, WaveDefinition, Waveform, WaveformKind,
    };
    use glam::Vec2;

    #[test]
    fn bjorklund_euclidean_patterns_match_canonical_counts_and_steps() {
        let e38 = bjorklund(3, 8, 0);
        assert_eq!(e38.count_ones(), 3);
        assert!(mask_step(e38, 0));
        assert!(!mask_step(e38, 1));
        assert!(!mask_step(e38, 2));
        assert!(mask_step(e38, 3));
        assert!(mask_step(e38, 6));

        let e516 = bjorklund(5, 16, 0);
        assert_eq!(e516.count_ones(), 5);
        assert!(mask_step(e516, 0));

        let e716 = bjorklund(7, 16, 0);
        assert_eq!(e716.count_ones(), 7);

        let e38_rot1 = bjorklund(3, 8, 1);
        assert_eq!(e38_rot1.count_ones(), 3);
        assert!(mask_step(e38_rot1, 1));
        assert!(mask_step(e38_rot1, 4));
        assert!(mask_step(e38_rot1, 7));
    }

    #[test]
    fn compiled_patch_stats_enforce_two_sided_tradeoffs_and_act1_no_fx() {
        let base = PatchCartridge::starter_cartridges().remove(1);

        let mut high_cut = base.clone();
        let mut low_cut = base.clone();
        let SynthEngine::Subtractive { filter, .. } = &mut high_cut.engine;
        filter.cutoff_hz = 4800.0;
        let SynthEngine::Subtractive { filter, .. } = &mut low_cut.engine;
        filter.cutoff_hz = 260.0;
        let s_high = CompiledPatchStats::compile(&high_cut);
        let s_low = CompiledPatchStats::compile(&low_cut);
        assert!(s_high.range > s_low.range);
        assert!(s_high.projectile_speed > s_low.projectile_speed);
        assert!(s_high.width < s_low.width);
        assert!(s_high.poise_damage < s_low.poise_damage);
        assert!((s_high.cutoff_hz - 4800.0).abs() < 0.01);

        let mut high_q = base.clone();
        let mut low_q = base.clone();
        let SynthEngine::Subtractive { filter, .. } = &mut high_q.engine;
        filter.resonance_q = 0.90;
        let SynthEngine::Subtractive { filter, .. } = &mut low_q.engine;
        filter.resonance_q = 0.15;
        let sq_high = CompiledPatchStats::compile(&high_q);
        let sq_low = CompiledPatchStats::compile(&low_q);
        assert!(sq_high.crit_multiplier > sq_low.crit_multiplier);
        assert!(sq_high.armor_shred > sq_low.armor_shred);
        assert!(sq_high.voice_heat_per_shot > sq_low.voice_heat_per_shot);

        let gate_crusher = &PatchCartridge::starter_cartridges()[6];
        let acid_slicer = &PatchCartridge::starter_cartridges()[1];
        let s_gate = CompiledPatchStats::compile(gate_crusher);
        let s_acid = CompiledPatchStats::compile(acid_slicer);
        assert!(s_gate.windup_ticks > s_acid.windup_ticks);
        assert!(s_gate.base_damage > s_acid.base_damage);
        assert!(s_gate.threshold_power > s_acid.threshold_power);

        let breaker = &PatchCartridge::starter_cartridges()[4];
        let sub = &PatchCartridge::starter_cartridges()[0];
        let s_brk = CompiledPatchStats::compile(breaker);
        let s_sub = CompiledPatchStats::compile(sub);
        assert!(s_brk.shield_break_mult > s_sub.shield_break_mult);
        assert!(s_brk.voice_heat_per_shot > s_sub.voice_heat_per_shot);

        // Act I No-FX enforcement strips delay & overdrive bonuses
        let tape_echo = &PatchCartridge::starter_cartridges()[7];
        let s_tape_full = CompiledPatchStats::compile(tape_echo);
        let s_tape_act1 = CompiledPatchStats::compile_act1(tape_echo);
        assert!(s_tape_full.delay_echo_count >= 2);
        assert_eq!(s_tape_act1.delay_echo_count, 0);
        assert_eq!(s_tape_act1.delay_echo_ticks, 0);

        // All 8 Waveform variants compile cleanly without NaN
        for wf in WaveformKind::ALL {
            let mut p = base.clone();
            let SynthEngine::Subtractive { osc1, .. } = &mut p.engine;
            osc1.waveform = wf.default_waveform();
            let stats = CompiledPatchStats::compile_act1(&p);
            assert!(stats.base_damage.is_finite() && stats.base_damage > 0.0);
            assert!(stats.shield_break_mult.is_finite());
        }
    }

    #[test]
    fn beat_engine_fires_unlocked_drums_and_scales_with_headroom() {
        let mut engine = BeatEngine::new();
        let starter_drums = [
            DrumInstrument::Kick,
            DrumInstrument::Snare,
            DrumInstrument::ClosedHat,
            DrumInstrument::OpenHat,
        ];

        // Pattern has Kick + CrashCymbal on step 0, OpenHat on step 2, Cowbell on step 4
        let mut locked = BeatPattern::starter_berlin_4x4();
        locked.set(DrumInstrument::CrashCymbal, 0, true); // Locked in `starter_drums`!
        assert_eq!(locked.groove_tier(), BeatGrooveTier::LockedGroove);

        let (cmds, pulses) = engine.step_on_sixteenth(&locked, 0, &starter_drums, false, false);
        // CrashCymbal is NOT in starter_drums -> must NOT trigger!
        assert!(cmds.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::Kick,
                ..
            }
        )));
        assert!(!cmds.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::CrashCymbal,
                ..
            }
        )));
        assert!(!pulses.crash_emp_clear);
        assert!(pulses.kick_ring);
        assert!(engine.modifiers.last_fired_drums[DrumInstrument::Kick.index()]);
        assert!(!engine.modifiers.last_fired_drums[DrumInstrument::CrashCymbal.index()]);
        let locked_kick_ticks = engine.modifiers.kick_window_ticks;
        let locked_hat_bonus = engine.modifiers.hat_speed_bonus;

        // DeadAir pattern (< 25% headroom -> 0.55x scale)
        let mut dead_air = BeatPattern::new("Sparse");
        dead_air.set(DrumInstrument::Kick, 0, true);
        dead_air.set(DrumInstrument::ClosedHat, 0, true);
        assert_eq!(dead_air.groove_tier(), BeatGrooveTier::DeadAir);
        let mut dead_engine = BeatEngine::new();
        let _ = dead_engine.step_on_sixteenth(&dead_air, 0, &starter_drums, false, false);
        assert!(dead_engine.modifiers.kick_window_ticks < locked_kick_ticks);
        assert!(dead_engine.modifiers.hat_speed_bonus < locked_hat_bonus);

        // ClippingMix pattern (> 90% headroom -> 0.40x scale + elevated glitch aggro)
        let mut clipped = BeatPattern::new("Clipped");
        for s in 0..64 {
            clipped.set(DrumInstrument::Kick, s, true);
            clipped.set(DrumInstrument::Snare, s, true);
            clipped.set(DrumInstrument::ClosedHat, s, true);
        }
        assert_eq!(clipped.groove_tier(), BeatGrooveTier::ClippingMix);
        let mut clip_engine = BeatEngine::new();
        let _ = clip_engine.step_on_sixteenth(&clipped, 0, &starter_drums, false, false);
        assert!(clip_engine.modifiers.kick_window_ticks < dead_engine.modifiers.kick_window_ticks);
        assert!(clip_engine.modifiers.glitch_aggro_mult > 1.2);

        // Half-Time Drop skips odd-16th ClosedHat while keeping Kick/Snare heavy
        let (ht_cmds, _) = engine.step_on_sixteenth(&clipped, 1, &starter_drums, true, false);
        assert!(!ht_cmds.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::ClosedHat,
                ..
            }
        )));
        assert!(ht_cmds.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::Kick,
                velocity
            } if (*velocity - 1.0).abs() < f32::EPSILON
        )));
    }

    #[test]
    fn piano_roll_sequencer_quantizes_two_octaves_in_dark_scale() {
        let mut patch = PatchCartridge::starter_act1_base_rack()[1].clone();
        let mut roll = PianoRollPattern::empty();
        // Step 0: degree 0 (root); Step 1: rest; Step 2: degree 12 (2nd octave in 5-note Hirajoshi = +2 octaves + 2nd degree)
        roll.steps[0] = PianoRollStep {
            degree: Some(0),
            accent: true,
            slide: false,
        };
        roll.steps[2] = PianoRollStep {
            degree: Some(12),
            accent: false,
            slide: true,
        };
        patch.sequencer.piano_roll = Some(roll);
        patch.sequencer.octave_offset = 0;

        let mut seq = SlotSequencer::new(1);

        // Step 0 quantized in Hirajoshi from A3 (57) -> 57
        let ev0 = seq
            .step_patch(&patch, 0, 57, DarkScale::Hirajoshi, false, false, false)
            .expect("Step 0 must trigger");
        assert_eq!(ev0.midi_note, 57);
        assert!(ev0.accent);
        assert_eq!(seq.last_step_idx, 0);

        // Step 1 is a rest when not force_triggered
        let ev1 = seq.step_patch(&patch, 1, 57, DarkScale::Hirajoshi, false, false, false);
        assert!(ev1.is_none());

        // Force-trigger on rest step 1 snaps immediately to next active note (step 2 -> degree 12,
        // clamped to 9 = top of 2 octaves on 5-note Hirajoshi matching piano_roll.rs!)
        let ev1_forced = seq
            .step_patch(&patch, 1, 57, DarkScale::Hirajoshi, false, true, false)
            .expect("Force trigger must find next active step");
        assert_eq!(ev1_forced.step_idx, 2);
        assert_eq!(
            ev1_forced.midi_note,
            DarkScale::Hirajoshi.quantize_degree(57, 9, 0)
        );
        assert!(ev1_forced.slide);

        // On 7-note Aeolian (14 rows: 0..=13), degree 12 stays 12 without clamping
        let ev_aeolian = seq
            .step_patch(&patch, 2, 55, DarkScale::Aeolian, false, false, false)
            .expect("Step 2 must trigger in Aeolian");
        assert_eq!(
            ev_aeolian.midi_note,
            DarkScale::Aeolian.quantize_degree(55, 12, 0)
        );

        // Free pitch override on 5-note Hirajoshi uses clamped degree 9 -> chromatic +9 semitones
        let ev_free = seq
            .step_patch(&patch, 2, 57, DarkScale::Hirajoshi, true, false, false)
            .expect("Step 2 must trigger");
        assert_eq!(ev_free.midi_note, 57 + 9);
    }

    #[test]
    fn stage_lock_in_blocks_patch_and_beat_edits_during_combat_stage() {
        let mut world = GameWorld::new();
        assert_eq!(world.zone(), Act1ZoneId::NeukoellnWgStudio);

        // Allowed in Studio
        let new_beat = BeatPattern::starter_electro_syncopated();
        assert!(world.set_beat_pattern(new_beat.clone()));
        assert!(world.set_soundcheck_mode(SoundcheckMode::Shielded));
        assert!(world.set_studio_preview(true, 1));
        assert!(world.set_palette(AoiPaletteId::OliveClassic));

        let custom_patch = PatchCartridge::starter_act1_base_rack()[1].clone();
        assert!(world.set_slot_patch(1, custom_patch.clone()));

        // Enter Stage 1 -> Stage Lock-In active!
        assert!(world.enter_stage(Act1ZoneId::Stage1SpaetiRain));
        assert_eq!(world.zone(), Act1ZoneId::Stage1SpaetiRain);

        assert!(!world.set_slot_patch(1, custom_patch));
        assert!(!world.set_beat_pattern(BeatPattern::starter_industrial_drive()));
        assert!(!world.purchase_upgrade(UpgradeKind::Heatsink));
        assert!(!world.set_palette(AoiPaletteId::OliveClassic));
        assert!(!world.set_soundcheck_mode(SoundcheckMode::Standard));
        assert!(!world.set_studio_preview(true, 0));
    }

    #[test]
    fn acoustic_counterplay_hi_pass_feedback_phase_linker_and_pylon_emp() {
        // 1) HiPassDrone deflects cutoff < 600 Hz (unless Noise) and takes damage from high cutoff
        let mut w_hipass = GameWorld::new();
        let profile = SaveProfile {
            highest_unlocked_stage: 8,
            ..Default::default()
        };
        w_hipass.apply_save_profile(&profile);

        let mut low_cut_patch = PatchCartridge::starter_act1_base_rack()[1].clone();
        let SynthEngine::Subtractive { filter, .. } = &mut low_cut_patch.engine;
        filter.cutoff_hz = 320.0;
        assert!(w_hipass.set_slot_patch(1, low_cut_patch));
        assert!(w_hipass.enter_stage(Act1ZoneId::Stage5UBahnTunnel));

        let drone_initial = w_hipass
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::HiPassDrone)
            .expect("HiPassDrone present in Stage 5")
            .clone();

        let mut saw_deflect = false;
        for t in 0..180u32 {
            let snap = w_hipass.snapshot();
            let drone = snap
                .enemies
                .iter()
                .find(|e| e.id == drone_initial.id)
                .expect("Drone should survive deflected low-pass shots");
            if snap.floating_texts.iter().any(|f| f.text.contains("DEFLECT")) {
                saw_deflect = true;
                break;
            }
            let dir = (drone.pos - snap.player.pos).normalize_or_zero();
            w_hipass.step(&SimInput {
                move_vec: dir,
                aim_world: drone.pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t.is_multiple_of(16), false, false],
                ..Default::default()
            });
        }
        let snap_after_low = w_hipass.snapshot();
        let drone_after_low = snap_after_low
            .enemies
            .iter()
            .find(|e| e.id == drone_initial.id)
            .expect("Drone should survive deflected low-pass shots");
        assert!(
            (drone_after_low.hp - drone_initial.hp).abs() < 0.01,
            "HiPassDrone should deflect < 600 Hz shots"
        );
        assert!(saw_deflect, "Expected LOW-PASS DEFLECT! floating text");

        // 2) FeedbackSwarmer heals +10 HP when hit by release_ms > 150.0
        let mut w_fb = GameWorld::new();
        let p2 = SaveProfile {
            highest_unlocked_stage: 8,
            beat: BeatPattern::new("Empty"),
            ..Default::default()
        };
        w_fb.apply_save_profile(&p2);
        let mut slow_rel_patch = PatchCartridge::starter_act1_base_rack()[1].clone();
        let SynthEngine::Subtractive { envelope, .. } = &mut slow_rel_patch.engine;
        envelope.release_ms = 280.0;
        assert!(w_fb.set_slot_patch(1, slow_rel_patch));
        let mut chip_perc = PatchCartridge::starter_act1_base_rack()[3].clone();
        let SynthEngine::Subtractive { filter, .. } = &mut chip_perc.engine;
        filter.resonance_q = 0.0;
        assert!(w_fb.set_slot_patch(3, chip_perc));
        assert!(w_fb.enter_stage(Act1ZoneId::Stage2BackAlley));

        // First chip a swarmer with a single off-beat Slot 3 tap so its HP is below max
        let swarmer_id = w_fb
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::FeedbackSwarmer)
            .expect("Swarmer present in Stage 2")
            .id;
        let sw_max_hp = w_fb
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.id == swarmer_id)
            .unwrap()
            .max_hp;
        let mut fired_chip = false;
        for _t in 0..240u32 {
            let snap = w_fb.snapshot();
            let sw = snap
                .enemies
                .iter()
                .find(|e| e.id == swarmer_id)
                .expect("Swarmer alive");
            if sw.hp < sw_max_hp {
                break;
            }
            let dist = sw.pos.distance(snap.player.pos);
            let off_beat = (w_fb.clock().beat_phase - 0.25).abs() < 0.05;
            let fire = !fired_chip && dist <= 2.4 && off_beat;
            if fire {
                fired_chip = true;
            }
            w_fb.step(&SimInput {
                move_vec: (sw.pos - snap.player.pos).normalize_or_zero(),
                aim_world: sw.pos,
                slot_just_pressed: [false, false, false, fire],
                ..Default::default()
            });
        }
        let hp_before_feedback = w_fb
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.id == swarmer_id)
            .expect("Swarmer alive")
            .hp;
        assert!(hp_before_feedback < sw_max_hp, "Swarmer should be chipped first");
        // Now hit with long-release LeadArp (> 150 ms)
        let mut saw_feedback = false;
        for t in 0..120u32 {
            let snap = w_fb.snapshot();
            let sw = snap
                .enemies
                .iter()
                .find(|e| e.id == swarmer_id)
                .expect("Swarmer alive");
            if snap.floating_texts.iter().any(|f| f.text.contains("FEEDBACK")) {
                saw_feedback = true;
                break;
            }
            w_fb.step(&SimInput {
                move_vec: (sw.pos - snap.player.pos).normalize_or_zero(),
                aim_world: sw.pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t.is_multiple_of(14), false, false],
                ..Default::default()
            });
        }
        let hp_after_feedback = w_fb
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.id == swarmer_id)
            .expect("Swarmer alive")
            .hp;
        assert!(saw_feedback, "Expected FEEDBACK! heal trigger");
        assert!(hp_after_feedback > hp_before_feedback);

        // 3) PhaseLinker projects phase tethers onto allies in Stage 6
        let mut w_phase = GameWorld::new();
        let p6 = SaveProfile {
            highest_unlocked_stage: 8,
            ..Default::default()
        };
        w_phase.apply_save_profile(&p6);
        assert!(w_phase.enter_stage(Act1ZoneId::Stage6RelayPerimeter));
        w_phase.step(&SimInput::default());
        let snap6 = w_phase.snapshot();
        assert!(!snap6.phase_tethers.is_empty());
        assert!(snap6.enemies.iter().any(|e| e.tethered_shielded));

        // 4) VoltagePylon EMP detonation on SubBass / Accent hit in Stage 1
        let mut w_pylon = GameWorld::new();
        assert!(w_pylon.enter_stage(Act1ZoneId::Stage1SpaetiRain));
        let pylon_pos = w_pylon.snapshot().pylons[0].pos;
        let mut triggered_emp = false;
        for t in 0..220 {
            let snap = w_pylon.snapshot();
            let dir = (pylon_pos - snap.player.pos).normalize_or_zero();
            let close = snap.player.pos.distance(pylon_pos) < 2.2;
            let cmds = w_pylon.step(&SimInput {
                move_vec: if close { Vec2::ZERO } else { dir },
                aim_world: pylon_pos,
                slot_just_pressed: [close && t % 15 == 0, false, false, false],
                ..Default::default()
            });
            if cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::SfxEvent(SfxKind::PylonEmp)))
            {
                triggered_emp = true;
                break;
            }
        }
        assert!(triggered_emp, "SubBass hit on charged VoltagePylon must trigger EMP");
        assert!(w_pylon.snapshot().pylons[0].charge < 1.0);
    }

    #[test]
    fn determinism_10000_ticks_produces_identical_state_hashes() {
        let mut w1 = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
        let mut w2 = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);

        for tick in 0..10_000u64 {
            let angle = (tick as f32) * 0.031;
            let input = SimInput {
                move_vec: Vec2::new(angle.cos(), (angle * 0.7).sin()),
                aim_world: Vec2::new(angle.sin() * 6.0, angle.cos() * 4.0),
                slot_held: [
                    tick % 40 < 10,
                    true,
                    tick % 240 == 50,
                    tick % 90 == 12,
                ],
                slot_just_pressed: [
                    tick % 60 == 0,
                    tick % 45 == 0,
                    tick % 240 == 0,
                    tick % 90 == 0,
                ],
                dash_pressed: tick % 75 == 0,
                drop_overload_pressed: tick % 500 == 0,
                bank_next_pressed: tick % 300 == 0,
                interact_pressed: false,
                workbench_open: false,
                macro_cutoff_delta: 0.0,
                macro_drive_delta: 0.0,
                ..Default::default()
            };

            let c1 = w1.step(&input);
            let c2 = w2.step(&input);
            assert_eq!(
                c1.len(),
                c2.len(),
                "Audio command count diverged at tick {tick}"
            );

            if tick % 500 == 499 {
                assert_eq!(
                    w1.state_hash(),
                    w2.state_hash(),
                    "State hash diverged at tick {tick}"
                );
            }
        }

        assert_eq!(w1.state_hash(), w2.state_hash());
    }

    #[test]
    fn full_act1_eight_stages_plus_midboss_and_final_boss_clear_with_unlocks() {
        let mut world = GameWorld::new();
        assert_eq!(world.zone(), Act1ZoneId::NeukoellnWgStudio);

        // Verify Soundcheck Dummy telemetry in Studio
        for t in 0..60 {
            let snap = world.snapshot();
            let dummy = snap
                .enemies
                .iter()
                .find(|e| e.kind == EnemyKind::SoundcheckDummy)
                .expect("Soundcheck dummy must exist in Studio");
            world.step(&SimInput {
                aim_world: dummy.pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t == 0, false, false],
                ..Default::default()
            });
        }
        assert!(world.snapshot().soundcheck.total_hits > 0);

        // Tune Slot 1 SubBass attack slightly slower in Studio so it effortlessly breaches Noise-Gate Turrets
        let mut sub_patch = world.slot_patch(0).unwrap().clone();
        let SynthEngine::Subtractive { envelope, .. } = &mut sub_patch.engine;
        envelope.attack_ms = 65.0;
        assert!(world.set_slot_patch(0, sub_patch));

        for stage in Act1ZoneId::ALL_STAGES {
            assert!(
                world.enter_stage(stage),
                "Stage {stage:?} should be unlocked in progression order"
            );

            // In Studio before Stage 4 / Stage 7, equip unlocked oscillators if available!
            let mut ticks = 0u32;
            while world.snapshot().stage_clear.is_none() && ticks < 24_000 {
                ticks += 1;
                let snap = world.snapshot();

                // If player returned to Studio due to defeat, fail test immediately
                if snap.zone == Act1ZoneId::NeukoellnWgStudio {
                    panic!("Player was defeated in {stage:?} at tick {ticks}");
                }

                // Target priority: PhaseLinker -> CapacitorTower (when boss phase 2) -> nearest combat enemy
                let boss_in_p2 = snap.enemies.iter().any(|e| {
                    e.kind == EnemyKind::EvictionTransformerBoss && e.boss_phase == 2
                });
                let target = snap
                    .enemies
                    .iter()
                    .filter(|e| e.kind == EnemyKind::PhaseLinker)
                    .min_by(|a, b| {
                        a.pos
                            .distance_squared(snap.player.pos)
                            .total_cmp(&b.pos.distance_squared(snap.player.pos))
                    })
                    .or_else(|| {
                        if boss_in_p2 {
                            snap.enemies
                                .iter()
                                .filter(|e| e.kind == EnemyKind::CapacitorTower)
                                .min_by(|a, b| {
                                    a.pos
                                        .distance_squared(snap.player.pos)
                                        .total_cmp(&b.pos.distance_squared(snap.player.pos))
                                })
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        snap.enemies
                            .iter()
                            .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
                            .min_by(|a, b| {
                                a.pos
                                    .distance_squared(snap.player.pos)
                                    .total_cmp(&b.pos.distance_squared(snap.player.pos))
                            })
                    });

                let mut move_vec = Vec2::ZERO;
                let mut aim_world = snap.player.pos + Vec2::X;
                let mut fire_sub = false;
                let mut fire_lead = false;
                let mut fire_pad = ticks.is_multiple_of(200);
                let mut jump_pressed = false;
                let mut jump_held = false;
                let mut climb_axis = 0.0_f32;
                let mut channel_toggle_pressed = [false; 8];

                if let Some(ss) = snap.sidescroll.as_ref() {
                    // Find next untriggered wave center if no active enemies are nearby
                    let next_wave_center = {
                        let sim = world.ecs.resource::<crate::world::SimState>();
                        let ss_state = world.ecs.resource::<crate::sidescroll_sim::SideScrollState>();
                        sim.active_level.as_ref().and_then(|lvl| {
                            lvl.waves.iter().enumerate().find_map(|(idx, w)| {
                                if !ss_state.triggered_waves.get(idx).copied().unwrap_or(true) {
                                    w.trigger_bounds.map(|b| Vec2::from_array(b.center()))
                                } else {
                                    None
                                }
                            })
                        })
                    };

                    let goal_pos = target
                        .map(|t| t.pos)
                        .or(next_wave_center)
                        .or(snap.portal_pos)
                        .unwrap_or(snap.player.pos + Vec2::X * 4.0);

                    // Check if a closed SpectrumGate blocks our path to goal_pos
                    let blocking_gate = ss.spectrum_gates.iter().find(|g| {
                        !g.is_open && (g.rect.center()[0] - snap.player.pos.x).abs() < 10.0
                    });

                    let mut nav_target = goal_pos;
                    if let Some(gate) = blocking_gate {
                        let gate_x = gate.rect.min[0] - 1.5;
                        nav_target = Vec2::new(gate_x, snap.player.pos.y);
                        match gate.target_band {
                            game_data::SpectrumBandTarget::High
                                if gate.max_threshold.is_some() =>
                            {
                                // Mute Lead (0) and Beat (3) & hold fire so High drops <= 0.42
                                if snap.spectrum.channel_active[0] {
                                    channel_toggle_pressed[0] = true;
                                }
                                if snap.spectrum.channel_active[3] {
                                    channel_toggle_pressed[3] = true;
                                }
                                fire_lead = false;
                                fire_sub = false;
                            }
                            game_data::SpectrumBandTarget::Low => {
                                if !snap.spectrum.channel_active[1] {
                                    channel_toggle_pressed[1] = true;
                                }
                                if !snap.spectrum.channel_active[3] {
                                    channel_toggle_pressed[3] = true;
                                }
                                fire_sub = true;
                            }
                            game_data::SpectrumBandTarget::Mid => {
                                if !snap.spectrum.channel_active[2] {
                                    channel_toggle_pressed[2] = true;
                                }
                                fire_pad = true;
                                fire_lead = true;
                            }
                            _ => {}
                        }
                    } else {
                        // Ensure Channels 1..4 are active during normal combat/traversal
                        for ch in 0..4 {
                            if !snap.spectrum.channel_active[ch] {
                                channel_toggle_pressed[ch] = true;
                            }
                        }
                    }

                    // Vertical routing via ladders / thermal updrafts when goal is higher or lower
                    let dy = nav_target.y - snap.player.pos.y;
                    let mut move_x_target = nav_target.x;
                    if dy > 1.2 {
                        if let Some(lad) = ss
                            .ladders
                            .iter()
                            .filter(|l| {
                                l.y_min <= snap.player.pos.y + 1.2
                                    && l.y_max >= snap.player.pos.y + 0.5
                            })
                            .min_by(|a, b| {
                                (a.x - snap.player.pos.x)
                                    .abs()
                                    .total_cmp(&(b.x - snap.player.pos.x).abs())
                            })
                        {
                            move_x_target = lad.x;
                            if (lad.x - snap.player.pos.x).abs() < 0.75 {
                                climb_axis = 1.0;
                            }
                        } else if let Some(upd) = ss
                            .pad_zones
                            .iter()
                            .filter(|pz| {
                                pz.kind == game_data::PadZoneKind::ThermalUpdraft
                                    && pz.rect.min[1] <= snap.player.pos.y + 1.2
                                    && pz.rect.max[1] >= snap.player.pos.y + 0.5
                            })
                            .min_by(|a, b| {
                                (a.rect.center()[0] - snap.player.pos.x)
                                    .abs()
                                    .total_cmp(&(b.rect.center()[0] - snap.player.pos.x).abs())
                            })
                        {
                            move_x_target = upd.rect.center()[0];
                        }
                    } else if dy < -2.2 {
                        climb_axis = -1.0;
                    }

                    let dx = move_x_target - snap.player.pos.x;
                    if let Some(t) = target {
                        aim_world = t.pos;
                        let dist = t.pos.distance(snap.player.pos);
                        if blocking_gate.is_none() {
                            if (t.gate_threshold > 0.0 && !t.gate_breached) || t.shield > 0.0 {
                                fire_sub = true;
                            } else {
                                fire_lead = true;
                                if dist < 3.6 && ticks.is_multiple_of(28) {
                                    fire_sub = true;
                                }
                            }
                        }
                        if dx.abs() > 1.8 || (t.pos.y - snap.player.pos.y).abs() > 1.2 {
                            move_vec.x = dx.signum();
                        } else if dist < 1.3 {
                            move_vec.x = -dx.signum();
                        }
                    } else if dx.abs() > 0.4 {
                        move_vec.x = dx.signum();
                    }

                    // Jump over gaps / third-rail / to reach elevated targets
                    let beat_p = world.clock().beat_phase;
                    let on_beat_now = beat_p <= 0.14 || beat_p >= 0.86;
                    let surge_danger = snap.rail_surge.is_some_and(|s| {
                        (s.active || s.telegraphing)
                            && snap.player.pos.y >= s.y_min - 0.5
                            && snap.player.pos.y <= s.y_max + 0.5
                    });
                    if surge_danger
                        || (ss.player_grounded && (dy > 1.0 || ticks.is_multiple_of(55)))
                        || (!ss.player_grounded
                            && ss.double_jump_ready
                            && on_beat_now
                            && dy > 0.8
                            && snap.player.vel.y < 2.0)
                    {
                        jump_pressed = true;
                        jump_held = true;
                    } else if !ss.player_grounded && snap.player.vel.y > 0.0 {
                        jump_held = true;
                    }
                } else if let Some(t) = target {
                    aim_world = t.pos;
                    let to_t = t.pos - snap.player.pos;
                    let dist = to_t.length();
                    let dir = to_t.normalize_or_zero();
                    let tang = Vec2::new(-dir.y, dir.x)
                        * if (ticks / 45).is_multiple_of(2) {
                            0.45
                        } else {
                            -0.45
                        };

                    if dist > 2.9 {
                        move_vec = (dir + tang * 0.5).normalize_or_zero();
                    } else if dist < 1.6 {
                        move_vec = (-dir + tang).normalize_or_zero();
                    } else {
                        move_vec = tang;
                    }

                    // Avoid Stage 5 active/telegraphing third-rail band
                    if let Some(surge) = snap.rail_surge {
                        if (surge.active || surge.telegraphing)
                            && snap.player.pos.y >= surge.y_min - 0.5
                            && snap.player.pos.y <= surge.y_max + 0.5
                        {
                            move_vec.y = if snap.player.pos.y >= 0.0 { -1.0 } else { 1.0 };
                        }
                    }

                    if (t.gate_threshold > 0.0 && !t.gate_breached) || t.shield > 0.0 {
                        if dist > 2.6 {
                            move_vec = dir;
                        }
                        fire_sub = true;
                    } else {
                        fire_lead = true;
                        if dist < 3.2 && ticks.is_multiple_of(28) {
                            fire_sub = true;
                        }
                    }
                }

                world.step(&SimInput {
                    move_vec,
                    aim_world,
                    slot_held: [fire_sub, fire_lead, fire_pad, false],
                    slot_just_pressed: [
                        fire_sub && ticks.is_multiple_of(24),
                        fire_lead && ticks.is_multiple_of(14),
                        fire_pad,
                        ticks.is_multiple_of(65),
                    ],
                    dash_pressed: ticks.is_multiple_of(80),
                    drop_overload_pressed: snap.player.crowd_resonance >= 100.0,
                    channel_toggle_pressed,
                    jump_pressed,
                    jump_held,
                    climb_axis,
                    ..Default::default()
                });
            }

            let summary = world
                .snapshot()
                .stage_clear
                .expect("Stage must clear with S/A/B/C rank summary");
            assert!(matches!(
                summary.rank,
                StageRank::S | StageRank::A | StageRank::B | StageRank::C
            ));

            world.return_to_studio();
            // Upgrade PreampHP or Heatsink when affordable in Studio!
            let _ = world.purchase_upgrade(UpgradeKind::PreampHp);
            let _ = world.purchase_upgrade(UpgradeKind::Heatsink);

            // Equip newly unlocked oscillators in Studio for variety
            if stage == Act1ZoneId::Stage3AltbauHinterhof {
                let mut lead = world.slot_patch(1).unwrap().clone();
                let SynthEngine::Subtractive { osc1, .. } = &mut lead.engine;
                osc1.waveform = Waveform::PwmSquare { pulse_width: 0.35 };
                assert!(world.set_slot_patch(1, lead));
            }
        }

        let profile = world.save_profile();
        assert_eq!(profile.cleared_stages, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(profile.best_ranks.len(), 8);
        assert!(profile.b_side_unlocked);

        for osc in WaveformKind::ALL {
            assert!(
                profile.unlocked_oscs.contains(&osc),
                "Expected oscillator {osc:?} to unlock across Act I"
            );
        }
        for drum in DrumInstrument::ALL {
            assert!(
                profile.unlocked_drums.contains(&drum),
                "Expected drum {drum:?} to unlock across Act I"
            );
        }
        for pal in AoiPaletteId::ALL {
            assert!(
                profile.unlocked_palettes.contains(&pal),
                "Expected palette {pal:?} to unlock across Act I"
            );
        }

        // B-Side is now enterable!
        assert!(world.enter_stage(Act1ZoneId::BSideKottiUnderground));
        assert_eq!(world.zone(), Act1ZoneId::BSideKottiUnderground);
    }

    #[test]
    fn rhythm_offset_calibration_studio_audition_banks_and_hipass_dummy() {
        let mut world = GameWorld::new();
        assert_eq!(world.zone(), Act1ZoneId::NeukoellnWgStudio);

        // Studio must NOT emit BackingPulse while preview is stopped
        let mut saw_backing = false;
        for _ in 0..80 {
            let cmds = world.step(&SimInput::default());
            if cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::BackingPulse { .. }))
            {
                saw_backing = true;
            }
        }
        assert!(
            !saw_backing,
            "Studio must stay quiet (no BackingPulse) when preview is stopped"
        );

        // Audition stage syncs BPM and Dark Scale, and emits BackingPulse when preview is playing
        let mut prof = SaveProfile {
            highest_unlocked_stage: 8,
            ..Default::default()
        };
        let mut bank1 = PatchCartridge::starter_act1_base_rack();
        bank1[1].patch_name = "Bank1_Custom".to_string();
        let mut bank2 = PatchCartridge::starter_act1_base_rack();
        bank2[1].patch_name = "Bank2_Custom".to_string();
        prof.set_rack_banks([
            PatchCartridge::starter_act1_base_rack(),
            bank1,
            bank2,
        ]);
        world.apply_save_profile(&prof);

        // Act I focuses on a single 4-Synth Rig (bank 0) while preserving rack_banks on save sync
        world.select_bank(1);
        assert_eq!(world.snapshot().player.active_bank, 0);
        assert_eq!(
            world.slot_patch(1).map(|p| p.patch_name.as_str()),
            Some("Act1_Hirajoshi_Saw")
        );
        let mut synced = SaveProfile::default();
        world.sync_to_save_profile(&mut synced);
        let banks = synced.effective_rack_banks();
        assert_eq!(banks[0][1].patch_name, "Act1_Hirajoshi_Saw");
        assert_eq!(banks[1][1].patch_name, "Bank1_Custom");
        assert_eq!(banks[2][1].patch_name, "Bank2_Custom");
        world.select_bank(0);

        // Audition Stage 8 (138 BPM) updates clock BPM and emits BackingPulse during preview
        world.set_studio_audition_stage(Act1ZoneId::Stage8SubstationBoss);
        assert!((world.clock().bpm - 138.0).abs() < 0.01);
        assert!(world.set_studio_preview(true, 1));
        let mut preview_backing = false;
        for _ in 0..70 {
            let cmds = world.step(&SimInput::default());
            if cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::BackingPulse { .. }))
            {
                preview_backing = true;
                break;
            }
        }
        assert!(preview_backing, "Studio preview must emit BackingPulse");
        assert!(world.set_studio_preview(false, 1));

        // SoundcheckMode::HiPass deflects < 600 Hz shots on SoundcheckDummy
        assert!(world.set_soundcheck_mode(SoundcheckMode::HiPass));
        let mut low_lead = world.slot_patch(1).unwrap().clone();
        let SynthEngine::Subtractive { filter, .. } = &mut low_lead.engine;
        filter.cutoff_hz = 300.0;
        assert!(world.set_slot_patch(1, low_lead));
        let dummy = world
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .unwrap()
            .clone();
        let mut deflected = false;
        for t in 0..45u32 {
            world.step(&SimInput {
                aim_world: dummy.pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t == 0, false, false],
                ..Default::default()
            });
            if world
                .snapshot()
                .floating_texts
                .iter()
                .any(|f| f.text.contains("DEFLECT"))
            {
                deflected = true;
                break;
            }
        }
        assert!(deflected, "HiPass SoundcheckDummy must deflect < 600 Hz");

        // Rhythm offset calibration shifts timing window cleanly
        // Advance to beat_phase ~= 0.12 (120 BPM -> 0.5s/beat -> +60 ms shift puts calibrated phase at 0.00!)
        let mut cal_world = GameWorld::new();
        cal_world.set_studio_audition_stage(Act1ZoneId::Stage1SpaetiRain);
        let settings_shifted = game_data::GameSettings {
            rhythm_offset_ms: 150.0,
            ..Default::default()
        };
        cal_world.apply_settings(&settings_shifted);
        // Step until beat_phase is near 0.30 (normally OffBeat, but shifted by -0.31 beats -> ~0.99 = Perfect!)
        while cal_world.clock().beat_phase < 0.28 {
            cal_world.step(&SimInput::default());
        }
        let dummy_pos = cal_world
            .snapshot()
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .unwrap()
            .pos;
        cal_world.step(&SimInput {
            aim_world: dummy_pos,
            slot_just_pressed: [false, true, false, false],
            ..Default::default()
        });
        let res_shifted = cal_world.snapshot().player.crowd_resonance;
        // Without offset, beat_phase ~0.29 is OffBeat (+2.2 resonance); with +150ms offset, it lands on Perfect (+11.0)!
        assert!(
            res_shifted >= 10.0,
            "Expected calibrated Perfect resonance >= 10.0, got {res_shifted}"
        );

        // enter_victory_epilogue works cleanly
        world.enter_victory_epilogue();
        assert_eq!(world.zone(), Act1ZoneId::Act1Victory);
    }

    #[test]
    fn osc1_mix_and_polyphony_budget_rebalance_work() {
        let full_mix = PatchCartridge::starter_act1_base_rack()[1].clone();
        let mut half_mix = full_mix.clone();
        let SynthEngine::Subtractive { osc1, .. } = &mut half_mix.engine;
        osc1.mix = 0.25;
        let s_full = CompiledPatchStats::compile_act1(&full_mix);
        let s_half = CompiledPatchStats::compile_act1(&half_mix);
        assert!(s_full.base_damage > s_half.base_damage);
        assert!(
            s_full.polyphony_cost < 3.5,
            "Rebalanced starter polyphony_cost should sit cleanly under 3.5 (got {})",
            s_full.polyphony_cost
        );
    }

    #[test]
    fn beat_engine_emits_ghost_normal_accent_velocities_and_respects_mute_solo() {
        let mut engine = BeatEngine::new();
        let all_drums = DrumInstrument::ALL;
        let mut pat = BeatPattern::new("DAW Velocity Test");
        pat.set_velocity(DrumInstrument::Kick, 0, StepVelocity::Accent);
        pat.set_velocity(DrumInstrument::Snare, 1, StepVelocity::Ghost);
        pat.set_velocity(DrumInstrument::ClosedHat, 2, StepVelocity::Normal);

        // Step 0 -> Kick Accent (1.22)
        let (c0, _) = engine.step_on_sixteenth(&pat, 0, &all_drums, false, false);
        assert!(c0.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::Kick,
                velocity
            } if (*velocity - 1.22).abs() < 1e-4
        )));

        // Step 1 -> Snare Ghost (0.45)
        let (c1, _) = engine.step_on_sixteenth(&pat, 1, &all_drums, false, false);
        assert!(c1.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::Snare,
                velocity
            } if (*velocity - 0.45).abs() < 1e-4
        )));

        // Step 2 -> ClosedHat Normal (0.92)
        let (c2, _) = engine.step_on_sixteenth(&pat, 2, &all_drums, false, false);
        assert!(c2.iter().any(|c| matches!(
            c,
            AudioCommand::TriggerDrum {
                instrument: DrumInstrument::ClosedHat,
                velocity
            } if (*velocity - 0.92).abs() < 1e-4
        )));

        // Mute Kick -> step 0 produces no Kick
        pat.muted[DrumInstrument::Kick.index()] = true;
        let (c0_muted, _) = engine.step_on_sixteenth(&pat, 0, &all_drums, false, false);
        assert!(c0_muted.is_empty());

        // Unmute Kick, Solo Snare -> Kick step 0 stays silent, Snare step 1 plays!
        pat.muted[DrumInstrument::Kick.index()] = false;
        pat.soloed[DrumInstrument::Snare.index()] = true;
        let (c0_solo, _) = engine.step_on_sixteenth(&pat, 0, &all_drums, false, false);
        assert!(c0_solo.is_empty());
        let (c1_solo, _) = engine.step_on_sixteenth(&pat, 1, &all_drums, false, false);
        assert_eq!(c1_solo.len(), 1);
    }

    #[test]
    fn custom_level_spawns_with_per_enemy_stat_overrides_and_dynamic_dialogue() {
        let mut world = GameWorld::new();
        assert!(
            world.level_registry().loaded_from_disk,
            "GameWorld should load RON level registry from disk in workspace"
        );
        assert_eq!(world.active_biome(), BiomeKind::WgStudio);

        let custom = LevelDefinition {
            id: "custom_arena_test".to_string(),
            zone_id: Act1ZoneId::Stage1SpaetiRain,
            stage_number: None,
            display_name: "CUSTOM EDITOR TEST".to_string(),
            subtitle: "Testing per-enemy overrides".to_string(),
            biome: BiomeKind::KottiClub,
            bpm: 140.0,
            root_midi: 52,
            scale: DarkScale::PhrygianDominant,
            rain_level: 0.0,
            arena_half_size: [12.0, 8.0],
            entry_point: [-1.0, 0.0],
            exit_point: Some([9.0, 0.0]),
            studio_markers: None,
            rail_surge: None,
            obstacles: Vec::new(),
            pylons: Vec::new(),
            crates: Vec::new(),
            pickups: Vec::new(),
            waves: vec![WaveDefinition {
                enemies: vec![EnemySpawnSpec {
                    kind: EnemyKind::GroundHum,
                    pos: [2.5, 0.0],
                    hp_override: Some(999.0),
                    shield_override: Some(250.0),
                    poise_override: Some(140.0),
                    gate_threshold_override: Some(40.0),
                    damage_mult: 2.0,
                    speed_mult: 1.5,
                    custom_tag: Some("MiniBossHum".to_string()),
                    behavior: Default::default(),
                }],
                trigger_bounds: None,
            }],
            intel_enemies: "Overridden GroundHum".to_string(),
            intel_reward: "Test".to_string(),
            dialogue: vec![OwnedDialogueBeat {
                speaker: "EDITOR".to_string(),
                text: "Custom dialogue active!".to_string(),
            }],
            reward: Default::default(),
            perspective: Default::default(),
            camera_bounds: None,
            gravity: 34.0,
            parallax_theme: Default::default(),
            initial_channel_mask: 0b0000_1111,
            platforms: Vec::new(),
            ladders: Vec::new(),
            beat_platforms: Vec::new(),
            pad_zones: Vec::new(),
            spectrum_gates: Vec::new(),
            vista_zones: Vec::new(),
        };

        world.enter_custom_level(custom);
        let snap = world.snapshot();
        assert!(snap.is_custom_level);
        assert_eq!(snap.biome, BiomeKind::KottiClub);
        assert_eq!(snap.level_display_name, "CUSTOM EDITOR TEST");
        assert_eq!(snap.narrative_speaker, "EDITOR");
        assert_eq!(snap.narrative_text, "Custom dialogue active!");
        assert!((snap.clock.bpm - 140.0).abs() < 0.01);

        assert_eq!(snap.enemies.len(), 1);
        let e = &snap.enemies[0];
        assert_eq!(e.kind, EnemyKind::GroundHum);
        assert!((e.max_hp - 999.0).abs() < 0.1);
        assert!((e.max_shield - 250.0).abs() < 0.1);
        assert!((e.max_poise - 140.0).abs() < 0.1);
        assert!((e.gate_threshold - 40.0).abs() < 0.1);
        assert!(!e.gate_breached);

        // Step a few ticks and verify GroundHum moves at 1.5x speed (1.7 * 1.5 = 2.55 m/s)
        world.step(&SimInput::default());
        let snap2 = world.snapshot();
        let speed = snap2.enemies[0].vel.length();
        assert!(
            (speed - (1.7 * 1.5)).abs() < 0.05,
            "Expected overridden speed ~2.55, got {speed}"
        );

        // Verify damage_mult = 2.0 produces 24.0 damage SineRing hazard when GroundHum fires
        // (initial cooldown 90 + telegraph 32 = ~125 ticks)
        let mut saw_double_dmg_hazard = false;
        for _ in 0..160 {
            world.step(&SimInput::default());
            let s = world.snapshot();
            if !s.hazards.is_empty() {
                // Move player out of hazard or just wait until player gets hit to check damage_taken
            }
            if s.player.hp < s.player.max_hp {
                let dmg_taken = s.player.max_hp - s.player.hp;
                assert!(
                    (dmg_taken - 24.0).abs() < 0.1,
                    "Expected 2.0x GroundHum damage (24.0), got {dmg_taken}"
                );
                saw_double_dmg_hazard = true;
                break;
            }
        }
        assert!(
            saw_double_dmg_hazard,
            "Expected overridden GroundHum (2.0x damage) to deal 24.0 HP damage"
        );
    }

    #[test]
    fn master_clock_nan_bpm_never_produces_nan_phase() {
        let mut clock = MasterClock::new(f32::NAN);
        assert!(clock.bpm.is_finite());
        for _ in 0..120 {
            clock.step();
            assert!(clock.beat_phase.is_finite());
            assert!(clock.beat_pulse.is_finite());
        }

        clock.set_bpm(f32::NAN);
        assert!(clock.bpm.is_finite());
        clock.set_bpm(f32::INFINITY);
        assert!(clock.bpm.is_finite());
        for _ in 0..120 {
            clock.step();
            assert!(clock.beat_phase.is_finite());
        }
    }

    #[test]
    fn custom_level_with_empty_waves_does_not_trigger_tick1_stage_clear() {
        let mut world = GameWorld::new();
        let custom = LevelDefinition {
            id: "empty_sandbox_test".to_string(),
            zone_id: Act1ZoneId::Stage1SpaetiRain,
            stage_number: None,
            display_name: "EMPTY SANDBOX".to_string(),
            subtitle: "Zero waves exploration".to_string(),
            biome: BiomeKind::SpaetiStreet,
            bpm: 124.0,
            root_midi: 57,
            scale: DarkScale::Hirajoshi,
            rain_level: 0.4,
            arena_half_size: [12.0, 8.0],
            entry_point: [0.0, 0.0],
            exit_point: Some([10.0, 0.0]),
            studio_markers: None,
            rail_surge: None,
            obstacles: Vec::new(),
            pylons: Vec::new(),
            crates: Vec::new(),
            pickups: Vec::new(),
            waves: Vec::new(),
            intel_enemies: String::new(),
            intel_reward: String::new(),
            dialogue: Vec::new(),
            reward: Default::default(),
            perspective: Default::default(),
            camera_bounds: None,
            gravity: 34.0,
            parallax_theme: Default::default(),
            initial_channel_mask: 0b0000_1111,
            platforms: Vec::new(),
            ladders: Vec::new(),
            beat_platforms: Vec::new(),
            pad_zones: Vec::new(),
            spectrum_gates: Vec::new(),
            vista_zones: Vec::new(),
        };

        world.enter_custom_level(custom);
        for _ in 0..60 {
            world.step(&SimInput::default());
            assert!(
                world.snapshot().stage_clear.is_none(),
                "Empty-wave custom level must not trigger stage clear"
            );
        }
    }

    #[test]
    fn rain_density_low_scales_set_ambience_on_enter_level_and_apply_settings() {
        let mut world = GameWorld::new();
        let low_settings = game_data::GameSettings {
            rain_density: game_data::RainDensity::Low,
            ..Default::default()
        };
        world.apply_settings(&low_settings);
        assert!(world.enter_stage(Act1ZoneId::Stage1SpaetiRain));
        let cmds = world.step(&SimInput::default());

        let expected_base = world
            .level_registry()
            .level_for_zone(Act1ZoneId::Stage1SpaetiRain)
            .expect("Stage 1 level present")
            .rain_level;
        assert!(expected_base > 0.0, "Stage 1 should have positive base rain_level");

        let last_amb = cmds
            .iter()
            .rev()
            .find_map(|c| match c {
                AudioCommand::SetAmbience { active, rain_level } => Some((*active, *rain_level)),
                _ => None,
            })
            .expect("Expected SetAmbience command on enter_zone");
        assert!(last_amb.0);
        assert!(
            (last_amb.1 - expected_base * 0.35).abs() < 1e-4,
            "Expected RainDensity::Low rain_level {}, got {}",
            expected_base * 0.35,
            last_amb.1
        );

        // Changing settings to High emits updated scaled SetAmbience on next step
        let high_settings = game_data::GameSettings {
            rain_density: game_data::RainDensity::High,
            ..Default::default()
        };
        world.apply_settings(&high_settings);
        let cmds_high = world.step(&SimInput::default());
        let high_amb = cmds_high
            .iter()
            .rev()
            .find_map(|c| match c {
                AudioCommand::SetAmbience { active, rain_level } => Some((*active, *rain_level)),
                _ => None,
            })
            .expect("Expected SetAmbience command on apply_settings");
        assert!(high_amb.0);
        assert!((high_amb.1 - expected_base).abs() < 1e-4);
    }

    #[test]
    fn compiled_spectral_profile_reflects_oscillators_and_cutoff() {
        let rack = PatchCartridge::starter_act1_base_rack();
        let sub_stats = CompiledPatchStats::compile_act1(&rack[0]);
        let lead_stats = CompiledPatchStats::compile_act1(&rack[1]);

        assert!(sub_stats.spectral_profile.low.is_finite());
        assert!(sub_stats.spectral_profile.mid.is_finite());
        assert!(sub_stats.spectral_profile.high.is_finite());
        assert!(
            sub_stats.spectral_profile.low > sub_stats.spectral_profile.high,
            "SubBass should carry more Low than High energy: {:?}",
            sub_stats.spectral_profile
        );
        assert!(
            lead_stats.spectral_profile.high > sub_stats.spectral_profile.high,
            "LeadArp should carry more High energy than SubBass"
        );
    }

    #[test]
    fn spectrum_state_evaluates_stealth_flow_mud_and_master_overload() {
        // 1. Idle / muted room enters BreakdownStealth and cools Voice Heat 2x faster
        let mut world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
        assert!(world.is_in_studio());
        world.step(&SimInput::default());
        assert_eq!(
            world.snapshot().spectrum.mix_state,
            SpectralMixState::BreakdownStealth
        );

        // 2. Balanced multi-band firing enters MasteredFlow
        let fire_balanced = SimInput {
            slot_held: [true, true, false, false],
            ..Default::default()
        };
        let mut saw_mastered_flow = false;
        for t in 0..60 {
            let mut inp = fire_balanced.clone();
            if t == 0 || t == 8 {
                inp.slot_just_pressed = [true, true, false, false];
            }
            world.step(&inp);
            if world.snapshot().spectrum.mix_state == SpectralMixState::MasteredFlow {
                saw_mastered_flow = true;
                break;
            }
        }
        assert!(
            saw_mastered_flow,
            "Expected SubBass + LeadArp balanced firing to reach MasteredFlow, got {:?} (low={}, mid={}, high={}, total={})",
            world.snapshot().spectrum.mix_state,
            world.snapshot().spectrum.low,
            world.snapshot().spectrum.mid,
            world.snapshot().spectrum.high,
            world.snapshot().spectrum.total_energy
        );

        // 3. Stage 8 Boss Phase 1 injects ambient_low = 0.35 and pushes Bass + Kick into LowMudClip
        let mut stage8 = GameWorld::with_zone(Act1ZoneId::Stage8SubstationBoss);
        // Mute Lead & Pads so total_energy stays <= 1.0 while Bass + Kick + ambient_low push low > 1.0
        let mut mute_lead_pads = SimInput::default();
        mute_lead_pads.channel_toggle_pressed[0] = true;
        mute_lead_pads.channel_toggle_pressed[2] = true;
        stage8.step(&mute_lead_pads);
        assert!(
            (stage8.snapshot().spectrum.ambient_low - 0.35).abs() < 1e-4,
            "Expected Stage 8 Boss Phase 1 ambient_low == 0.35, got {}",
            stage8.snapshot().spectrum.ambient_low
        );
        let mut saw_low_mud = false;
        for t in 0..90 {
            let mut inp = SimInput {
                slot_held: [true, false, false, false],
                ..Default::default()
            };
            if t % 8 == 0 {
                inp.slot_just_pressed[0] = true;
            }
            stage8.step(&inp);
            if stage8.snapshot().spectrum.mix_state == SpectralMixState::LowMudClip {
                saw_low_mud = true;
                break;
            }
        }
        assert!(
            saw_low_mud,
            "Expected Stage 8 Phase 1 Bass+Kick+ambient_low to trigger LowMudClip, got {:?} (low={}, total={})",
            stage8.snapshot().spectrum.mix_state,
            stage8.snapshot().spectrum.low,
            stage8.snapshot().spectrum.total_energy
        );

        // 4. Sustained MasterOverload (> 3.0s) trips fuse_mute_timer = 1.5s
        let mut loud_world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
        // Set SuperSaw + low resonance so total_energy saturates > 1.0 without overheating VoiceHeat < 3.0s
        for s in 0..4 {
            let mut p = loud_world.slot_patch(s).unwrap().clone();
            let SynthEngine::Subtractive {
                osc1,
                osc2,
                filter,
                envelope,
                ..
            } = &mut p.engine;
            osc1.waveform = Waveform::SuperSaw { spread_cents: 24.0 };
            osc2.waveform = Waveform::SuperSaw { spread_cents: 24.0 };
            filter.resonance_q = 0.0;
            filter.cutoff_hz = 4200.0;
            envelope.attack_ms = 2.0;
            assert!(loud_world.set_slot_patch(s, p));
        }
        assert!(loud_world.set_studio_preview(true, 1));
        let mut saw_overload = false;
        let mut saw_fuse_trip = false;
        for t in 0..600 {
            let mut inp = SimInput {
                slot_held: [true, true, true, false],
                ..Default::default()
            };
            if t % 16 == 0 {
                inp.slot_just_pressed = [true, true, t % 128 == 0, true];
            }
            loud_world.step(&inp);
            let spec = loud_world.snapshot().spectrum;
            if spec.mix_state == SpectralMixState::MasterOverload {
                saw_overload = true;
            }
            if spec.fuse_mute_timer > 0.0 {
                saw_fuse_trip = true;
                break;
            }
        }
        assert!(saw_overload, "Expected sustained full-rack spam to hit MasterOverload");
        assert!(
            saw_fuse_trip,
            "Expected >3s MasterOverload to trip fuse_mute_timer (last energy={}, state={:?})",
            loud_world.snapshot().spectrum.total_energy,
            loud_world.snapshot().spectrum.mix_state
        );
    }

    #[test]
    fn channel_discipline_pad_tail_walk_and_the_drop_burst() {
        // 1. Muting Channel 1 (Lead) silences slot 1 completely
        let mut world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
        let mut toggle_lead = SimInput::default();
        toggle_lead.channel_toggle_pressed[0] = true;
        let cmds = world.step(&toggle_lead);
        assert!(cmds.iter().any(|c| matches!(
            c,
            AudioCommand::SetChannelActive {
                channel: 0,
                active: false
            }
        )));
        assert!(!world.snapshot().spectrum.channel_active[0]);
        assert_eq!(world.channel_mask(), 0b0000_1110);

        let fire_lead = SimInput {
            slot_just_pressed: [false, true, false, false],
            slot_held: [false, true, false, false],
            ..Default::default()
        };
        let lead_cmds = world.step(&fire_lead);
        assert!(
            !lead_cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::TriggerNote { slot: 1, .. })),
            "Muted Lead channel must emit zero TriggerNote on slot 1"
        );
        assert!(world.snapshot().attacks.is_empty());

        // 2. Muting Channel 2 (Bass) blocks slot 0 / BassGuard unless auto_engage_bass_on_guard
        let mut toggle_bass = SimInput::default();
        toggle_bass.channel_toggle_pressed[1] = true;
        world.step(&toggle_bass);
        assert!(!world.snapshot().spectrum.channel_active[1]);

        let guard_inp = SimInput {
            bass_guard_held: true,
            ..Default::default()
        };
        world.step(&guard_inp);
        assert!(
            !world.snapshot().spectrum.channel_active[1],
            "Bass must stay OFF when auto_engage_bass_on_guard is false"
        );
        assert!(
            world
                .snapshot()
                .floating_texts
                .iter()
                .any(|ft| ft.text == "BASS OFF [2]"),
            "Expected BASS OFF [2] cue when guarding with muted Bass"
        );

        let auto_settings = game_data::GameSettings {
            auto_engage_bass_on_guard: true,
            ..Default::default()
        };
        world.apply_settings(&auto_settings);
        let auto_cmds = world.step(&guard_inp);
        assert!(world.snapshot().spectrum.channel_active[1]);
        assert!(auto_cmds.iter().any(|c| matches!(
            c,
            AudioCommand::SetChannelActive {
                channel: 1,
                active: true
            }
        )));

        // 3. Pad Tail-Walk sets pad_release_tail_secs on Channel 3 mute
        let mut toggle_pads = SimInput::default();
        toggle_pads.channel_toggle_pressed[2] = true;
        world.step(&toggle_pads);
        assert!(!world.snapshot().spectrum.channel_active[2]);
        assert!(world.snapshot().spectrum.pad_release_tail_secs > 0.1);

        // 4. Channel 4 (Beat) mute gates BeatEngine TriggerDrum commands while clock advances
        let mut combat_world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
        let mut toggle_beat = SimInput::default();
        toggle_beat.channel_toggle_pressed[3] = true;
        combat_world.step(&toggle_beat);
        assert!(!combat_world.snapshot().spectrum.channel_active[3]);
        for _ in 0..120 {
            let step_cmds = combat_world.step(&SimInput::default());
            assert!(
                !step_cmds
                    .iter()
                    .any(|c| matches!(c, AudioCommand::TriggerDrum { .. })),
                "Muted Beat channel must emit zero TriggerDrum commands"
            );
        }

        // 5. After >= 1 bar with Beat muted, drop_ready == true; toggling Beat ON near Beat 1 triggers THE DROP!
        while !combat_world.snapshot().spectrum.drop_ready {
            combat_world.step(&SimInput::default());
        }
        // Advance to Beat 1 window
        while !(combat_world.clock().beat_in_bar() == 0 && combat_world.clock().beat_phase < 0.15) {
            combat_world.step(&SimInput::default());
        }
        let drop_cmds = combat_world.step(&toggle_beat);
        let snap = combat_world.snapshot();
        assert!(snap.spectrum.channel_active[3]);
        assert!(
            snap.spectrum.drop_burst_timer > 1.5,
            "Expected THE DROP burst timer ~2.0s, got {}",
            snap.spectrum.drop_burst_timer
        );
        assert_eq!(snap.spectrum.mix_state, SpectralMixState::MasteredFlow);
        assert!(!snap.spectrum.drop_ready);
        assert!(drop_cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::SfxEvent(SfxKind::DropOverload))));
        assert!(snap.floating_texts.iter().any(|ft| ft.text == "THE DROP!"));
    }

    fn make_sidescroll_test_level(
        platforms: Vec<game_data::PlatformSpec>,
        ladders: Vec<game_data::LadderSpec>,
        beat_platforms: Vec<game_data::BeatPlatformSpec>,
        pad_zones: Vec<game_data::PadZoneSpec>,
        spectrum_gates: Vec<game_data::SpectrumGateSpec>,
    ) -> LevelDefinition {
        LevelDefinition {
            id: "ss_test".to_string(),
            zone_id: Act1ZoneId::Stage1SpaetiRain,
            stage_number: None,
            display_name: "SS TEST".to_string(),
            subtitle: String::new(),
            biome: BiomeKind::WgStudio,
            bpm: 120.0,
            root_midi: 40,
            scale: DarkScale::Hirajoshi,
            rain_level: 0.0,
            arena_half_size: [30.0, 14.0],
            entry_point: [0.0, 0.0],
            exit_point: Some([22.0, 0.0]),
            studio_markers: None,
            rail_surge: None,
            obstacles: Vec::new(),
            pylons: Vec::new(),
            crates: Vec::new(),
            pickups: Vec::new(),
            waves: Vec::new(),
            intel_enemies: String::new(),
            intel_reward: String::new(),
            dialogue: Vec::new(),
            reward: Default::default(),
            perspective: game_data::StagePerspective::SideScroll25D,
            camera_bounds: None,
            gravity: 34.0,
            parallax_theme: game_data::ParallaxTheme::AnechoicVoid,
            initial_channel_mask: 0b0000_1111,
            platforms,
            ladders,
            beat_platforms,
            pad_zones,
            spectrum_gates,
            vista_zones: Vec::new(),
        }
    }

    #[test]
    fn sidescroll_jump_coyote_buffer_and_on_beat_double_jump() {
        let floor = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-10.0, -2.0], [2.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let lvl = make_sidescroll_test_level(vec![floor], vec![], vec![], vec![], vec![]);
        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);

        // Settle onto floor
        world.step(&SimInput::default());
        assert!(world.snapshot().sidescroll.unwrap().player_grounded);

        // 1. Coyote jump: walk off right edge (x = 2.0) and jump 4 ticks after leaving ground
        for _ in 0..45 {
            world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.0),
                ..Default::default()
            });
            if !world.snapshot().sidescroll.unwrap().player_grounded {
                break;
            }
        }
        assert!(!world.snapshot().sidescroll.unwrap().player_grounded);
        for _ in 0..4 {
            world.step(&SimInput::default());
        }
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        assert!(
            world.snapshot().player.vel.y > 10.0,
            "Coyote jump must launch Aoi upward, got vel.y={}",
            world.snapshot().player.vel.y
        );

        // 2. Off-beat double jump MUST be rejected (advance until beat_phase in 0.40..=0.60)
        while !(world.clock().beat_phase >= 0.40 && world.clock().beat_phase <= 0.60) {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        // Wait until past coyote / descending or mid-air
        for _ in 0..12 {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        if world.clock().beat_phase >= 0.38 && world.clock().beat_phase <= 0.62 {
            let vy_before = world.snapshot().player.vel.y;
            world.step(&SimInput {
                jump_pressed: true,
                jump_held: true,
                ..Default::default()
            });
            let snap = world.snapshot();
            let ss = snap.sidescroll.unwrap();
            assert!(
                snap.player.vel.y <= vy_before + 0.01,
                "Off-beat double jump must NOT launch upward"
            );
            assert!(ss.off_beat_jump_flash > 0.1);
            assert!(ss.double_jump_ready, "Off-beat must not consume double-jump charge");
        }

        // 3. On-beat double jump MUST succeed!
        let mut lvl2 = make_sidescroll_test_level(
            vec![game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-10.0, -2.0], [10.0, 0.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            }],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        lvl2.entry_point = [0.0, 0.0];
        world.enter_custom_level(lvl2);
        world.step(&SimInput::default());
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        // Wait past coyote (10 ticks) and until beat_phase <= 0.20 || >= 0.80
        for _ in 0..14 {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        while !(world.clock().beat_phase <= 0.20 || world.clock().beat_phase >= 0.80) {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        let res_before = world.snapshot().player.crowd_resonance;
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        let snap = world.snapshot();
        let ss = snap.sidescroll.unwrap();
        assert!(snap.player.vel.y >= 12.0, "On-beat double jump must launch upward");
        assert_eq!(snap.player.anim_state, game_data::AoiAnimState::DoubleJumpSpin);
        assert!(ss.on_beat_jump_flash > 0.3);
        assert!(!ss.double_jump_ready);
        assert!(snap.player.crowd_resonance >= res_before + 4.0);
        assert!(snap.floating_texts.iter().any(|ft| ft.text == "ON-BEAT!"));

        // 4. Jump Buffer: press jump 5 ticks before landing, verify auto-jump on touchdown
        while world.snapshot().player.pos.y > 0.30 || world.snapshot().player.vel.y > -4.0 {
            world.step(&SimInput::default());
        }
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        let mut bounced = false;
        for _ in 0..14 {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
            if world.snapshot().player.vel.y > 10.0 {
                bounced = true;
                break;
            }
        }
        assert!(bounced, "Buffered jump pressed right before touchdown must fire");
    }

    #[test]
    fn sidescroll_ladder_climb_and_ledge_grab_vault() {
        let platforms = vec![
            game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-8.0, -2.0], [8.0, 0.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            },
            game_data::PlatformSpec {
                rect: game_data::WorldRect::new([2.0, 0.0], [7.0, 3.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            },
        ];
        let ladders = vec![game_data::LadderSpec {
            x: -3.0,
            y_min: 0.0,
            y_max: 3.0,
            width: 0.9,
        }];
        let mut lvl = make_sidescroll_test_level(platforms, ladders, vec![], vec![], vec![]);
        lvl.entry_point = [-3.0, 0.0];

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl.clone());
        world.step(&SimInput::default());

        // 1. W Ladder Climb to y_max
        for _ in 0..80 {
            world.step(&SimInput {
                climb_axis: 1.0,
                ..Default::default()
            });
            if world.snapshot().player.pos.y >= 2.99 {
                break;
            }
        }
        assert!(
            world.snapshot().player.pos.y >= 2.95,
            "Ladder climb must reach y_max=3.0, got y={}",
            world.snapshot().player.pos.y
        );
        assert!(!world.snapshot().sidescroll.unwrap().player_on_ladder);

        // Also verify mid-climb Space leap off ladder
        world.enter_custom_level(lvl.clone());
        world.step(&SimInput::default());
        for _ in 0..15 {
            world.step(&SimInput {
                climb_axis: 1.0,
                ..Default::default()
            });
        }
        assert!(world.snapshot().sidescroll.unwrap().player_on_ladder);
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        assert!(!world.snapshot().sidescroll.unwrap().player_on_ladder);
        assert!(world.snapshot().player.vel.y > 10.0);

        // 2. Ledge Grab (LedgeHang) & Fluid Vault (LedgeVault) onto [2.0, 3.0] lip
        let mut lvl_ledge = lvl;
        lvl_ledge.entry_point = [1.45, 0.0];
        world.enter_custom_level(lvl_ledge);
        world.step(&SimInput::default());
        // Jump while moving right toward the lip at x = 2.0, top_y = 3.0
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            move_vec: Vec2::new(1.0, 0.0),
            ..Default::default()
        });
        let mut grabbed = false;
        for _ in 0..90 {
            world.step(&SimInput {
                jump_held: true,
                move_vec: Vec2::new(1.0, 0.0),
                ..Default::default()
            });
            if world.snapshot().sidescroll.unwrap().player_ledge_hanging {
                grabbed = true;
                break;
            }
        }
        assert!(grabbed, "Aoi must latch into LedgeHang at upper lip");
        assert_eq!(world.snapshot().player.anim_state, game_data::AoiAnimState::LedgeHang);

        // Press W to vault smoothly onto top_y = 3.0
        world.step(&SimInput {
            climb_axis: 1.0,
            ..Default::default()
        });
        for _ in 0..22 {
            world.step(&SimInput::default());
        }
        let snap = world.snapshot();
        assert!(
            !snap.sidescroll.as_ref().unwrap().player_ledge_hanging,
            "LedgeVault should finish within 19 ticks"
        );
        assert!(
            (snap.player.pos.y - 3.0).abs() < 0.05 && snap.player.pos.x >= 2.0,
            "Aoi should land cleanly atop platform at y=3.0, got {:?}",
            snap.player.pos
        );
    }

    #[test]
    fn sidescroll_beat_platforms_anticrush_and_pad_tail_walk() {
        let floor = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-12.0, -2.0], [16.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let bp_a = game_data::BeatPlatformSpec {
            rect: game_data::WorldRect::new([0.0, 0.0], [3.0, 2.0]),
            kind: game_data::BeatPlatformKind::ClankAlternatingA,
            active_beats_mask: 0b0000_1111,
            subdivision: game_data::BeatSubdiv::Quarter,
            piston_lift: 0.0,
            one_way: false,
        };
        let bp_b = game_data::BeatPlatformSpec {
            rect: game_data::WorldRect::new([4.0, 0.0], [7.0, 2.0]),
            kind: game_data::BeatPlatformKind::ClankAlternatingB,
            active_beats_mask: 0b0000_1111,
            subdivision: game_data::BeatSubdiv::Quarter,
            piston_lift: 0.0,
            one_way: false,
        };
        let bridge = game_data::PadZoneSpec {
            rect: game_data::WorldRect::new([8.0, 0.0], [14.0, 0.5]),
            kind: game_data::PadZoneKind::HarmonicBridge,
            lift_force: 0.0,
            min_cutoff_hz: 0.0,
        };
        let mut lvl = make_sidescroll_test_level(
            vec![floor],
            vec![],
            vec![bp_a, bp_b],
            vec![bridge],
            vec![],
        );
        lvl.entry_point = [5.5, 0.0]; // Inside bp_b (which starts inactive!)

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());

        // Initially bp_a is active, bp_b is inactive
        let init_ss = world.snapshot().sidescroll.unwrap();
        assert!(init_ss.beat_platforms[0].active);
        assert!(!init_ss.beat_platforms[1].active);

        // Advance until Snare step flips polarity -> bp_b becomes solid while overlapping Aoi!
        let mut flipped = false;
        for _ in 0..180 {
            world.step(&SimInput::default());
            let ss = world.snapshot().sidescroll.unwrap();
            if ss.beat_platforms[1].active && !ss.beat_platforms[0].active {
                flipped = true;
                // Anti-Crush: Aoi remains at y = 0.0 inside bp_b without being crushed/teleported
                assert!(
                    world.snapshot().player.pos.y.abs() < 0.05,
                    "Anti-crush must let Aoi pass through without snapping, got y={}",
                    world.snapshot().player.pos.y
                );
                break;
            }
        }
        assert!(flipped, "ClankAlternatingA/B must flip polarity on Snare/Clank");

        // Mute Channel 4 (Beat): both platforms must freeze in place with frozen_by_mute == true!
        let mut mute_beat = SimInput::default();
        mute_beat.channel_toggle_pressed[3] = true;
        world.step(&mute_beat);
        let frozen_a = world.snapshot().sidescroll.unwrap().beat_platforms[0].active;
        let frozen_b = world.snapshot().sidescroll.unwrap().beat_platforms[1].active;
        for _ in 0..240 {
            world.step(&SimInput::default());
            let ss = world.snapshot().sidescroll.unwrap();
            assert!(ss.beat_platforms[0].frozen_by_mute);
            assert_eq!(ss.beat_platforms[0].active, frozen_a);
            assert_eq!(ss.beat_platforms[1].active, frozen_b);
        }

        // Pad Tail-Walk: Mute Channel 3 (Pads) and verify HarmonicBridge stays solid during tail!
        let mut mute_pads = SimInput::default();
        mute_pads.channel_toggle_pressed[2] = true;
        world.step(&mute_pads);
        let snap_after_mute = world.snapshot();
        assert!(!snap_after_mute.spectrum.channel_active[2]);
        assert!(snap_after_mute.spectrum.pad_release_tail_secs > 0.1);
        let ss_tail = snap_after_mute.sidescroll.unwrap();
        assert!(
            ss_tail.pad_zones[0].active,
            "HarmonicBridge must stay solid during Pad Release Tail-Walk"
        );
        assert!(ss_tail.pad_zones[0].tail_alpha > 0.15);
    }

    #[test]
    fn sidescroll_bass_guard_saw_reflect_bass_slam_and_spectrum_gate() {
        let grate = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-2.0, -0.4], [2.0, 0.0]),
            kind: game_data::PlatformKind::BrittleGrate,
            depth_z: 0.8,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let sub_floor = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-12.0, -4.0], [16.0, -2.5]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let left_deck = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-12.0, -2.0], [-2.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let right_deck = game_data::PlatformSpec {
            rect: game_data::WorldRect::new([2.0, -2.0], [16.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        };
        let gate = game_data::SpectrumGateSpec {
            rect: game_data::WorldRect::new([6.0, 0.0], [7.0, 4.0]),
            target_band: game_data::SpectrumBandTarget::TotalEnergy,
            min_threshold: 0.20,
            max_threshold: None,
            sustain_secs: 0.15,
            stay_open_once_breached: true,
            label: "ENERGY".to_string(),
        };

        let mut lvl = make_sidescroll_test_level(
            vec![grate, sub_floor, left_deck, right_deck],
            vec![],
            vec![],
            vec![],
            vec![gate],
        );
        lvl.entry_point = [0.0, 0.0];

        let mut world = GameWorld::new();
        // Set Slot 0 (SubBass) to Sawtooth for Saw projectile reflect!
        let mut bass_patch = world.slot_patch(0).unwrap().clone();
        let SynthEngine::Subtractive { osc1, .. } = &mut bass_patch.engine;
        osc1.waveform = Waveform::Sawtooth;
        assert!(world.set_slot_patch(0, bass_patch));
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());

        // 1. BassSlam shatters BrittleGrate beneath Aoi
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        for _ in 0..8 {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        world.step(&SimInput {
            climb_axis: -1.0,
            ..Default::default()
        });
        for _ in 0..24 {
            world.step(&SimInput::default());
        }
        let ss = world.snapshot().sidescroll.unwrap();
        assert!(
            ss.platforms[0].broken,
            "BassSlam must shatter BrittleGrate beneath Aoi"
        );

        // 2. SpectrumGate blocks movement horizontally when closed, then opens when energy matches
        let mut lvl_gate = make_sidescroll_test_level(
            vec![game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-5.0, -2.0], [12.0, 0.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            }],
            vec![],
            vec![],
            vec![],
            vec![game_data::SpectrumGateSpec {
                rect: game_data::WorldRect::new([3.0, 0.0], [4.0, 4.0]),
                target_band: game_data::SpectrumBandTarget::TotalEnergy,
                min_threshold: 0.25,
                max_threshold: None,
                sustain_secs: 0.12,
                stay_open_once_breached: true,
                label: "GATE".to_string(),
            }],
        );
        lvl_gate.entry_point = [1.0, 0.0];
        lvl_gate.initial_channel_mask = 0b0000_0001; // Beat muted, so total_energy stays ~0 until we fire Lead!
        world.enter_custom_level(lvl_gate);
        for _ in 0..40 {
            world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.0),
                ..Default::default()
            });
        }
        assert!(
            world.snapshot().player.pos.x < 3.0,
            "Closed SpectrumGate must block Aoi at x < 3.0, got x={}",
            world.snapshot().player.pos.x
        );
        assert!(!world.snapshot().sidescroll.unwrap().spectrum_gates[0].is_open);

        // Fire LeadArp to raise TotalEnergy >= 0.25 for 0.12s -> gate opens and Aoi walks through!
        for t in 0..75 {
            world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.0),
                slot_just_pressed: [false, t % 8 == 0, false, false],
                slot_held: [false, true, false, false],
                ..Default::default()
            });
        }
        assert!(
            world.snapshot().sidescroll.unwrap().spectrum_gates[0].is_open,
            "SpectrumGate must open when TotalEnergy sustains above threshold"
        );
        assert!(
            world.snapshot().player.pos.x > 4.0,
            "Aoi must pass through opened SpectrumGate, got x={}",
            world.snapshot().player.pos.x
        );

        // 3. Bass Guard Saw projectile reflect (±90 ms window reflects bolt!)
        let mut lvl_reflect = make_sidescroll_test_level(
            vec![game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-8.0, -2.0], [12.0, 0.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            }],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        lvl_reflect.entry_point = [0.0, 0.0];
        lvl_reflect.waves = vec![WaveDefinition {
            enemies: vec![EnemySpawnSpec::new(EnemyKind::NoiseGateTurret, [5.0, 0.0])],
            trigger_bounds: None,
        }];
        world.enter_custom_level(lvl_reflect);
        // Wait until turret fires a StaticBolt approaching within 1.4m
        let mut bolt_approaching = false;
        for _ in 0..240 {
            world.step(&SimInput::default());
            if world
                .snapshot()
                .hazards
                .iter()
                .any(|h| !h.parried && (h.pos.x - 0.0).abs() < 1.2)
            {
                bolt_approaching = true;
                break;
            }
        }
        assert!(bolt_approaching, "Turret must fire approaching bolt");
        let mut reflected = false;
        for _ in 0..10 {
            world.step(&SimInput {
                bass_guard_held: true,
                ..Default::default()
            });
            if world.snapshot().hazards.iter().any(|h| h.parried) {
                reflected = true;
                break;
            }
        }
        assert!(
            reflected,
            "Saw Bass Guard start within +-90ms must reflect enemy bolt"
        );
    }

    #[test]
    fn sidescroll_anechoic_chamber_file_loads_and_triggers_spatial_wave() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/levels/anechoic_chamber.level.ron");
        let lvl = LevelDefinition::load_from_path(&path)
            .expect("anechoic_chamber.level.ron must load and validate");
        assert_eq!(lvl.perspective, game_data::StagePerspective::SideScroll25D);
        assert_eq!(lvl.parallax_theme, game_data::ParallaxTheme::AnechoicVoid);

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());
        let snap = world.snapshot();
        assert!(snap.sidescroll.is_some());
        // Wave 1 has trigger_bounds at x = 13..25, so at entry (-26, 0) enemies aren't spawned yet
        assert!(snap.enemies.is_empty());

        // Move Aoi into trigger_bounds (x = 16.0, y = 0.5) via custom level test or walking
        // Let's verify spatial trigger fires when entering bounds:
        let mut lvl_trig = LevelDefinition::load_from_path(&path).unwrap();
        lvl_trig.entry_point = [16.0, 0.0];
        world.enter_custom_level(lvl_trig);
        world.step(&SimInput::default());
        assert!(
            !world.snapshot().enemies.is_empty(),
            "Spatial trigger_bounds must spawn Wave 1 enemies when Aoi enters"
        );
    }

    #[test]
    fn sidescroll_ladder_detach_through_solid_no_teleport_and_regrab_cooldown() {
        let platforms = vec![
            game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-8.0, -2.0], [8.0, 0.0]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            },
            game_data::PlatformSpec {
                rect: game_data::WorldRect::new([-5.0, 1.8], [5.0, 2.8]),
                kind: game_data::PlatformKind::SolidBlock,
                depth_z: 1.0,
                end_offset: [0.0, 0.0],
                cycle_bars: 2,
            },
        ];
        let ladders = vec![game_data::LadderSpec {
            x: 0.0,
            y_min: 0.0,
            y_max: 2.8,
            width: 0.9,
        }];
        let mut lvl = make_sidescroll_test_level(platforms, ladders, vec![], vec![], vec![]);
        lvl.entry_point = [0.0, 0.0];

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());

        // Climb until Aoi's body overlaps the SolidBlock [1.8..2.8]
        for _ in 0..40 {
            world.step(&SimInput {
                climb_axis: 1.0,
                ..Default::default()
            });
            if world.snapshot().player.pos.y >= 1.2 {
                break;
            }
        }
        assert!(world.snapshot().sidescroll.as_ref().unwrap().player_on_ladder);
        assert!(world.snapshot().player.pos.y >= 1.2);

        // Detach via jump while still holding W (climb_axis = 1.0)
        world.step(&SimInput {
            climb_axis: 1.0,
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        let ss_after = world.ecs.resource::<crate::sidescroll_sim::SideScrollState>();
        assert_eq!(ss_after.ladder_regrab_cooldown_ticks, 18);
        assert!(!ss_after.ignored_solid_ids.is_empty());
        let x_after_detach = world.snapshot().player.pos.x;
        assert!(
            x_after_detach.abs() < 0.25,
            "Ladder detach through SolidBlock must NOT teleport Aoi horizontally, got x={x_after_detach}"
        );

        // Next several ticks holding W must NOT re-latch during cooldown and must NOT teleport horizontally
        for _ in 0..10 {
            world.step(&SimInput {
                climb_axis: 1.0,
                jump_held: true,
                ..Default::default()
            });
            let snap = world.snapshot();
            assert!(
                !snap.sidescroll.as_ref().unwrap().player_on_ladder,
                "Ladder re-latch must stay blocked during cooldown"
            );
            assert!(
                snap.player.pos.x.abs() < 0.25,
                "Move X/Y must not teleport Aoi horizontally out of slab, got x={}",
                snap.player.pos.x
            );
        }
    }

    #[test]
    fn sidescroll_last_safe_pos_ignores_ephemeral_bridge_and_respawns_on_solid() {
        let platforms = vec![game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-8.0, -2.0], [0.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        }];
        let pad_zones = vec![game_data::PadZoneSpec {
            rect: game_data::WorldRect::new([0.0, -0.3], [6.0, 0.0]),
            kind: game_data::PadZoneKind::HarmonicBridge,
            lift_force: 0.0,
            min_cutoff_hz: 0.0,
        }];
        let mut lvl = make_sidescroll_test_level(platforms, vec![], vec![], pad_zones, vec![]);
        lvl.entry_point = [-2.0, 0.0];

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());
        assert!(world.snapshot().sidescroll.unwrap().player_grounded);

        // Walk onto the HarmonicBridge
        for _ in 0..70 {
            world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.0),
                ..Default::default()
            });
            if world.snapshot().player.pos.x >= 2.0 {
                break;
            }
        }
        assert!(world.snapshot().player.pos.x >= 2.0);

        // Mute Channel 3 (Pads) and wait for Pad tail to expire so HarmonicBridge vanishes
        let mut mute_pads = SimInput::default();
        mute_pads.channel_toggle_pressed[2] = true;
        world.step(&mute_pads);

        let mut respawned_on_solid = false;
        for _ in 0..360 {
            world.step(&SimInput::default());
            let snap = world.snapshot();
            if snap.floating_texts.iter().any(|ft| ft.text == "RESPAWN") {
                assert!(
                    snap.player.pos.x <= -0.45,
                    "Pit respawn must land on SolidBlock (x <= -0.45), not over vanished bridge, got x={}",
                    snap.player.pos.x
                );
                assert!(
                    (snap.player.pos.y - 0.0).abs() < 0.05,
                    "Pit respawn must land cleanly at y=0.0, got y={}",
                    snap.player.pos.y
                );
                respawned_on_solid = true;
                break;
            }
        }
        assert!(
            respawned_on_solid,
            "Pit fall after HarmonicBridge vanished must respawn promptly onto SolidBlock"
        );
    }

    #[test]
    fn sidescroll_on_beat_double_jump_keeps_full_apex_when_space_released_next_tick() {
        let platforms = vec![game_data::PlatformSpec {
            rect: game_data::WorldRect::new([-10.0, -2.0], [10.0, 0.0]),
            kind: game_data::PlatformKind::SolidBlock,
            depth_z: 1.0,
            end_offset: [0.0, 0.0],
            cycle_bars: 2,
        }];
        let mut lvl = make_sidescroll_test_level(platforms, vec![], vec![], vec![], vec![]);
        lvl.entry_point = [0.0, 0.0];

        let mut world = GameWorld::new();
        world.enter_custom_level(lvl);
        world.step(&SimInput::default());

        // Jump from ground
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        for _ in 0..14 {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }
        while !(world.clock().beat_phase <= 0.16 || world.clock().beat_phase >= 0.84) {
            world.step(&SimInput {
                jump_held: true,
                ..Default::default()
            });
        }

        // Trigger On-Beat Double Jump on tick N, then IMMEDIATELY release Space on tick N+1!
        let y_start = world.snapshot().player.pos.y;
        world.step(&SimInput {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        });
        assert!(
            world.snapshot().floating_texts.iter().any(|ft| ft.text == "ON-BEAT!"),
            "Double jump must trigger ON-BEAT!"
        );

        let mut max_y = world.snapshot().player.pos.y;
        for _ in 0..60 {
            world.step(&SimInput {
                jump_held: false,
                ..Default::default()
            });
            let p = world.snapshot().player;
            max_y = max_y.max(p.pos.y);
            if p.vel.y <= 0.0 {
                break;
            }
        }
        let rise = max_y - y_start;
        assert!(
            rise >= 2.2,
            "On-beat double jump must keep full apex (>= 2.2 m) even when Space is released on tick N+1, got rise={rise}"
        );
    }

    #[test]
    fn anechoic_chamber_opens_portal_immediately_and_respawns_defeated_targets() {
        let mut world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
        assert!(
            world.snapshot().portal_open,
            "AnechoicChamber must open exit portal immediately on load"
        );

        // Move Aoi into Wave 1 trigger_bounds (x = 13..25) to spawn the 3 sandbox targets
        {
            let mut p = world
                .ecs
                .query::<&mut crate::world::Player>()
                .iter_mut(&mut world.ecs)
                .next()
                .unwrap();
            p.pos = Vec2::new(16.0, 0.0);
        }
        world.step(&SimInput::default());
        let spawned = world
            .snapshot()
            .enemies
            .iter()
            .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
            .count();
        assert!(spawned >= 3, "Expected AnechoicChamber wave 1 targets to spawn, got {spawned}");

        // Defeat all combat sandbox targets
        let combat_entities: Vec<bevy_ecs::prelude::Entity> = world
            .ecs
            .query::<(bevy_ecs::prelude::Entity, &crate::world::Enemy)>()
            .iter(&world.ecs)
            .filter(|(_, e)| e.kind != EnemyKind::SoundcheckDummy)
            .map(|(ent, _)| ent)
            .collect();
        for ent in combat_entities {
            world.ecs.despawn(ent);
        }

        // Wait 359 ticks (< 3.0 s): targets must not have respawned yet
        for _ in 0..359 {
            world.step(&SimInput::default());
        }
        assert_eq!(
            world
                .snapshot()
                .enemies
                .iter()
                .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
                .count(),
            0
        );

        // Tick 360 (3.0 s): targets respawn with floating cue!
        world.step(&SimInput::default());
        let respawned = world
            .snapshot()
            .enemies
            .iter()
            .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
            .count();
        assert!(
            respawned >= 3,
            "AnechoicChamber must respawn sandbox targets after 3.0 s (360 ticks), got {respawned}"
        );
        assert!(
            world
                .snapshot()
                .floating_texts
                .iter()
                .any(|ft| ft.text == "SANDBOX TARGETS RESET"),
            "Expected SANDBOX TARGETS RESET floating cue"
        );
    }

    #[test]
    fn live_channel3_pad_accompaniment_plays_and_mutes_cleanly() {
        let mut world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
        let mut pad_notes_when_on = 0usize;
        for _ in 0..240 {
            let cmds = world.step(&SimInput::default());
            pad_notes_when_on += cmds
                .iter()
                .filter(|c| matches!(c, AudioCommand::TriggerNote { slot: 2, .. }))
                .count();
        }
        assert!(
            pad_notes_when_on > 0,
            "Channel 3 (Pads) must auto-accompany live 2.5D stages from the Pad Piano Roll when ON"
        );

        // Toggle Channel 3 (index 2) OFF
        let mut toggle_off = SimInput::default();
        toggle_off.channel_toggle_pressed[2] = true;
        let _ = world.step(&toggle_off);
        assert!(!world.snapshot().spectrum.channel_active[2]);

        let mut pad_notes_when_off = 0usize;
        for _ in 0..240 {
            let cmds = world.step(&SimInput::default());
            pad_notes_when_off += cmds
                .iter()
                .filter(|c| matches!(c, AudioCommand::TriggerNote { slot: 2, .. }))
                .count();
        }
        assert_eq!(
            pad_notes_when_off, 0,
            "Muting Channel 3 (Pads) must silence Pad Piano Roll accompaniment immediately"
        );
    }
}
