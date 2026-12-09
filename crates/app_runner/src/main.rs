//! KRAFTWERK Act I desktop application binary & headless verification CLI.

mod app;
mod audio_bridge;
mod input;
mod midi;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .try_init();

    let mut args = std::env::args().skip(1);
    let mut smoke_test = false;
    let mut out_path = PathBuf::from("target/previews/live_act1_smoke.png");

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-test" => smoke_test = true,
            "--out" => {
                if let Some(p) = args.next() {
                    out_path = PathBuf::from(p);
                }
            }
            other => {
                eprintln!("Unknown argument '{other}' (supported: --smoke-test --out <path>)");
            }
        }
    }

    let result = if smoke_test {
        app::run_smoke_test(&out_path)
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
    use super::audio_bridge::{command_to_dsp_message, sync_rack_to_audio};
    use super::input::InputManager;
    use super::ui::UiAction;
    use engine_core::{AudioCommand, GameWorld, SfxKind, SimInput};
    use game_data::{Act1ZoneId, GroovePreset, MacroControls, PatchCartridge};
    use glam::Vec2;
    use synth_dsp::{AudioBackendMode, AudioHandle, DspMessage, DspSfx};
    use winit::event::ElementState;
    use winit::keyboard::{KeyCode, PhysicalKey};

    #[test]
    fn audio_bridge_translates_commands_and_syncs_rack() {
        let patches = PatchCartridge::starter_cartridges();
        let cmd_patch = AudioCommand::UpdatePatch {
            slot: 1,
            patch: Box::new(patches[1].clone()),
        };
        let msg = command_to_dsp_message(&cmd_patch).expect("valid slot");
        assert!(matches!(msg, DspMessage::UpdateSlotParams { slot: 1, .. }));

        let sfx = command_to_dsp_message(&AudioCommand::SfxEvent(SfxKind::ParrySuccess)).unwrap();
        assert!(matches!(sfx, DspMessage::Sfx(DspSfx::ParrySuccess)));

        let world = GameWorld::new();
        let mut audio = AudioHandle::start(AudioBackendMode::SharedDefault);
        sync_rack_to_audio(&world, &mut audio);
    }

    #[test]
    fn session_handles_ui_actions_and_120hz_steps() {
        let mut session = KraftwerkSession::new().expect("session init");
        assert_eq!(session.world.zone(), Act1ZoneId::TitleIntro);

        session.apply_ui_actions(vec![UiAction::StartGame]);
        assert_eq!(session.world.zone(), Act1ZoneId::NeukoellnWgHub);

        session.apply_ui_actions(vec![
            UiAction::ToggleWorkbench,
            UiAction::SelectSlot(1),
            UiAction::ApplyMacro(
                1,
                MacroControls {
                    edge: 0.8,
                    reach: 0.75,
                    tail: 0.6,
                    groove: GroovePreset::EuclideanSwarm,
                },
            ),
            UiAction::FireSoundcheckSlot(1),
        ]);
        assert!(session.ui_state.workbench_open);

        for _ in 0..30 {
            let _ = session.step_frame(1.0 / 60.0, Vec2::new(1280.0, 720.0), false);
        }
        assert!(session.world.snapshot().soundcheck.total_hits > 0);

        // Base64 roundtrip import via UiAction
        let encoded = PatchCartridge::starter_cartridges()[5]
            .to_base64_string()
            .unwrap();
        session.apply_ui_actions(vec![UiAction::ImportBase64(1, encoded)]);
        assert_eq!(
            session.world.slot_patch(1).unwrap().patch_name,
            "Phrygian_303_Venom"
        );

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
}
