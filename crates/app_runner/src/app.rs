//! Interactive `winit 0.30.13` + `wgpu 30.0` + `vello` + `egui 0.38` application runner,
//! full Act I Game Shell (`MainMenu` / `InGame` / `Paused` / `StageClear`), and automated
//! `--playtest-session <dir>` + `--smoke-test` headless verification suites.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anim_rig::{AoiRigPose, AoiRigState};
use engine_core::{GameWorld, RenderSnapshot, SimInput, SIM_DT, SIM_DT_F64};
use game_data::{
    Act1ZoneId, AoiAnimState, AoiExpression, DrumInstrument, EnemyKind, GameSettings,
    PatchCartridge, SaveProfile, SynthEngine,
};
use glam::Vec2;
use synth_dsp::telemetry::AudioTelemetry;
use synth_dsp::{AudioBackendMode, AudioHandle, DspMessage, DspSfx, SynthEngineCore};
use vector_render::{
    HeadlessGpu, Isometric2To1, RenderEffectsConfig, SceneComposer, SvgLibrary,
    VectorGpuRenderer,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio_bridge::{
    command_to_dsp_message, dispatch_audio_commands, sync_rack_to_audio, sync_settings_to_audio,
};
use crate::input::{apply_midi_cc_to_patch, InputManager, SimInputContext};
use crate::ui::{build_ui, AppScreen, SettingsTab, StudioTab, UiAction, UiFrameData, UiState};

const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 720;
const MAX_SUBSTEPS_PER_FRAME: usize = 8;

/// Computes the exact 2:1 isometric camera matching [`SceneComposer::compose`].
#[inline]
pub fn camera_for_snapshot(snapshot: &RenderSnapshot, viewport: Vec2) -> Isometric2To1 {
    let cam_world = match snapshot.zone {
        Act1ZoneId::NeukoellnWgStudio | Act1ZoneId::Act1Victory => snapshot.player.pos * 0.25,
        _ => snapshot.player.pos * 0.45,
    };
    Isometric2To1::for_viewport(cam_world, viewport)
}

/// Per-frame non-simulation control flags returned by [`KraftwerkSession::step_frame`].
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameControlFlags {
    pub clear_egui_focus: bool,
    pub quit_requested: bool,
}

/// Complete game simulation, animation, audio, input, and vector-scene session.
pub struct KraftwerkSession {
    pub world: GameWorld,
    pub aoi_rig: AoiRigState,
    pub aoi_pose: AoiRigPose,
    pub audio: Option<AudioHandle>,
    pub input: InputManager,
    pub ui_state: UiState,
    pub scene_composer: SceneComposer,
    pub svg_library: SvgLibrary,
    pub telemetry: AudioTelemetry,
    pub sim_accum: f64,
    pub persist_to_disk: bool,
    pub quit_requested: bool,
    prev_zone: Act1ZoneId,
    prev_calibrator_beat: Option<u64>,
    soundcheck_pulse_ticks: u16,
    soundcheck_pulse_slot: usize,
    soundcheck_pulse_just_pressed: bool,
}

impl KraftwerkSession {
    /// Creates an interactive session loading persisted `settings.ron` and `save.ron`.
    pub fn new() -> Result<Self, String> {
        let settings = GameSettings::load_or_default();
        let has_existing_save = SaveProfile::exists();
        let save_profile = SaveProfile::load_or_new();
        Self::with_persistence(settings, save_profile, has_existing_save, true)
    }

    /// Creates a non-persisting session (used by `--smoke-test`, `--playtest-session`, and unit tests)
    /// so automated runs never touch the user's `%APPDATA%\KRAFTWERK\` files.
    pub fn new_ephemeral() -> Result<Self, String> {
        Self::with_persistence(
            GameSettings::default(),
            SaveProfile::default(),
            false,
            false,
        )
    }

    fn with_persistence(
        settings: GameSettings,
        save_profile: SaveProfile,
        has_existing_save: bool,
        persist_to_disk: bool,
    ) -> Result<Self, String> {
        // Boot onto the live animated rainy Neukölln street behind the Main Menu.
        let mut world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
        world.apply_settings(&settings);
        world.apply_save_profile(&save_profile);

        let mut aoi_rig = AoiRigState::new();
        let snap = world.snapshot();
        let aoi_pose = aoi_rig.update(
            snap.player.anim_state,
            snap.player.expression,
            snap.player.vel,
            snap.player.aim_dir,
            snap.clock.beat_pulse,
            SIM_DT,
        );

        let audio_mode = if settings.low_latency_audio {
            AudioBackendMode::ExclusiveLowLatency
        } else {
            AudioBackendMode::SharedDefault
        };
        let mut audio = AudioHandle::start(audio_mode);
        sync_rack_to_audio(&world, &mut audio);
        sync_settings_to_audio(&settings, world.zone(), &mut audio);

        let ui_state = UiState::new(settings, save_profile, has_existing_save);
        let svg_library = SvgLibrary::new().map_err(|e| format!("Failed to load SVGs: {e}"))?;
        let prev_zone = world.zone();

        Ok(Self {
            world,
            aoi_rig,
            aoi_pose,
            audio: Some(audio),
            input: InputManager::new(),
            ui_state,
            scene_composer: SceneComposer::new(),
            svg_library,
            telemetry: AudioTelemetry::default(),
            sim_accum: 0.0,
            persist_to_disk,
            quit_requested: false,
            prev_zone,
            prev_calibrator_beat: None,
            soundcheck_pulse_ticks: 0,
            soundcheck_pulse_slot: 1,
            soundcheck_pulse_just_pressed: false,
        })
    }

    pub fn active_slots(&self) -> [PatchCartridge; 4] {
        std::array::from_fn(|i| {
            self.world
                .slot_patch(i)
                .cloned()
                .unwrap_or_else(|| PatchCartridge::starter_act1_base_rack()[i].clone())
        })
    }

    fn effects_config(&self) -> RenderEffectsConfig {
        RenderEffectsConfig {
            bloom_intensity: self.ui_state.settings.bloom_intensity,
            screen_shake: self.ui_state.settings.screen_shake,
            rain_density: self.ui_state.settings.rain_density,
        }
    }

    fn save_profile_if_persisting(&mut self) {
        self.world.sync_to_save_profile(&mut self.ui_state.save_profile);
        self.ui_state.has_existing_save = true;
        if self.persist_to_disk {
            if let Err(err) = self.ui_state.save_profile.save() {
                log::warn!("Failed to auto-save profile: {err}");
            }
        }
    }

    fn save_settings_if_persisting(&self) {
        if self.persist_to_disk {
            if let Err(err) = self.ui_state.settings.save() {
                log::warn!("Failed to auto-save settings: {err}");
            }
        }
    }

    /// Processes peripheral inputs, hotkeys, MIDI CCs, and deterministic 120 Hz ticks.
    pub fn step_frame(
        &mut self,
        frame_dt: f64,
        viewport: Vec2,
        egui_wants_pointer: bool,
    ) -> FrameControlFlags {
        let clamped_dt = frame_dt.clamp(0.0, 0.1);
        self.ui_state.anim_time_secs += clamped_dt;
        if clamped_dt > 1e-4 {
            let ms = (clamped_dt * 1000.0) as f32;
            self.ui_state.frame_time_ms = self.ui_state.frame_time_ms * 0.9 + ms * 0.1;
            self.ui_state.fps = 1000.0 / self.ui_state.frame_time_ms.max(0.1);
        }

        self.input.poll_peripherals();

        let text_edit_focused = self.ui_state.text_edit_focused;
        let hotkeys = self.input.take_hotkeys(text_edit_focused);
        let mut clear_egui_focus = false;

        if hotkeys.toggle_fullscreen {
            self.ui_state.settings.fullscreen = !self.ui_state.settings.fullscreen;
            self.save_settings_if_persisting();
        }

        // Toggle Studio Console with [B] ONLY in NeukoellnWgStudio when unpaused
        if hotkeys.toggle_workbench
            && self.ui_state.app_screen == AppScreen::InGame
            && !self.ui_state.settings_open
            && self.world.is_in_studio()
        {
            self.ui_state.workbench_open = !self.ui_state.workbench_open;
            if !self.ui_state.workbench_open {
                self.ui_state.text_edit_focused = false;
                clear_egui_focus = true;
            }
        }

        // [ESC] state machine
        if hotkeys.close_workbench {
            if self.ui_state.settings_open {
                self.ui_state.settings_open = false;
                self.input.clear_edge_triggers();
                self.save_settings_if_persisting();
                clear_egui_focus = true;
            } else {
                match self.ui_state.app_screen {
                    AppScreen::MainMenu => {}
                    AppScreen::InGame => {
                        if self.world.is_in_studio() && self.ui_state.workbench_open {
                            self.ui_state.workbench_open = false;
                            self.ui_state.text_edit_focused = false;
                            clear_egui_focus = true;
                        } else {
                            self.ui_state.app_screen = AppScreen::Paused;
                            self.input.clear_focus_loss();
                            if let Some(audio) = self.audio.as_mut() {
                                let _ = audio.send(DspMessage::SetPauseMuffle(true));
                            }
                        }
                    }
                    AppScreen::Paused => {
                        self.ui_state.app_screen = AppScreen::InGame;
                        self.input.clear_edge_triggers();
                        if let Some(audio) = self.audio.as_mut() {
                            let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        }
                    }
                    AppScreen::StageClear => {
                        self.apply_ui_actions(vec![UiAction::ReturnToStudio]);
                    }
                }
            }
        }

        // P0-2: Audible 120 BPM metronome click while Audio Settings calibrator is open
        if self.ui_state.settings_open && self.ui_state.settings_tab == SettingsTab::Audio {
            let beat = (self.ui_state.anim_time_secs * 2.0).floor() as u64;
            if let Some(prev_b) = self.prev_calibrator_beat {
                if beat > prev_b {
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::TriggerDrum {
                            instrument: DrumInstrument::Rimshot,
                            velocity: 0.45,
                        });
                    }
                }
            }
            self.prev_calibrator_beat = Some(beat);
        } else {
            self.prev_calibrator_beat = None;
        }

        // P0-3: Never accumulate edge triggers during MainMenu, Paused, StageClear, or Settings Modal
        if self.ui_state.app_screen != AppScreen::InGame || self.ui_state.settings_open {
            self.input.clear_edge_triggers();
        }

        if hotkeys.fire_workbench_test
            && self.ui_state.app_screen == AppScreen::InGame
            && self.world.is_in_studio()
            && self.ui_state.workbench_open
        {
            self.trigger_soundcheck_pulse(self.ui_state.selected_slot);
        }

        // Apply incoming MIDI CC knob tweaks onto selected slot ONLY in Studio (Stage Lock-In!)
        let cc_updates = self.input.drain_midi_ccs();
        if !cc_updates.is_empty()
            && self.ui_state.app_screen == AppScreen::InGame
            && self.world.is_in_studio()
        {
            let target_slot = if self.ui_state.workbench_open {
                self.ui_state.selected_slot.min(3)
            } else {
                1
            };
            if let Some(mut patch) = self.world.slot_patch(target_slot).cloned() {
                let mut modified = false;
                for cc_ev in cc_updates {
                    modified |= apply_midi_cc_to_patch(&mut patch, cc_ev.cc, cc_ev.value_norm);
                }
                patch.strip_fx_for_act1();
                if modified && self.world.set_slot_patch(target_slot, patch.clone()) {
                    if let Some(audio) = self.audio.as_mut() {
                        audio.update_patch(target_slot, &patch);
                    }
                }
            }
        }

        self.sim_accum = (self.sim_accum + clamped_dt)
            .min(SIM_DT_F64 * MAX_SUBSTEPS_PER_FRAME as f64);

        let mut substep = 0usize;
        while self.sim_accum >= SIM_DT_F64 && substep < MAX_SUBSTEPS_PER_FRAME {
            self.sim_accum -= SIM_DT_F64;
            if self.ui_state.app_screen == AppScreen::InGame && !self.ui_state.settings_open {
                self.step_one_tick(
                    viewport,
                    egui_wants_pointer,
                    text_edit_focused,
                    substep == 0,
                );
            } else if self.ui_state.app_screen == AppScreen::MainMenu {
                // Keep Aoi's idle hair/jacket gently swaying in the rainy street
                let snap = self.world.snapshot();
                self.aoi_pose = self.aoi_rig.update(
                    AoiAnimState::Idle,
                    AoiExpression::Focused,
                    Vec2::ZERO,
                    Vec2::X,
                    (self.ui_state.anim_time_secs * 2.0).fract() as f32,
                    SIM_DT,
                );
                let _ = snap;
            }
            substep += 1;
        }

        let snap = self.world.snapshot();
        let fx_cfg = self.effects_config();
        self.scene_composer
            .update_effects(&snap, fx_cfg, clamped_dt as f32);

        if let Some(audio) = self.audio.as_mut() {
            self.telemetry = audio.latest_telemetry();
        }
        FrameControlFlags {
            clear_egui_focus,
            quit_requested: self.quit_requested,
        }
    }

    fn step_one_tick(
        &mut self,
        viewport: Vec2,
        egui_wants_pointer: bool,
        egui_wants_keyboard: bool,
        consume_edges: bool,
    ) {
        let pre_snap = self.world.snapshot();
        let iso = camera_for_snapshot(&pre_snap, viewport);
        let mut sim_input = self.input.build_sim_input(&SimInputContext {
            iso: &iso,
            viewport,
            player_pos: pre_snap.player.pos,
            workbench_open: self.ui_state.workbench_open,
            egui_wants_pointer,
            egui_wants_keyboard,
            consume_edges,
        });

        // Interact near Workbench desk in Studio toggles Studio Console
        if sim_input.interact_pressed && pre_snap.zone == Act1ZoneId::NeukoellnWgStudio {
            if let Some(wb_pos) = pre_snap.workbench_pos {
                if pre_snap.player.pos.distance(wb_pos) <= 2.2 {
                    self.ui_state.workbench_open = !self.ui_state.workbench_open;
                    sim_input.workbench_open = self.ui_state.workbench_open;
                }
            }
        }

        // Soundcheck [FIRE SOUNDCHECK (T)] helper inside Studio
        if self.soundcheck_pulse_ticks > 0 {
            let slot = self.soundcheck_pulse_slot.min(3);
            if let Some(dummy) = pre_snap
                .enemies
                .iter()
                .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            {
                sim_input.aim_world = dummy.pos;
            }
            sim_input.slot_held[slot] = true;
            if self.soundcheck_pulse_just_pressed {
                sim_input.slot_just_pressed[slot] = true;
                self.soundcheck_pulse_just_pressed = false;
            }
            self.soundcheck_pulse_ticks -= 1;
        }

        let cmds = self.world.step(&sim_input);
        if let Some(audio) = self.audio.as_mut() {
            dispatch_audio_commands(&cmds, audio);
        }

        let post_snap = self.world.snapshot();

        // P0-1: Always force Studio Console closed whenever outside NeukoellnWgStudio
        if post_snap.zone != Act1ZoneId::NeukoellnWgStudio {
            self.ui_state.workbench_open = false;
            self.ui_state.text_edit_focused = false;
        }

        // Check Stage Clear transition -> Rank Card + auto-save
        if post_snap.stage_clear.is_some() && self.ui_state.app_screen == AppScreen::InGame {
            self.ui_state.app_screen = AppScreen::StageClear;
            self.ui_state.workbench_open = false;
            self.ui_state.text_edit_focused = false;
            self.input.clear_edge_triggers();
            self.save_profile_if_persisting();
            if let Some(summary) = &post_snap.stage_clear {
                if let Some(next) = summary.zone.next_stage() {
                    if next != Act1ZoneId::Act1Victory {
                        self.ui_state.selected_upcoming_stage = next;
                    }
                }
            }
            if let Some(audio) = self.audio.as_mut() {
                let _ = audio.send(DspMessage::Sfx(DspSfx::RankFanfare));
            }
        }

        if post_snap.zone != self.prev_zone {
            let was_combat = self.prev_zone.is_combat_stage();
            if was_combat
                && post_snap.zone == Act1ZoneId::NeukoellnWgStudio
                && post_snap.stage_clear.is_none()
            {
                self.ui_state.show_player_down_banner = true;
                self.save_profile_if_persisting();
            } else if post_snap.zone != Act1ZoneId::NeukoellnWgStudio {
                self.ui_state.show_player_down_banner = false;
            }
            if post_snap.zone == Act1ZoneId::NeukoellnWgStudio {
                self.world
                    .set_studio_audition_stage(self.ui_state.selected_upcoming_stage);
            }
            if let Some(audio) = self.audio.as_mut() {
                sync_rack_to_audio(&self.world, audio);
                sync_settings_to_audio(&self.ui_state.settings, post_snap.zone, audio);
            }
            self.prev_zone = post_snap.zone;
        }

        self.aoi_pose = self.aoi_rig.update(
            post_snap.player.anim_state,
            post_snap.player.expression,
            post_snap.player.vel,
            post_snap.player.aim_dir,
            post_snap.clock.beat_pulse,
            SIM_DT,
        );
    }

    pub fn trigger_soundcheck_pulse(&mut self, slot: usize) {
        self.soundcheck_pulse_slot = slot.min(3);
        self.soundcheck_pulse_ticks = 16;
        self.soundcheck_pulse_just_pressed = true;
    }

    pub fn apply_ui_actions(&mut self, actions: Vec<UiAction>) {
        for action in actions {
            match action {
                UiAction::ContinueCampaign => {
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.settings_open = false;
                    self.ui_state.workbench_open = true;
                    self.ui_state.confirm_new_game = false;
                    self.ui_state.show_player_down_banner = false;
                    self.input.clear_edge_triggers();
                    self.world.apply_save_profile(&self.ui_state.save_profile);
                    self.world.return_to_studio();
                    self.world
                        .set_studio_audition_stage(self.ui_state.selected_upcoming_stage);
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::NewGame => {
                    let fresh = SaveProfile::default();
                    self.ui_state.save_profile = fresh.clone();
                    self.ui_state.has_existing_save = true;
                    self.ui_state.confirm_new_game = false;
                    self.ui_state.selected_upcoming_stage = Act1ZoneId::Stage1SpaetiRain;
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.settings_open = false;
                    self.ui_state.workbench_open = true;
                    self.ui_state.show_player_down_banner = false;
                    self.input.clear_edge_triggers();
                    self.world.apply_save_profile(&fresh);
                    self.world.return_to_studio();
                    self.world
                        .set_studio_audition_stage(self.ui_state.selected_upcoming_stage);
                    self.save_profile_if_persisting();
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::LaunchStage(zone) => {
                    if self.world.enter_stage(zone) {
                        self.ui_state.app_screen = AppScreen::InGame;
                        self.ui_state.workbench_open = false;
                        self.ui_state.settings_open = false;
                        self.ui_state.confirm_new_game = false;
                        self.ui_state.show_player_down_banner = false;
                        self.ui_state.text_edit_focused = false;
                        self.input.clear_edge_triggers();
                        self.save_profile_if_persisting();
                        if let Some(audio) = self.audio.as_mut() {
                            let _ = audio.send(DspMessage::SetPauseMuffle(false));
                            sync_rack_to_audio(&self.world, audio);
                            sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                        }
                        self.prev_zone = self.world.zone();
                    }
                }
                UiAction::ReturnToStudio => {
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.workbench_open = true;
                    self.ui_state.settings_open = false;
                    self.ui_state.text_edit_focused = false;
                    self.input.clear_edge_triggers();
                    self.world.return_to_studio();
                    self.world
                        .set_studio_audition_stage(self.ui_state.selected_upcoming_stage);
                    self.save_profile_if_persisting();
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::ReturnToMainMenu => {
                    self.ui_state.app_screen = AppScreen::MainMenu;
                    self.ui_state.workbench_open = false;
                    self.ui_state.settings_open = false;
                    self.ui_state.confirm_new_game = false;
                    self.ui_state.text_edit_focused = false;
                    self.input.clear_edge_triggers();
                    self.world.sync_to_save_profile(&mut self.ui_state.save_profile);
                    let _ = self.world.enter_stage(Act1ZoneId::Stage1SpaetiRain);
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::ResumeGame => {
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.settings_open = false;
                    self.input.clear_edge_triggers();
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                    }
                }
                UiAction::RestartCurrentStage => {
                    let cur = self.world.zone();
                    if cur.is_combat_stage() {
                        let _ = self.world.enter_stage(cur);
                    } else {
                        self.world.return_to_studio();
                        self.world
                            .set_studio_audition_stage(self.ui_state.selected_upcoming_stage);
                    }
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.settings_open = false;
                    self.input.clear_edge_triggers();
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::ShowAct1Victory => {
                    self.world.enter_victory_epilogue();
                    self.ui_state.app_screen = AppScreen::InGame;
                    self.ui_state.workbench_open = false;
                    self.ui_state.settings_open = false;
                    self.ui_state.text_edit_focused = false;
                    self.input.clear_edge_triggers();
                    self.save_profile_if_persisting();
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetPauseMuffle(false));
                        sync_rack_to_audio(&self.world, audio);
                        sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::QuitApp => {
                    self.save_settings_if_persisting();
                    self.save_profile_if_persisting();
                    self.quit_requested = true;
                }
                UiAction::ToggleStudioConsole => {
                    if self.world.is_in_studio() {
                        self.ui_state.workbench_open = !self.ui_state.workbench_open;
                        if !self.ui_state.workbench_open {
                            self.ui_state.text_edit_focused = false;
                        }
                    }
                }
                UiAction::SelectSlot(slot) => {
                    self.ui_state.selected_slot = slot.min(3);
                    if self.world.is_in_studio() {
                        self.ui_state.workbench_open = true;
                    }
                }
                UiAction::SelectBank(bank) => {
                    self.world.select_bank(bank);
                    if let Some(audio) = self.audio.as_mut() {
                        sync_rack_to_audio(&self.world, audio);
                    }
                }
                UiAction::ApplyPatch(slot, patch) => {
                    if self.world.set_slot_patch(slot, (*patch).clone()) {
                        self.save_profile_if_persisting();
                        if let Some(stripped) = self.world.slot_patch(slot) {
                            if let Some(audio) = self.audio.as_mut() {
                                audio.update_patch(slot, stripped);
                            }
                        }
                    }
                }
                UiAction::SetBeatPattern(pattern) => {
                    if self.world.set_beat_pattern(pattern) {
                        self.save_profile_if_persisting();
                    }
                }
                UiAction::SetStudioPreview(playing, slot) => {
                    let _ = self.world.set_studio_preview(playing, slot);
                }
                UiAction::SetStudioAuditionStage(stage) => {
                    self.ui_state.selected_upcoming_stage = stage;
                    self.world.set_studio_audition_stage(stage);
                    if let Some(audio) = self.audio.as_mut() {
                        sync_rack_to_audio(&self.world, audio);
                    }
                }
                UiAction::FireSoundcheckSlot(slot) => {
                    self.trigger_soundcheck_pulse(slot);
                }
                UiAction::SetSoundcheckMode(mode) => {
                    let _ = self.world.set_soundcheck_mode(mode);
                }
                UiAction::SetPalette(palette) => {
                    if self.world.set_palette(palette) {
                        self.save_profile_if_persisting();
                    }
                }
                UiAction::BuyUpgrade(kind) => {
                    if self.world.purchase_upgrade(kind) {
                        self.save_profile_if_persisting();
                        if let Some(audio) = self.audio.as_mut() {
                            let _ = audio.send(DspMessage::Sfx(DspSfx::UpgradeBuy));
                        }
                    }
                }
                UiAction::ImportBase64(slot, encoded) => {
                    match PatchCartridge::from_base64_string(&encoded) {
                        Ok(mut patch) => {
                            patch.strip_fx_for_act1();
                            let SynthEngine::Subtractive { osc1, osc2, .. } = &patch.engine;
                            let k1 = osc1.waveform.kind();
                            let k2 = osc2.waveform.kind();
                            let unlocked = &self.ui_state.save_profile.unlocked_oscs;
                            if !unlocked.contains(&k1) || !unlocked.contains(&k2) {
                                let locked_name = if !unlocked.contains(&k1) {
                                    k1.name()
                                } else {
                                    k2.name()
                                };
                                self.ui_state.set_status(
                                    format!(
                                        "Cannot import '{}': oscillator '{}' is locked in Act I.",
                                        patch.patch_name, locked_name
                                    ),
                                    false,
                                );
                            } else {
                                let name = patch.patch_name.clone();
                                if self.world.set_slot_patch(slot, patch.clone()) {
                                    self.save_profile_if_persisting();
                                    if let Some(stripped) = self.world.slot_patch(slot) {
                                        if let Some(audio) = self.audio.as_mut() {
                                            audio.update_patch(slot, stripped);
                                        }
                                    }
                                    self.ui_state.set_status(
                                        format!("Imported '{name}' -> Slot {}", slot + 1),
                                        true,
                                    );
                                }
                            }
                        }
                        Err(err) => {
                            self.ui_state.set_status(err, false);
                        }
                    }
                }
                UiAction::ApplySettings(new_settings) => {
                    self.ui_state.settings = new_settings.clone();
                    self.world.apply_settings(&new_settings);
                    if let Some(audio) = self.audio.as_mut() {
                        sync_settings_to_audio(&new_settings, self.world.zone(), audio);
                    }
                    self.save_settings_if_persisting();
                }
                UiAction::SwitchAudioBackend(mode) => {
                    self.ui_state.audio_mode = mode;
                    self.ui_state.settings.low_latency_audio =
                        mode == AudioBackendMode::ExclusiveLowLatency;
                    drop(self.audio.take());
                    let mut new_audio = AudioHandle::start(mode);
                    sync_rack_to_audio(&self.world, &mut new_audio);
                    sync_settings_to_audio(&self.ui_state.settings, self.world.zone(), &mut new_audio);
                    self.audio = Some(new_audio);
                    self.save_settings_if_persisting();
                }
                UiAction::RescanMidi => {
                    self.input.rescan_midi();
                }
                UiAction::CloseSettings => {
                    self.ui_state.settings_open = false;
                    self.input.clear_edge_triggers();
                    self.save_settings_if_persisting();
                }
            }
        }
    }
}

struct WindowGpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    vector_renderer: VectorGpuRenderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    is_fullscreen: bool,
    vsync: bool,
}

impl WindowGpuState {
    fn new(window: Arc<Window>, settings: &GameSettings) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });

        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| format!("request_adapter failed: {e}"))?;

        let features = adapter.features();
        let maybe_features = wgpu::Features::CLEAR_TEXTURE | wgpu::Features::PIPELINE_CACHE;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("kraftwerk_window_device"),
            required_features: features & maybe_features,
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                !f.is_srgb()
                    && matches!(
                        f,
                        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                    )
            })
            .or_else(|| caps.formats.iter().copied().find(|f| !f.is_srgb()))
            .unwrap_or(caps.formats[0]);

        let present_mode = if settings.vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &surface_config);

        let mut vector_renderer = VectorGpuRenderer::new(&device, width, height)
            .map_err(|e| format!("VectorGpuRenderer::new failed: {e}"))?;
        vector_renderer.set_bloom_intensity(settings.bloom_intensity);

        let egui_ctx = egui::Context::default();
        let max_tex_side = device.limits().max_texture_dimension_2d as usize;
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            Some(max_tex_side),
        );
        let egui_renderer = egui_wgpu::Renderer::new(
            &device,
            format,
            egui_wgpu::RendererOptions::default(),
        );

        if settings.fullscreen {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }

        Ok(Self {
            window,
            surface,
            surface_config,
            device,
            queue,
            vector_renderer,
            egui_ctx,
            egui_state,
            egui_renderer,
            is_fullscreen: settings.fullscreen,
            vsync: settings.vsync,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
    }

    fn sync_window_settings(&mut self, settings: &GameSettings) {
        self.vector_renderer
            .set_bloom_intensity(settings.bloom_intensity);
        if self.is_fullscreen != settings.fullscreen {
            self.is_fullscreen = settings.fullscreen;
            if self.is_fullscreen {
                self.window
                    .set_fullscreen(Some(Fullscreen::Borderless(None)));
            } else {
                self.window.set_fullscreen(None);
            }
        }
        if self.vsync != settings.vsync {
            self.vsync = settings.vsync;
            self.surface_config.present_mode = if settings.vsync {
                wgpu::PresentMode::AutoVsync
            } else {
                wgpu::PresentMode::AutoNoVsync
            };
            self.surface.configure(&self.device, &self.surface_config);
        }
    }
}

