//! KRAFTWERK deterministic 120 Hz simulation engine.

pub mod audio_cmd;
pub mod clock;
pub mod physics_compiler;
pub mod sequencer;
pub mod world;

pub use audio_cmd::{AudioCommand, SfxKind};
pub use clock::{BeatQuality, MasterClock, SIM_DT, SIM_DT_F64, SIM_HZ};
pub use physics_compiler::CompiledPatchStats;
pub use sequencer::{bjorklund, mask_step, SequencerEvent, SlotSequencer, TuringRegister};
pub use world::{
    AttackSnapshot, ClockSnapshot, EnemySnapshot, FloatingTextSnapshot, GameWorld, HazardKind,
    HazardSnapshot, PadFieldSnapshot, PickupSnapshot, PlayerSnapshot, RenderSnapshot, SimInput,
    SlideRibbonSnapshot, SlotHudSnapshot, SoundcheckTelemetry,
};

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::{Act1ZoneId, EnemyKind, PatchCartridge, SynthEngine};
    use glam::Vec2;

    #[test]
    fn bjorklund_euclidean_patterns_match_canonical_counts_and_steps() {
        let e38 = bjorklund(3, 8, 0);
        assert_eq!(e38.count_ones(), 3);
        // Tresillo: steps 0, 3, 6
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
    fn compiled_patch_stats_enforce_two_sided_tradeoffs() {
        let base = PatchCartridge::starter_cartridges().remove(1);

        // Cutoff trade-off: high cutoff = longer/faster/narrower; low cutoff = wider/higher poise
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

        // Resonance Q trade-off: higher crit + shred vs higher Voice Heat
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

        // Slow attack vs fast attack: slow = longer windup + higher damage & threshold power
        let gate_crusher = &PatchCartridge::starter_cartridges()[6];
        let acid_slicer = &PatchCartridge::starter_cartridges()[1];
        let s_gate = CompiledPatchStats::compile(gate_crusher);
        let s_acid = CompiledPatchStats::compile(acid_slicer);
        assert!(s_gate.windup_ticks > s_acid.windup_ticks);
        assert!(s_gate.base_damage > s_acid.base_damage);
        assert!(s_gate.threshold_power > s_acid.threshold_power);

        // Overdrive / Bitcrusher shield break & Voice Heat
        let breaker = &PatchCartridge::starter_cartridges()[4];
        let sub = &PatchCartridge::starter_cartridges()[0];
        let s_brk = CompiledPatchStats::compile(breaker);
        let s_sub = CompiledPatchStats::compile(sub);
        assert!(s_brk.shield_break_mult > s_sub.shield_break_mult);
        assert!(s_brk.voice_heat_per_shot > s_sub.voice_heat_per_shot);

        // Delay echoes & polyphony cost
        let tape_echo = &PatchCartridge::starter_cartridges()[7];
        let s_tape = CompiledPatchStats::compile(tape_echo);
        assert!(s_tape.delay_echo_count >= 2);
        assert!(s_tape.polyphony_cost > s_sub.polyphony_cost);
    }

    #[test]
    fn determinism_10000_ticks_produces_identical_state_hashes() {
        let mut w1 = GameWorld::with_zone(Act1ZoneId::SpaetiAlleyRun1);
        let mut w2 = GameWorld::with_zone(Act1ZoneId::SpaetiAlleyRun1);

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
            };

            let c1 = w1.step(&input);
            let c2 = w2.step(&input);
            assert_eq!(c1.len(), c2.len(), "Audio command count diverged at tick {tick}");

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
    fn act1_full_progression_hub_to_victory() {
        let mut world = GameWorld::new();
        assert_eq!(world.zone(), Act1ZoneId::TitleIntro);

        // Press interact to enter Neukoelln WG Studio Hub
        world.step(&SimInput {
            interact_pressed: true,
            ..Default::default()
        });
        assert_eq!(world.zone(), Act1ZoneId::NeukoellnWgHub);

        // Test Soundcheck Dummy in Hub
        for t in 0..80 {
            let snap = world.snapshot();
            let dummy = snap
                .enemies
                .iter()
                .find(|e| e.kind == EnemyKind::SoundcheckDummy)
                .expect("Soundcheck dummy must exist in Hub");
            world.step(&SimInput {
                aim_world: dummy.pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t == 0, false, false],
                ..Default::default()
            });
        }
        assert!(world.snapshot().soundcheck.total_hits > 0);

        // Walk into Hub portal -> SpaetiAlleyRun1
        for _ in 0..400 {
            let snap = world.snapshot();
            if snap.zone == Act1ZoneId::SpaetiAlleyRun1 {
                break;
            }
            let portal = snap.portal_pos.expect("Hub portal exists");
            let dir = (portal - snap.player.pos).normalize_or_zero();
            world.step(&SimInput {
                move_vec: dir,
                ..Default::default()
            });
        }
        assert_eq!(world.zone(), Act1ZoneId::SpaetiAlleyRun1);

        // Equip Gate Crusher Cannon (index 6) in Slot 1 & Overdrive Breaker or Venom when needed,
        // and fight through SpaetiAlleyRun1 -> TransformerYardRun2 -> EvictionTransformerBoss -> Act1Victory
        let all_patches = PatchCartridge::starter_cartridges();
        world.set_slot_patch(0, all_patches[6].clone()); // Gate_Crusher_Cannon for Noise-Gate Turrets
        world.set_slot_patch(1, all_patches[5].clone()); // Phrygian_303_Venom for rapid tracking

        let mut safety_ticks = 0;
        while world.zone() != Act1ZoneId::Act1Victory && safety_ticks < 24_000 {
            safety_ticks += 1;
            let snap = world.snapshot();

            // Keep player topped up if testing pure combat progression speed, while still fighting naturally
            let mut move_vec = Vec2::ZERO;
            let mut aim_world = snap.player.pos + Vec2::X;
            let mut fire_sub = false;
            let mut fire_lead = false;

            if snap.portal_open {
                if let Some(portal) = snap.portal_pos {
                    move_vec = (portal - snap.player.pos).normalize_or_zero();
                }
            } else if let Some(target) = snap
                .enemies
                .iter()
                .filter(|e| e.kind != EnemyKind::SoundcheckDummy)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(snap.player.pos)
                        .total_cmp(&b.pos.distance_squared(snap.player.pos))
                })
            {
                aim_world = target.pos;
                let dist = target.pos.distance(snap.player.pos);
                if dist > 2.8 {
                    move_vec = (target.pos - snap.player.pos).normalize_or_zero();
                } else if dist < 1.6 {
                    move_vec = (snap.player.pos - target.pos).normalize_or_zero();
                }

                // Swap to Overdrive Breaker if shielded target exists, Gate Crusher if closed Noise-Gate
                if target.shield > 0.0 {
                    if world.slot_patch(0).map(|p| p.patch_name.as_str()) != Some("Spaeti_Overdrive_Breaker") {
                        world.set_slot_patch(0, all_patches[4].clone());
                    }
                    fire_sub = true;
                } else if target.gate_threshold > 0.0 && !target.gate_breached {
                    if world.slot_patch(0).map(|p| p.patch_name.as_str()) != Some("Gate_Crusher_Cannon") {
                        world.set_slot_patch(0, all_patches[6].clone());
                    }
                    fire_sub = true;
                } else {
                    fire_lead = true;
                    if dist < 3.4 && safety_ticks % 24 == 0 {
                        fire_sub = true;
                    }
                }
            }

            world.step(&SimInput {
                move_vec,
                aim_world,
                slot_held: [fire_sub, fire_lead, safety_ticks % 180 == 0, false],
                slot_just_pressed: [
                    fire_sub && safety_ticks % 22 == 0,
                    fire_lead && safety_ticks % 12 == 0,
                    safety_ticks % 180 == 0,
                    safety_ticks % 70 == 0,
                ],
                dash_pressed: safety_ticks % 85 == 0,
                drop_overload_pressed: snap.player.crowd_resonance >= 100.0,
                ..Default::default()
            });
        }

        assert_eq!(
            world.zone(),
            Act1ZoneId::Act1Victory,
            "Failed to clear Act I within {safety_ticks} ticks (stuck in {:?}, wave {}/{})",
            world.zone(),
            world.snapshot().wave_index,
            world.snapshot().total_waves
        );
    }
}
