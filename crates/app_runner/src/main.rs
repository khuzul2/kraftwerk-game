//! KRAFTWERK Act I desktop application binary & headless verification CLI.

mod app;
mod audio_bridge;
mod daw_ui;
mod input;
mod knob;
mod midi;
mod piano_roll;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;

use game_data::LevelRegistry;

fn main() -> ExitCode {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .try_init();

    let mut args = std::env::args().skip(1);
    let mut smoke_test = false;
    let mut out_path = PathBuf::from("target/previews/live_act1_smoke.png");
    let mut playtest_dir: Option<PathBuf> = None;
    let mut level_path: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-test" => smoke_test = true,
            "--out" => {
                if let Some(p) = args.next() {
                    out_path = PathBuf::from(p);
                }
            }
            "--playtest-session" => {
                if let Some(p) = args.next() {
                    playtest_dir = Some(PathBuf::from(p));
                } else {
                    eprintln!("--playtest-session requires an output directory argument");
                    return ExitCode::FAILURE;
                }
            }
            "--level" => {
                if let Some(p) = args.next() {
                    level_path = Some(PathBuf::from(p));
                } else {
                    eprintln!("--level requires a path to a .level.ron file");
                    return ExitCode::FAILURE;
                }
            }
            other => {
                eprintln!(
                    "Unknown argument '{other}' (supported: --smoke-test --out <path> | --playtest-session <dir> | --level <path>)"
                );
            }
        }
    }

    let custom_level = if let Some(ref lp) = level_path {
        match LevelRegistry::load_level_file(lp) {
            Ok(lvl) => Some(lvl),
            Err(err) => {
                eprintln!("Failed to load level '{}': {err}", lp.display());
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let result = if let Some(dir) = playtest_dir {
        app::run_playtest_session(&dir)
    } else if smoke_test {
        app::run_smoke_test(&out_path, custom_level)
    } else if let Some(lvl) = custom_level {
        app::KraftwerkApp::new_with_custom_level(Some(lvl)).and_then(|app| app.run())
    } else {
        app::KraftwerkApp::new().and_then(|app| app.run())
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("KRAFTWERK fatal error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::app::KraftwerkSession;
    use super::audio_bridge::{
        command_to_dsp_message, sync_rack_to_audio, sync_settings_to_audio,
    };
    use super::daw_ui::{
        cycle_unlocked_stage, paint_drum_step_press, pretty_patch_name, velocity_from_stem_y,
        DawTrack,
    };
    use super::input::InputManager;
    use super::knob::{apply_knob_delta, format_knob_value, norm_to_value, value_to_norm};
    use super::ui::{AppScreen, UiAction, UiState};
    use engine_core::{AudioCommand, GameWorld, SfxKind, SimInput};
    use game_data::{
        Act1ZoneId, BeatPattern, DrumInstrument, GameSettings, LevelRegistry, PatchCartridge,
        RainDensity, SaveProfile, StepVelocity,
    };
    use glam::Vec2;
    use synth_dsp::{AudioBackendMode, AudioHandle, DspMessage, DspSfx};
    use winit::event::ElementState;
    use winit::keyboard::{KeyCode, PhysicalKey};

    #[test]
    fn audio_bridge_translates_commands_and_syncs_rack_and_settings() {
        let patches = PatchCartridge::starter_act1_base_rack();
        let cmd_patch = AudioCommand::UpdatePatch {
            slot: 1,
            patch: Box::new(patches[1].clone()),
        };
        let msg = command_to_dsp_message(&cmd_patch).expect("valid slot");
        assert!(matches!(msg, DspMessage::UpdateSlotParams { slot: 1, .. }));

        let drum_cmd = command_to_dsp_message(&AudioCommand::TriggerDrum {
            instrument: DrumInstrument::Cowbell808,
            velocity: 0.9,
        })
        .unwrap();
        assert!(matches!(
            drum_cmd,
            DspMessage::TriggerDrum {
                instrument: DrumInstrument::Cowbell808,
                ..
            }
        ));

        let muffle_cmd = command_to_dsp_message(&AudioCommand::SetPauseMuffle(true)).unwrap();
        assert!(matches!(muffle_cmd, DspMessage::SetPauseMuffle(true)));

        let amb_cmd = command_to_dsp_message(&AudioCommand::SetAmbience {
            active: true,
            rain_level: 0.8,
        })
        .unwrap();
        assert!(matches!(
            amb_cmd,
            DspMessage::SetAmbience { active: true, .. }
        ));

        for (sfx_in, expected) in [
            (SfxKind::ParrySuccess, DspSfx::ParrySuccess),
            (SfxKind::PylonEmp, DspSfx::PylonEmp),
            (SfxKind::CrateBreak, DspSfx::CrateBreak),
            (SfxKind::UpgradeBuy, DspSfx::UpgradeBuy),
            (SfxKind::RankFanfare, DspSfx::RankFanfare),
            (SfxKind::MidBossPhase, DspSfx::MidBossPhase),
        ] {
            let sfx = command_to_dsp_message(&AudioCommand::SfxEvent(sfx_in)).unwrap();
            assert!(matches!(sfx, DspMessage::Sfx(d) if d == expected));
        }

        let world = GameWorld::new();
        let mut audio = AudioHandle::start(AudioBackendMode::SharedDefault);
        sync_rack_to_audio(&world, &mut audio);
        let settings = GameSettings {
            rain_density: RainDensity::High,
            ..GameSettings::default()
        };
        sync_settings_to_audio(&settings, world.zone(), &mut audio);
    }

    #[test]
    fn rotary_knob_clamping_log_scaling_and_drag_math() {
        let log_range = 80.0..=6000.0;
        let mid_val = norm_to_value(0.5, &log_range, true);
        let expected_geo_mean = (80.0_f32 * 6000.0_f32).sqrt();
        assert!((mid_val - expected_geo_mean).abs() < 0.5);
        assert!((value_to_norm(mid_val, &log_range, true) - 0.5).abs() < 1e-4);

        // Clamping at boundaries and handling non-finite inputs
        assert_eq!(value_to_norm(f32::NAN, &log_range, true), 0.0);
        assert_eq!(norm_to_value(1.8, &log_range, true), 6000.0);
        assert_eq!(norm_to_value(-0.4, &log_range, true), 80.0);

        // Dragging up increases; Shift fine precision scales by 0.2x
        let lin_range = 0.0..=1.0;
        let coarse = apply_knob_delta(0.5, &lin_range, false, 28.0, 0.0, false);
        let fine = apply_knob_delta(0.5, &lin_range, false, 28.0, 0.0, true);
        assert!((coarse - 0.7).abs() < 1e-4);
        assert!((fine - 0.54).abs() < 1e-4);

        assert_eq!(format_knob_value(1850.0, "Hz"), "1850 Hz");
        assert_eq!(format_knob_value(0.68, ""), "0.68");
        assert_eq!(format_knob_value(140.0, "ms"), "140 ms");
        assert_eq!(format_knob_value(0.24, "%"), "24%");
    }

    #[test]
    fn session_handles_ui_actions_stage_lockin_and_save_settings_wiring() {
        let mut session = KraftwerkSession::new_ephemeral().expect("ephemeral session init");
        assert_eq!(session.ui_state.app_screen, AppScreen::MainMenu);
        assert_eq!(session.world.zone(), Act1ZoneId::Stage1SpaetiRain);

        // Continue into Neukölln WG Studio (unobstructed Fixed 2D room by default; [B] opens DAW)
        session.apply_ui_actions(vec![UiAction::ContinueCampaign]);
        assert_eq!(session.ui_state.app_screen, AppScreen::InGame);
        assert_eq!(session.world.zone(), Act1ZoneId::NeukoellnWgStudio);
        assert!(!session.ui_state.workbench_open);
        session.apply_ui_actions(vec![UiAction::ToggleStudioConsole]);
        assert!(session.ui_state.workbench_open);

        // Update 4-bar Beat & fire Soundcheck Dummy
        let electro = BeatPattern::starter_electro_syncopated();
        session.apply_ui_actions(vec![
            UiAction::SetBeatPattern(Box::new(electro.clone())),
            UiAction::SelectSlot(1),
            UiAction::FireSoundcheckSlot(1),
        ]);
        assert_eq!(session.world.save_profile().beat.name, electro.name);

        for _ in 0..30 {
            let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        }
        assert!(session.world.snapshot().soundcheck.total_hits > 0);

        // Base64 import strips FX for Act I (starter waveforms succeed; locked osc rejected cleanly)
        let mut starter_b64_src = PatchCartridge::starter_cartridges()[5].clone();
        // starter_cartridges()[5] uses Sawtooth/Square, so it succeeds and strips FX
        let encoded = starter_b64_src.to_base64_string().unwrap();
        session.apply_ui_actions(vec![UiAction::ImportBase64(1, encoded)]);
        let imported = session.world.slot_patch(1).unwrap();
        assert_eq!(imported.patch_name, "Phrygian_303_Venom");
        match &imported.engine {
            game_data::SynthEngine::Subtractive { fx_chain, .. } => assert!(fx_chain.is_empty()),
        }

        // Locked Act I oscillator import is rejected cleanly
        let game_data::SynthEngine::Subtractive { osc1, .. } = &mut starter_b64_src.engine;
        osc1.waveform = game_data::WaveformKind::HardSyncAcid.default_waveform();
        let locked_b64 = starter_b64_src.to_base64_string().unwrap();
        session.apply_ui_actions(vec![UiAction::ImportBase64(1, locked_b64)]);
        assert!(session
            .ui_state
            .status_message
            .as_ref()
            .is_some_and(|(m, ok)| !ok && m.contains("locked")));

        // Audition stage sync updates Studio snapshot & clock BPM
        session.apply_ui_actions(vec![UiAction::SetStudioAuditionStage(
            Act1ZoneId::Stage5UBahnTunnel,
        )]);
        assert_eq!(
            session.world.snapshot().studio_audition_stage,
            Act1ZoneId::Stage5UBahnTunnel
        );
        assert!((session.world.snapshot().clock.bpm - 132.0).abs() < 0.01);

        // Launch Stage 1 -> Stage Lock-In enforced & Studio Console closes
        session.apply_ui_actions(vec![UiAction::LaunchStage(Act1ZoneId::Stage1SpaetiRain)]);
        assert_eq!(session.world.zone(), Act1ZoneId::Stage1SpaetiRain);
        assert!(!session.ui_state.workbench_open);
        assert!(!session
            .world
            .set_beat_pattern(BeatPattern::starter_industrial_drive()));

        // Esc pauses combat; Space buffered while paused must not leak into Dash on resume
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Escape), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert_eq!(session.ui_state.app_screen, AppScreen::Paused);

        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);

        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Escape), ElementState::Released, false);
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Escape), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert_eq!(session.ui_state.app_screen, AppScreen::InGame);
        assert!(!session.world.snapshot().player.is_dashing);

        // Verify temp-path Save & Settings wiring
        let tmp = std::env::temp_dir().join("kraftwerk_app_runner_wiring_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let s_path = tmp.join("settings.ron");
        let p_path = tmp.join("save.ron");
        let settings = GameSettings {
            bloom_intensity: 1.25,
            ..GameSettings::default()
        };
        session.apply_ui_actions(vec![UiAction::ApplySettings(settings.clone())]);
        session.ui_state.settings.save_to_path(&s_path).unwrap();
        assert_eq!(GameSettings::load_from_path(&s_path).bloom_intensity, 1.25);

        let mut synced_profile = SaveProfile::default();
        session.world.sync_to_save_profile(&mut synced_profile);
        synced_profile.save_to_path(&p_path).unwrap();
        let loaded = SaveProfile::load_from_path(&p_path).unwrap();
        assert_eq!(loaded.rack_slots[1].patch_name, "Phrygian_303_Venom");
        let _ = std::fs::remove_dir_all(&tmp);

        let _ = session.world.step(&SimInput::default());
    }

    #[test]
    fn take_hotkeys_consumes_once_and_does_not_double_trigger() {
        let mut input = InputManager::new();
        for code in [KeyCode::KeyB, KeyCode::Escape, KeyCode::F11, KeyCode::KeyT] {
            input.handle_key_event(PhysicalKey::Code(code), ElementState::Pressed, false);
        }

        // First call consumes all 4 hotkeys
        let hk1 = input.take_hotkeys(false);
        assert!(hk1.toggle_workbench);
        assert!(hk1.close_workbench);
        assert!(hk1.toggle_fullscreen);
        assert!(hk1.fire_workbench_test);

        // Second immediate call (sub-8.33ms render frame before build_sim_input) must not re-fire
        let hk2 = input.take_hotkeys(false);
        assert!(!hk2.toggle_workbench);
        assert!(!hk2.close_workbench);
        assert!(!hk2.toggle_fullscreen);
        assert!(!hk2.fire_workbench_test);

        // Release keys before pressing again, then test text_edit_focused gating:
        // B/F11/T stay suppressed while Escape still closes.
        for code in [KeyCode::KeyB, KeyCode::Escape, KeyCode::F11, KeyCode::KeyT] {
            input.handle_key_event(PhysicalKey::Code(code), ElementState::Released, false);
            input.handle_key_event(PhysicalKey::Code(code), ElementState::Pressed, false);
        }
        let hk_text = input.take_hotkeys(true);
        assert!(!hk_text.toggle_workbench);
        assert!(!hk_text.toggle_fullscreen);
        assert!(!hk_text.fire_workbench_test);
        assert!(hk_text.close_workbench);
    }

    #[test]
    fn studio_daw_space_preview_track_keys_and_audition_actions() {
        let mut session = KraftwerkSession::new_ephemeral().expect("ephemeral session init");
        session.apply_ui_actions(vec![UiAction::ContinueCampaign]);
        assert!(session.world.is_in_studio());
        assert!(!session.ui_state.workbench_open);
        session.apply_ui_actions(vec![UiAction::ToggleStudioConsole]);
        assert!(session.ui_state.workbench_open);
        assert_eq!(session.ui_state.daw.track, DawTrack::Drums);
        assert!(!session.world.snapshot().studio_preview_playing);

        // Pressing Space in Studio DAW toggles studio preview without triggering Dash
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert!(session.world.snapshot().studio_preview_playing);
        assert!(!session.world.snapshot().player.is_dashing);

        // Pressing 1 switches to Synth Track 1 Lead (slot 1); pressing 2 switches to Synth Track 2 Bass (slot 0);
        // pressing 0 switches back to Drums
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Digit1), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert_eq!(session.ui_state.daw.track, DawTrack::Synth(1));
        assert_eq!(session.ui_state.selected_slot, 1);

        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Digit2), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert_eq!(session.ui_state.daw.track, DawTrack::Synth(0));
        assert_eq!(session.ui_state.selected_slot, 0);

        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Digit0), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert_eq!(session.ui_state.daw.track, DawTrack::Drums);

        // Pressing Space again stops studio preview
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Released, false);
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert!(!session.world.snapshot().studio_preview_playing);

        // AuditionDrum & AuditionSynthNote dispatch cleanly without panic
        session.apply_ui_actions(vec![
            UiAction::AuditionDrum(DrumInstrument::Kick),
            UiAction::AuditionSynthNote {
                slot: 1,
                midi_note: 69,
            },
        ]);
    }

    #[test]
    fn daw_velocity_painting_stem_lane_and_stage_cycling_math() {
        let mut beat = BeatPattern::new("Test");
        // Normal LMB press on Off step paints Normal; pressing again erases to Off
        assert_eq!(
            paint_drum_step_press(&mut beat, DrumInstrument::Kick, 0, false, false),
            StepVelocity::Normal
        );
        assert_eq!(beat.get_velocity(DrumInstrument::Kick, 0), StepVelocity::Normal);

        // Shift+LMB cycles Normal -> Accent -> Ghost -> Normal
        assert_eq!(
            paint_drum_step_press(&mut beat, DrumInstrument::Kick, 0, true, false),
            StepVelocity::Accent
        );
        assert_eq!(
            paint_drum_step_press(&mut beat, DrumInstrument::Kick, 0, true, false),
            StepVelocity::Ghost
        );
        assert_eq!(
            paint_drum_step_press(&mut beat, DrumInstrument::Kick, 0, true, false),
            StepVelocity::Normal
        );

        // RMB erase sets Off
        assert_eq!(
            paint_drum_step_press(&mut beat, DrumInstrument::Kick, 0, false, true),
            StepVelocity::Off
        );

        // Velocity Stem Lane Y mapping
        assert_eq!(velocity_from_stem_y(0.05), StepVelocity::Off);
        assert_eq!(velocity_from_stem_y(0.32), StepVelocity::Ghost);
        assert_eq!(velocity_from_stem_y(0.65), StepVelocity::Normal);
        assert_eq!(velocity_from_stem_y(0.95), StepVelocity::Accent);

        // Unlocked stage cycling
        assert_eq!(
            cycle_unlocked_stage(Act1ZoneId::Stage1SpaetiRain, 3, false, 1),
            Act1ZoneId::Stage2BackAlley
        );
        assert_eq!(
            cycle_unlocked_stage(Act1ZoneId::Stage1SpaetiRain, 3, false, -1),
            Act1ZoneId::Stage3AltbauHinterhof
        );
        assert_eq!(
            cycle_unlocked_stage(Act1ZoneId::Stage8SubstationBoss, 8, true, 1),
            Act1ZoneId::BSideKottiUnderground
        );
    }

    #[test]
    fn custom_level_boot_restart_and_dialogue_autofade_timer() {
        let assets = LevelRegistry::resolve_assets_dir().expect("assets dir");
        let lvl = LevelRegistry::load_level_file(
            &assets.join("levels").join("stage_03_altbau_hinterhof.level.ron"),
        )
        .expect("stage 03 level parses");
        let expected_name = lvl.display_name.clone();

        let mut session =
            KraftwerkSession::new_with_custom_level(Some(lvl), false).expect("custom session");
        assert_eq!(session.ui_state.app_screen, AppScreen::InGame);
        assert!(!session.ui_state.workbench_open);
        let snap = session.world.snapshot();
        assert!(snap.is_custom_level);
        assert_eq!(snap.level_display_name, expected_name);

        // RestartCurrentStage re-enters the loaded custom level
        session.apply_ui_actions(vec![UiAction::RestartCurrentStage]);
        assert!(session.world.snapshot().is_custom_level);
        assert_eq!(session.world.snapshot().level_display_name, expected_name);

        // Dialogue auto-fade timer advances cleanly and resets on new speaker/text
        let mut ui = UiState::default();
        ui.advance_dialogue_timer("AOI", "Line 1", 0.0);
        assert_eq!(ui.dialogue_timer_secs, 0.0);
        ui.advance_dialogue_timer("AOI", "Line 1", 5.5);
        assert!((ui.dialogue_timer_secs - 5.5).abs() < 1e-5);
        ui.advance_dialogue_timer("AOI", "Line 2", 0.5);
        assert_eq!(ui.dialogue_timer_secs, 0.0);
        assert!(!ui.dialogue_dismissed);
    }

    #[test]
    fn pretty_patch_name_formats_internal_ids() {
        assert_eq!(pretty_patch_name("Act1_Neukoelln_Sub"), "Neukoelln Sub");
        assert_eq!(pretty_patch_name("Act1_Hirajoshi_Saw"), "Hirajoshi Saw");
        assert_eq!(pretty_patch_name("Act1_Rain_Glass_Pad"), "Rain Glass Pad");
        assert_eq!(pretty_patch_name("Act1_Transient_Square"), "Transient Square");
        assert_eq!(pretty_patch_name("Phrygian_303_Venom"), "Phrygian 303 Venom");
    }

    #[test]
    fn sidescroll_controls_and_anechoic_hot_edit_daw_flow() {
        let mut session = KraftwerkSession::new_ephemeral().expect("ephemeral session init");
        session.apply_ui_actions(vec![UiAction::EnterAnechoicChamber]);
        assert_eq!(session.world.zone(), Act1ZoneId::AnechoicChamber);
        assert!(session.world.is_in_studio());
        assert!(!session.ui_state.workbench_open);
        assert!(session.world.snapshot().sidescroll.is_some());

        // [B] toggles Hot-Edit DAW inside Anechoic Chamber
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::KeyB), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert!(session.ui_state.workbench_open);

        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::KeyB), ElementState::Released, false);
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::KeyB), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        assert!(!session.ui_state.workbench_open);

        // Side-scroll controls: Space jump, Shift dash, Z/2 channel toggles
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed, false);
        session
            .input
            .handle_key_event(PhysicalKey::Code(KeyCode::KeyZ), ElementState::Pressed, false);
        let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false, false);
        let snap = session.world.snapshot();
        assert!(snap.player.vel.y > 5.0, "Space must jump in 2.5D Anechoic Chamber");
        assert!(
            !snap.spectrum.channel_active[0],
            "Z / Digit1 must toggle Lead channel mute"
        );
    }
}