/// `winit 0.30.13` `ApplicationHandler` driving the live playable KRAFTWERK Act I window.
pub struct KraftwerkApp {
    session: KraftwerkSession,
    gpu: Option<WindowGpuState>,
    last_frame_time: Instant,
    init_error: Option<String>,
}

impl KraftwerkApp {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            session: KraftwerkSession::new()?,
            gpu: None,
            last_frame_time: Instant::now(),
            init_error: None,
        })
    }

    pub fn run(mut self) -> Result<(), String> {
        let event_loop = EventLoop::new().map_err(|e| format!("EventLoop::new failed: {e}"))?;
        event_loop.set_control_flow(ControlFlow::Poll);
        event_loop
            .run_app(&mut self)
            .map_err(|e| format!("run_app failed: {e}"))?;
        if let Some(err) = self.init_error {
            return Err(err);
        }
        Ok(())
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let frame_dt = now.duration_since(self.last_frame_time).as_secs_f64();
        self.last_frame_time = now;

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };

        let width = gpu.surface_config.width.max(1);
        let height = gpu.surface_config.height.max(1);
        let viewport = Vec2::new(width as f32, height as f32);

        let egui_wants_pointer = gpu.egui_ctx.egui_wants_pointer_input();

        let ctrl_flags = self
            .session
            .step_frame(frame_dt, viewport, egui_wants_pointer);
        if ctrl_flags.quit_requested {
            event_loop.exit();
            return;
        }
        if ctrl_flags.clear_egui_focus {
            gpu.egui_ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        gpu.sync_window_settings(&self.session.ui_state.settings);

        let frame_tex = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => (frame, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                return;
            }
        };
        let (surface_tex, needs_reconfigure) = frame_tex;
        let frame_view = surface_tex
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // 1. Compose & render 2:1 isometric vector scene + half-res bloom
        let snapshot = self.session.world.snapshot();
        let iso = camera_for_snapshot(&snapshot, viewport);
        let (base_scene, emissive_scene) = self.session.scene_composer.compose_with_camera(
            &snapshot,
            &self.session.aoi_pose,
            &self.session.telemetry,
            viewport,
            iso,
            &self.session.svg_library,
        );

        if let Err(err) = gpu.vector_renderer.render_to_view(
            &gpu.device,
            &gpu.queue,
            &frame_view,
            gpu.surface_config.format,
            width,
            height,
            base_scene,
            emissive_scene,
        ) {
            log::error!("vector_renderer.render_to_view error: {err}");
        }

        // 2. Run egui Game Shell / Studio Console / HUD pass
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let active_slots = self.session.active_slots();
        let midi_name = self.session.input.midi.connected_port_name();
        let backend_name = self
            .session
            .audio
            .as_ref()
            .map(|a| a.backend_name.as_str())
            .unwrap_or("Headless");
        let ui_data = UiFrameData {
            snapshot: &snapshot,
            telemetry: &self.session.telemetry,
            active_slots: &active_slots,
            midi_port_name: midi_name,
            audio_backend_name: backend_name,
        };

        let mut ui_actions = Vec::new();
        let mut full_output = gpu.egui_ctx.run_pass(raw_input, |ctx| {
            ui_actions = build_ui(ctx, &mut self.session.ui_state, &ui_data);
        });

        gpu.egui_state
            .handle_platform_output(&gpu.window, std::mem::take(&mut full_output.platform_output));

        for (id, deltas) in &full_output.textures_delta.set {
            for delta in deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }

        let tris = gpu
            .egui_ctx
            .tessellate(std::mem::take(&mut full_output.shapes), full_output.pixels_per_point);
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: full_output.pixels_per_point,
        };

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kraftwerk_egui_overlay_encoder"),
            });
        let extra_cmds = gpu.egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &tris,
            &screen_descriptor,
        );
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kraftwerk_egui_overlay_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            gpu.egui_renderer.render(&mut pass, &tris, &screen_descriptor);
        }
        gpu.queue
            .submit(extra_cmds.into_iter().chain(std::iter::once(encoder.finish())));

        for id in &full_output.textures_delta.free {
            gpu.egui_renderer.free_texture(id);
        }
        full_output.textures_delta.clear();

        gpu.queue.present(surface_tex);
        if needs_reconfigure {
            gpu.surface.configure(&gpu.device, &gpu.surface_config);
        }

        if !ui_actions.is_empty() {
            self.session.apply_ui_actions(ui_actions);
            if self.session.quit_requested {
                event_loop.exit();
            }
        }
    }
}

impl ApplicationHandler for KraftwerkApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("KRAFTWERK — Act I: Neukölln Signal")
            .with_inner_size(LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT));

        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                match WindowGpuState::new(win, &self.session.ui_state.settings) {
                    Ok(gpu) => {
                        self.gpu = Some(gpu);
                        self.last_frame_time = Instant::now();
                    }
                    Err(err) => {
                        self.init_error = Some(err);
                        event_loop.exit();
                    }
                }
            }
            Err(err) => {
                self.init_error = Some(format!("create_window failed: {err}"));
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let Some(gpu) = self.gpu.as_mut() {
            // Never pass Tab into egui unless the Base64 text field is actively focused.
            let is_tab = matches!(
                &event,
                WindowEvent::KeyboardInput { event: key_ev, .. }
                    if matches!(key_ev.physical_key, PhysicalKey::Code(KeyCode::Tab))
            );
            let allow_egui = !is_tab
                || (self.session.ui_state.workbench_open && self.session.ui_state.text_edit_focused);
            let egui_resp = if allow_egui {
                gpu.egui_state.on_window_event(&gpu.window, &event)
            } else {
                egui_winit::EventResponse {
                    consumed: false,
                    repaint: false,
                }
            };
            if egui_resp.repaint {
                gpu.window.request_redraw();
            }

            match &event {
                WindowEvent::CursorMoved { position, .. } => {
                    self.session
                        .input
                        .handle_mouse_move(Vec2::new(position.x as f32, position.y as f32));
                }
                WindowEvent::KeyboardInput { event: key_ev, .. } => {
                    let is_escape_or_f11 = matches!(
                        key_ev.physical_key,
                        PhysicalKey::Code(KeyCode::Escape | KeyCode::F11)
                    );
                    if key_ev.state == ElementState::Released
                        || is_escape_or_f11
                        || !egui_resp.consumed
                    {
                        self.session.input.handle_key_event(
                            key_ev.physical_key,
                            key_ev.state,
                            key_ev.repeat,
                        );
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if *state == ElementState::Released || !egui_resp.consumed {
                        self.session.input.handle_mouse_button(*button, *state);
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    if !egui_resp.consumed {
                        self.session.input.handle_mouse_wheel(*delta);
                    }
                }
                WindowEvent::Focused(false) => {
                    self.session.input.clear_focus_loss();
                }
                WindowEvent::Resized(new_size) => {
                    gpu.resize(new_size.width, new_size.height);
                }
                WindowEvent::CloseRequested => {
                    self.session.save_settings_if_persisting();
                    self.session.save_profile_if_persisting();
                    event_loop.exit();
                }
                WindowEvent::RedrawRequested => {
                    self.render_frame(event_loop);
                }
                _ => {}
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.window.request_redraw();
        }
    }
}

struct HeadlessRenderCtx {
    gpu: HeadlessGpu,
    vector_renderer: VectorGpuRenderer,
    offscreen_tex: wgpu::Texture,
    offscreen_view: wgpu::TextureView,
    egui_ctx: egui::Context,
    egui_renderer: egui_wgpu::Renderer,
    dsp: SynthEngineCore,
    dsp_tx: rtrb::Producer<DspMessage>,
    dsp_rx: rtrb::Consumer<DspMessage>,
    telem_in: triple_buffer::Input<AudioTelemetry>,
    telem_out: triple_buffer::Output<AudioTelemetry>,
    dsp_scratch: Vec<f32>,
}

impl HeadlessRenderCtx {
    fn new() -> Result<Self, String> {
        let gpu = HeadlessGpu::new().map_err(|e| format!("HeadlessGpu::new failed: {e}"))?;
        let vector_renderer = VectorGpuRenderer::new(&gpu.device, DEFAULT_WIDTH, DEFAULT_HEIGHT)
            .map_err(|e| format!("VectorGpuRenderer::new failed: {e}"))?;
        let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;
        let offscreen_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kraftwerk_headless_offscreen"),
            size: wgpu::Extent3d {
                width: DEFAULT_WIDTH,
                height: DEFAULT_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let offscreen_view = offscreen_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let egui_ctx = egui::Context::default();
        let egui_renderer = egui_wgpu::Renderer::new(
            &gpu.device,
            offscreen_format,
            egui_wgpu::RendererOptions::PREDICTABLE,
        );

        let dsp = SynthEngineCore::new(48_000.0);
        let (dsp_tx, dsp_rx) = rtrb::RingBuffer::<DspMessage>::new(1024);
        let (telem_in, telem_out) = triple_buffer::triple_buffer(&AudioTelemetry::default());

        Ok(Self {
            gpu,
            vector_renderer,
            offscreen_tex,
            offscreen_view,
            egui_ctx,
            egui_renderer,
            dsp,
            dsp_tx,
            dsp_rx,
            telem_in,
            telem_out,
            dsp_scratch: vec![0.0_f32; 400 * 2],
        })
    }

    fn sync_session_to_dsp(&mut self, session: &KraftwerkSession) {
        for slot in 0..4 {
            if let Some(patch) = session.world.slot_patch(slot) {
                let _ = self.dsp_tx.push(DspMessage::UpdateSlotParams {
                    slot: slot as u8,
                    params: synth_dsp::SlotSynthParams::from_patch(patch),
                });
            }
        }
        let prof = session.world.zone().audio_profile();
        let _ = self.dsp_tx.push(DspMessage::SetZoneMusic {
            bpm: prof.bpm,
            root_midi: prof.root_midi,
            scale: prof.scale,
            intensity: crate::audio_bridge::zone_music_intensity(session.world.zone()),
            half_time: session.world.clock().is_half_time(),
        });
    }

    fn step_sim(&mut self, session: &mut KraftwerkSession, input: &SimInput) {
        let cmds = session.world.step(input);
        if let Some(audio) = session.audio.as_mut() {
            dispatch_audio_commands(&cmds, audio);
        }
        for cmd in &cmds {
            if let Some(msg) = command_to_dsp_message(cmd) {
                let _ = self.dsp_tx.push(msg);
            }
        }
        self.dsp.process_block(
            &mut self.dsp_scratch,
            2,
            &mut self.dsp_rx,
            &mut self.telem_in,
        );
        let snap = session.world.snapshot();
        session.scene_composer.update_effects(
            &snap,
            session.effects_config(),
            SIM_DT,
        );
        session.aoi_pose = session.aoi_rig.update(
            snap.player.anim_state,
            snap.player.expression,
            snap.player.vel,
            snap.player.aim_dir,
            snap.clock.beat_pulse,
            SIM_DT,
        );
        session.telemetry = *self.telem_out.read();
    }

    fn render_and_save(
        &mut self,
        session: &mut KraftwerkSession,
        out_path: &Path,
    ) -> Result<(), String> {
        let snapshot = session.world.snapshot();
        let telemetry = *self.telem_out.read();
        session.telemetry = telemetry;
        let viewport = Vec2::new(DEFAULT_WIDTH as f32, DEFAULT_HEIGHT as f32);
        let iso = camera_for_snapshot(&snapshot, viewport);

        self.vector_renderer
            .set_bloom_intensity(session.ui_state.settings.bloom_intensity);
        let (base_scene, emissive_scene) = session.scene_composer.compose_with_camera(
            &snapshot,
            &session.aoi_pose,
            &telemetry,
            viewport,
            iso,
            &session.svg_library,
        );

        let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;
        self.vector_renderer
            .render_to_view(
                &self.gpu.device,
                &self.gpu.queue,
                &self.offscreen_view,
                offscreen_format,
                DEFAULT_WIDTH,
                DEFAULT_HEIGHT,
                base_scene,
                emissive_scene,
            )
            .map_err(|e| format!("render_to_view failed: {e}"))?;

        let active_slots = session.active_slots();
        let midi_name = session.input.midi.connected_port_name();
        let backend_name = session
            .audio
            .as_ref()
            .map(|a| a.backend_name.as_str())
            .unwrap_or("Headless");
        let ui_data = UiFrameData {
            snapshot: &snapshot,
            telemetry: &telemetry,
            active_slots: &active_slots,
            midi_port_name: midi_name,
            audio_backend_name: backend_name,
        };

        let mut full_output = None;
        for pass_idx in 0..2 {
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(DEFAULT_WIDTH as f32, DEFAULT_HEIGHT as f32),
                )),
                time: Some(session.ui_state.anim_time_secs + pass_idx as f64 * 0.016),
                ..Default::default()
            };
            let mut out = self.egui_ctx.run_pass(raw_input, |ctx| {
                let _ = build_ui(ctx, &mut session.ui_state, &ui_data);
            });
            for (id, deltas) in &out.textures_delta.set {
                for delta in deltas {
                    self.egui_renderer
                        .update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
                }
            }
            for id in &out.textures_delta.free {
                self.egui_renderer.free_texture(id);
            }
            out.textures_delta.clear();
            if pass_idx == 1 {
                full_output = Some(out);
            }
        }

        let mut full_output = full_output.expect("egui pass ran");
        let tris = self.egui_ctx.tessellate(
            std::mem::take(&mut full_output.shapes),
            full_output.pixels_per_point,
        );
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [DEFAULT_WIDTH, DEFAULT_HEIGHT],
            pixels_per_point: full_output.pixels_per_point,
        };

        let mut encoder =
            self.gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("kraftwerk_headless_egui_encoder"),
                });
        let extra_cmds = self.egui_renderer.update_buffers(
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            &tris,
            &screen_desc,
        );
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kraftwerk_headless_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.offscreen_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            self.egui_renderer.render(&mut pass, &tris, &screen_desc);
        }
        self.gpu
            .queue
            .submit(extra_cmds.into_iter().chain(std::iter::once(encoder.finish())));

        save_texture_to_png(
            &self.gpu.device,
            &self.gpu.queue,
            &self.offscreen_tex,
            DEFAULT_WIDTH,
            DEFAULT_HEIGHT,
            out_path,
        )
    }
}

fn smart_bot_input(snap: &RenderSnapshot, tick: u32) -> SimInput {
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

    if let Some(t) = target {
        aim_world = t.pos;
        let to_t = t.pos - snap.player.pos;
        let dist = to_t.length();
        let dir = to_t.normalize_or_zero();
        let tang = Vec2::new(-dir.y, dir.x) * if (tick / 45).is_multiple_of(2) { 0.45 } else { -0.45 };
        if dist > 2.9 {
            move_vec = (dir + tang * 0.5).normalize_or_zero();
        } else if dist < 1.6 {
            move_vec = (-dir + tang).normalize_or_zero();
        } else {
            move_vec = tang;
        }

        if let Some(surge) = snap.rail_surge {
            if (surge.active || surge.telegraphing)
                && snap.player.pos.y >= surge.y_min - 0.6
                && snap.player.pos.y <= surge.y_max + 0.6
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
            if dist < 3.2 && tick.is_multiple_of(28) {
                fire_sub = true;
            }
        }
    }

    SimInput {
        move_vec,
        aim_world,
        slot_held: [fire_sub, fire_lead, tick.is_multiple_of(200), false],
        slot_just_pressed: [
            fire_sub && tick.is_multiple_of(24),
            fire_lead && tick.is_multiple_of(14),
            tick.is_multiple_of(200),
            tick.is_multiple_of(65),
        ],
        dash_pressed: tick.is_multiple_of(80),
        drop_overload_pressed: snap.player.crowd_resonance >= 100.0,
        ..Default::default()
    }
}

/// Runs the automated 10-screenshot Act I end-to-end playtest session (`--playtest-session <dir>`).
pub fn run_playtest_session(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed to create playtest output dir: {e}"))?;

    let mut session = KraftwerkSession::new_ephemeral()?;
    let mut ctx = HeadlessRenderCtx::new()?;
    ctx.sync_session_to_dsp(&session);

    // Activate ambient rain + drive rain/puddle ripples for Main Menu
    let _ = ctx.dsp_tx.push(DspMessage::SetAmbience {
        active: true,
        rain_level: 0.75,
    });
    for _ in 0..45 {
        ctx.dsp.process_block(
            &mut ctx.dsp_scratch,
            2,
            &mut ctx.dsp_rx,
            &mut ctx.telem_in,
        );
        let snap = session.world.snapshot();
        session
            .scene_composer
            .update_effects(&snap, session.effects_config(), SIM_DT);
        session.ui_state.anim_time_secs += SIM_DT_F64;
    }

    // 01_main_menu.png
    session.ui_state.app_screen = AppScreen::MainMenu;
    session.ui_state.has_existing_save = true;
    ctx.render_and_save(&mut session, &out_dir.join("01_main_menu.png"))?;

    // 02_settings_modal.png
    session.ui_state.settings_open = true;
    session.ui_state.settings_tab = SettingsTab::Audio;
    session.ui_state.last_tap_offset_ms = Some(-4.5);
    ctx.render_and_save(&mut session, &out_dir.join("02_settings_modal.png"))?;
    session.ui_state.settings_open = false;

    // 03_studio_drum_machine.png
    session.apply_ui_actions(vec![UiAction::ContinueCampaign]);
    session.ui_state.studio_tab = StudioTab::DrumMachine;
    session.ui_state.workbench_open = true;
    let _ = session.world.set_studio_preview(true, 1);
    for _ in 0..36 {
        ctx.step_sim(
            &mut session,
            &SimInput {
                workbench_open: true,
                ..Default::default()
            },
        );
    }
    ctx.render_and_save(&mut session, &out_dir.join("03_studio_drum_machine.png"))?;

    // 04_studio_synths_piano_roll.png
    session.ui_state.studio_tab = StudioTab::SynthAndRoll;
    session.ui_state.selected_slot = 1;
    for t in 0..30 {
        let snap = session.world.snapshot();
        let dummy_pos = snap
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .map(|e| e.pos)
            .unwrap_or(Vec2::new(3.0, 0.0));
        ctx.step_sim(
            &mut session,
            &SimInput {
                aim_world: dummy_pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t % 12 == 0, false, false],
                workbench_open: true,
                ..Default::default()
            },
        );
    }
    ctx.render_and_save(&mut session, &out_dir.join("04_studio_synths_piano_roll.png"))?;
    let _ = session.world.set_studio_preview(false, 1);

    // 05_stage1_spaeti_combat.png
    session.apply_ui_actions(vec![UiAction::LaunchStage(Act1ZoneId::Stage1SpaetiRain)]);
    ctx.sync_session_to_dsp(&session);
    for t in 0..160u32 {
        let snap = session.world.snapshot();
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut session, &input);
        let cur = session.world.snapshot();
        if t >= 40 && !cur.attacks.is_empty() && !cur.enemies.is_empty() {
            break;
        }
    }
    ctx.render_and_save(&mut session, &out_dir.join("05_stage1_spaeti_combat.png"))?;

    // Unlock all 8 stages on the ephemeral profile so we can showcase Stage 4, 5, 8 cleanly
    let mut full_unlock_profile = SaveProfile {
        highest_unlocked_stage: 8,
        signal_shards: 450,
        ..Default::default()
    };
    full_unlock_profile.upgrades.preamp_hp_lv = 2;
    full_unlock_profile.upgrades.heatsink_lv = 2;
    session.world.apply_save_profile(&full_unlock_profile);
    session.world.sync_to_save_profile(&mut session.ui_state.save_profile);

    // 06_stage4_midboss.png
    assert!(session.world.enter_stage(Act1ZoneId::Stage4BoilerMidBoss));
    session.ui_state.app_screen = AppScreen::InGame;
    ctx.sync_session_to_dsp(&session);
    for t in 0..240u32 {
        let snap = session.world.snapshot();
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut session, &input);
        let cur = session.world.snapshot();
        if t >= 90 && (!cur.hazards.is_empty() || !cur.attacks.is_empty()) {
            break;
        }
    }
    ctx.render_and_save(&mut session, &out_dir.join("06_stage4_midboss.png"))?;

    // 07_stage5_ubahn_tunnel.png (step past tick 360 so Third-Rail Surge is visibly active!)
    assert!(session.world.enter_stage(Act1ZoneId::Stage5UBahnTunnel));
    session.ui_state.app_screen = AppScreen::InGame;
    ctx.sync_session_to_dsp(&session);
    for t in 0..385u32 {
        let snap = session.world.snapshot();
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut session, &input);
        let cur = session.world.snapshot();
        if cur.rail_surge.is_some_and(|r| r.active) && !cur.attacks.is_empty() {
            break;
        }
    }
    ctx.render_and_save(&mut session, &out_dir.join("07_stage5_ubahn_tunnel.png"))?;

    // 08_stage8_eviction_boss.png
    assert!(session.world.enter_stage(Act1ZoneId::Stage8SubstationBoss));
    session.ui_state.app_screen = AppScreen::InGame;
    ctx.sync_session_to_dsp(&session);
    for t in 0..160u32 {
        let snap = session.world.snapshot();
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut session, &input);
        let cur = session.world.snapshot();
        if t >= 45 && !cur.attacks.is_empty() {
            break;
        }
    }
    ctx.render_and_save(&mut session, &out_dir.join("08_stage8_eviction_boss.png"))?;

    // 09_pause_menu.png
    session.ui_state.app_screen = AppScreen::Paused;
    ctx.render_and_save(&mut session, &out_dir.join("09_pause_menu.png"))?;

    // 10_stage_rank_card.png — Freshly clear Stage 1 for authentic S-Rank + Osc/Drum unlocks!
    let mut starter_session = KraftwerkSession::new_ephemeral()?;
    // Tune SubBass attack slightly so Gate/Shields crack swiftly
    let mut sub_p = starter_session.world.slot_patch(0).unwrap().clone();
    let SynthEngine::Subtractive { envelope, .. } = &mut sub_p.engine;
    envelope.attack_ms = 60.0;
    starter_session.world.set_slot_patch(0, sub_p);
    starter_session.apply_ui_actions(vec![UiAction::LaunchStage(Act1ZoneId::Stage1SpaetiRain)]);
    ctx.sync_session_to_dsp(&starter_session);
    for t in 0..6000u32 {
        let snap = starter_session.world.snapshot();
        if snap.stage_clear.is_some() {
            break;
        }
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut starter_session, &input);
    }
    if starter_session.world.snapshot().stage_clear.is_none() {
        return Err("Stage 1 did not clear within 6000 ticks during playtest session".to_string());
    }
    starter_session.ui_state.app_screen = AppScreen::StageClear;
    starter_session
        .world
        .sync_to_save_profile(&mut starter_session.ui_state.save_profile);
    ctx.render_and_save(&mut starter_session, &out_dir.join("10_stage_rank_card.png"))?;

    println!(
        "KRAFTWERK playtest-session PASSED | GPU: {} | Generated 10 PNGs in {}",
        ctx.gpu.adapter_name,
        out_dir.display()
    );
    Ok(())
}

/// Runs the quick automated headless Act I smoke test and writes a 1280×720 PNG to `out_path`.
pub fn run_smoke_test(out_path: &Path) -> Result<(), String> {
    let mut session = KraftwerkSession::new_ephemeral()?;
    let mut ctx = HeadlessRenderCtx::new()?;
    ctx.sync_session_to_dsp(&session);

    session.apply_ui_actions(vec![UiAction::ContinueCampaign]);
    if session.world.zone() != Act1ZoneId::NeukoellnWgStudio {
        return Err(format!(
            "Expected NeukoellnWgStudio after ContinueCampaign, got {:?}",
            session.world.zone()
        ));
    }

    session.ui_state.workbench_open = true;
    for t in 0..90 {
        let snap = session.world.snapshot();
        let dummy_pos = snap
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .map(|e| e.pos)
            .ok_or("Missing SoundcheckDummy in NeukoellnWgStudio")?;
        ctx.step_sim(
            &mut session,
            &SimInput {
                aim_world: dummy_pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t % 16 == 0, false, false],
                workbench_open: true,
                ..Default::default()
            },
        );
    }
    let sc_hits = session.world.snapshot().soundcheck.total_hits;
    if sc_hits == 0 {
        return Err("Soundcheck Dummy recorded 0 hits during Studio test".to_string());
    }

    session.apply_ui_actions(vec![UiAction::LaunchStage(Act1ZoneId::Stage1SpaetiRain)]);
    ctx.sync_session_to_dsp(&session);
    let mut captured_combat_vfx = false;
    for t in 0..320 {
        let snap = session.world.snapshot();
        let input = smart_bot_input(&snap, t);
        ctx.step_sim(&mut session, &input);
        let cur = session.world.snapshot();
        if t >= 45
            && (!cur.attacks.is_empty() || !cur.slide_ribbons.is_empty())
            && !cur.enemies.is_empty()
        {
            captured_combat_vfx = true;
            break;
        }
    }

    ctx.render_and_save(&mut session, out_path)?;
    println!(
        "KRAFTWERK smoke-test PASSED | GPU: {} | Zone: {:?} | SoundcheckHits: {} | CombatVfxActive: {} | Out: {}",
        ctx.gpu.adapter_name,
        session.world.zone(),
        sc_hits,
        captured_combat_vfx,
        out_path.display()
    );
    Ok(())
}

fn save_texture_to_png(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    width: u32,
    height: u32,
    out_path: &Path,
) -> Result<(), String> {
    let bytes_per_pixel = 4u32;
    let unpadded_bpr = width * bytes_per_pixel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let buffer_size = (padded_bpr as u64) * (height as u64);

    let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("kraftwerk_smoke_readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("kraftwerk_smoke_copy"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback_buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = readback_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .map_err(|e| format!("Buffer map recv failed: {e}"))?
        .map_err(|e| format!("Buffer map failed: {e:?}"))?;

    let mapped = slice
        .get_mapped_range()
        .map_err(|e| format!("get_mapped_range failed: {e:?}"))?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded_bpr) as usize;
        let end = start + (unpadded_bpr as usize);
        pixels.extend_from_slice(&mapped[start..end]);
    }
    drop(mapped);
    readback_buf.unmap();

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let file = File::create(out_path).map_err(|e| format!("File::create failed: {e}"))?;
    let bw = BufWriter::new(file);
    let mut encoder = png::Encoder::new(bw, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("PNG write_header failed: {e}"))?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| format!("PNG write_image_data failed: {e}"))?;

    Ok(())
}
