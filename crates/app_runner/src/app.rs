//! Interactive `winit 0.30.13` + `wgpu 30.0` + `vello` + `egui 0.38` application runner
//! and headless Act I end-to-end verification (`--smoke-test`).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anim_rig::{AoiRigPose, AoiRigState};
use engine_core::{GameWorld, RenderSnapshot, SimInput, SIM_DT, SIM_DT_F64};
use game_data::{Act1ZoneId, EnemyKind, GroovePreset, MacroControls, PatchCartridge};
use glam::Vec2;
use synth_dsp::telemetry::AudioTelemetry;
use synth_dsp::{AudioBackendMode, AudioHandle, DspMessage, SynthEngineCore};
use vector_render::{
    HeadlessGpu, Isometric2To1, SceneComposer, SvgLibrary, VectorGpuRenderer,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio_bridge::{command_to_dsp_message, dispatch_audio_commands, sync_rack_to_audio};
use crate::input::{apply_midi_cc_to_patch, InputManager, SimInputContext};
use crate::ui::{build_ui, UiAction, UiFrameData, UiState};

const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 720;
const MAX_SUBSTEPS_PER_FRAME: usize = 8;

/// Computes the exact 2:1 isometric camera matching [`SceneComposer::compose`].
#[inline]
pub fn camera_for_snapshot(snapshot: &RenderSnapshot, viewport: Vec2) -> Isometric2To1 {
    let cam_world = match snapshot.zone {
        Act1ZoneId::NeukoellnWgHub | Act1ZoneId::TitleIntro | Act1ZoneId::Act1Victory => {
            snapshot.player.pos * 0.25
        }
        _ => snapshot.player.pos * 0.45,
    };
    Isometric2To1::for_viewport(cam_world, viewport)
}

/// Per-frame non-simulation control flags returned by [`KraftwerkSession::step_frame`].
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameControlFlags {
    pub toggle_fullscreen: bool,
    pub clear_egui_focus: bool,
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
    prev_zone: Act1ZoneId,
    soundcheck_pulse_ticks: u16,
    soundcheck_pulse_slot: usize,
    soundcheck_pulse_just_pressed: bool,
}

impl KraftwerkSession {
    pub fn new() -> Result<Self, String> {
        let world = GameWorld::new();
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

        let mut audio = AudioHandle::start(AudioBackendMode::SharedDefault);
        let ui_state = UiState::new();
        sync_rack_to_audio(&world, &mut audio);
        let _ = audio.send(DspMessage::SetMasterVolume(ui_state.master_volume));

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
            prev_zone,
            soundcheck_pulse_ticks: 0,
            soundcheck_pulse_slot: 1,
            soundcheck_pulse_just_pressed: false,
        })
    }

    pub fn audio_backend_name(&self) -> &str {
        self.audio
            .as_ref()
            .map(|a| a.backend_name.as_str())
            .unwrap_or("Headless")
    }

    pub fn active_slots(&self) -> [PatchCartridge; 4] {
        std::array::from_fn(|i| {
            self.world
                .slot_patch(i)
                .cloned()
                .unwrap_or_else(|| PatchCartridge::starter_cartridges().remove(i))
        })
    }

    /// Processes peripheral inputs, hotkeys, MIDI CCs, and deterministic 120 Hz ticks.
    pub fn step_frame(
        &mut self,
        frame_dt: f64,
        viewport: Vec2,
        egui_wants_pointer: bool,
    ) -> FrameControlFlags {
        self.input.poll_peripherals();

        let text_edit_focused = self.ui_state.text_edit_focused;
        let hotkeys = self.input.take_hotkeys(text_edit_focused);
        let mut clear_egui_focus = false;

        if hotkeys.toggle_workbench
            && !matches!(
                self.world.zone(),
                Act1ZoneId::TitleIntro | Act1ZoneId::Act1Victory
            )
        {
            self.ui_state.workbench_open = !self.ui_state.workbench_open;
            if !self.ui_state.workbench_open {
                self.ui_state.text_edit_focused = false;
                clear_egui_focus = true;
            }
        }
        if hotkeys.close_workbench && self.ui_state.workbench_open {
            self.ui_state.workbench_open = false;
            self.ui_state.text_edit_focused = false;
            clear_egui_focus = true;
        }
        if hotkeys.fire_workbench_test && self.ui_state.workbench_open {
            self.trigger_soundcheck_pulse(self.ui_state.selected_slot);
        }

        // Apply incoming MIDI CC knob tweaks onto the selected Workbench slot (or LeadArp)
        let cc_updates = self.input.drain_midi_ccs();
        if !cc_updates.is_empty() {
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
                if modified {
                    self.world.set_slot_patch(target_slot, patch.clone());
                    if let Some(audio) = self.audio.as_mut() {
                        audio.update_patch(target_slot, &patch);
                    }
                }
            }
        }

        self.sim_accum = (self.sim_accum + frame_dt.clamp(0.0, 0.1))
            .min(SIM_DT_F64 * MAX_SUBSTEPS_PER_FRAME as f64);

        let mut substep = 0usize;
        while self.sim_accum >= SIM_DT_F64 && substep < MAX_SUBSTEPS_PER_FRAME {
            self.sim_accum -= SIM_DT_F64;
            self.step_one_tick(
                viewport,
                egui_wants_pointer,
                text_edit_focused,
                substep == 0,
            );
            substep += 1;
        }

        if let Some(audio) = self.audio.as_mut() {
            self.telemetry = audio.latest_telemetry();
        }
        FrameControlFlags {
            toggle_fullscreen: hotkeys.toggle_fullscreen,
            clear_egui_focus,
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

        // Interact near Workbench desk in Hub toggles Split-Screen Synth Workbench
        if sim_input.interact_pressed && pre_snap.zone == Act1ZoneId::NeukoellnWgHub {
            if let Some(wb_pos) = pre_snap.workbench_pos {
                if pre_snap.player.pos.distance(wb_pos) <= 2.2 {
                    self.ui_state.workbench_open = !self.ui_state.workbench_open;
                    sim_input.workbench_open = self.ui_state.workbench_open;
                }
            }
        }

        // Soundcheck [FIRE TEST PULSE] helper inside Workbench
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
        if post_snap.zone != self.prev_zone {
            let was_combat = matches!(
                self.prev_zone,
                Act1ZoneId::SpaetiAlleyRun1
                    | Act1ZoneId::TransformerYardRun2
                    | Act1ZoneId::EvictionTransformerBoss
            );
            if was_combat && post_snap.zone == Act1ZoneId::NeukoellnWgHub {
                self.ui_state.show_player_down_banner = true;
            } else if post_snap.zone != Act1ZoneId::NeukoellnWgHub {
                self.ui_state.show_player_down_banner = false;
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
                UiAction::StartGame => {
                    let cmds = self.world.step(&SimInput {
                        interact_pressed: true,
                        ..Default::default()
                    });
                    if let Some(audio) = self.audio.as_mut() {
                        dispatch_audio_commands(&cmds, audio);
                        sync_rack_to_audio(&self.world, audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::ToggleWorkbench => {
                    self.ui_state.workbench_open = !self.ui_state.workbench_open;
                    if !self.ui_state.workbench_open {
                        self.ui_state.text_edit_focused = false;
                    }
                }
                UiAction::SelectSlot(slot) => {
                    self.ui_state.selected_slot = slot.min(3);
                    self.ui_state.workbench_open = true;
                }
                UiAction::SelectBank(bank) => {
                    self.world.select_bank(bank);
                    if let Some(audio) = self.audio.as_mut() {
                        sync_rack_to_audio(&self.world, audio);
                    }
                }
                UiAction::ApplyMacro(slot, macros) => {
                    self.world.apply_macro_controls(slot, macros);
                    if let Some(patch) = self.world.slot_patch(slot) {
                        if let Some(audio) = self.audio.as_mut() {
                            audio.update_patch(slot, patch);
                        }
                    }
                }
                UiAction::ApplyPatch(slot, patch) => {
                    self.world.set_slot_patch(slot, (*patch).clone());
                    if let Some(audio) = self.audio.as_mut() {
                        audio.update_patch(slot, &patch);
                    }
                }
                UiAction::EquipInventoryPatch(slot, inv_idx) => {
                    if let Some(patch) = self.world.inventory().get(inv_idx).cloned() {
                        self.world.set_slot_patch(slot, patch.clone());
                        if let Some(audio) = self.audio.as_mut() {
                            audio.update_patch(slot, &patch);
                        }
                        self.ui_state.set_status(
                            format!("Equipped '{}' -> Slot {}", patch.patch_name, slot + 1),
                            true,
                        );
                    }
                }
                UiAction::FireSoundcheckSlot(slot) => {
                    self.trigger_soundcheck_pulse(slot);
                }
                UiAction::ImportBase64(slot, encoded) => {
                    match PatchCartridge::from_base64_string(&encoded) {
                        Ok(patch) => {
                            let name = patch.patch_name.clone();
                            self.world.set_slot_patch(slot, patch.clone());
                            if let Some(audio) = self.audio.as_mut() {
                                audio.update_patch(slot, &patch);
                            }
                            self.ui_state
                                .set_status(format!("Imported '{name}' -> Slot {}", slot + 1), true);
                        }
                        Err(err) => {
                            self.ui_state.set_status(err, false);
                        }
                    }
                }
                UiAction::SwitchAudioBackend(mode) => {
                    self.ui_state.audio_mode = mode;
                    // Drop the previous cpal stream before opening a new Exclusive/Shared stream.
                    drop(self.audio.take());
                    let mut new_audio = AudioHandle::start(mode);
                    sync_rack_to_audio(&self.world, &mut new_audio);
                    let _ = new_audio.send(DspMessage::SetMasterVolume(self.ui_state.master_volume));
                    self.audio = Some(new_audio);
                }
                UiAction::SetMasterVolume(vol) => {
                    self.ui_state.master_volume = vol;
                    if let Some(audio) = self.audio.as_mut() {
                        let _ = audio.send(DspMessage::SetMasterVolume(vol));
                    }
                }
                UiAction::RescanMidi => {
                    self.input.rescan_midi();
                }
                UiAction::ReturnToHub => {
                    self.ui_state.workbench_open = false;
                    self.ui_state.text_edit_focused = false;
                    self.ui_state.show_player_down_banner = false;
                    self.world.restart_act1();
                    if let Some(audio) = self.audio.as_mut() {
                        sync_rack_to_audio(&self.world, audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::RestartAct1 => {
                    self.ui_state.workbench_open = false;
                    self.ui_state.text_edit_focused = false;
                    self.ui_state.show_player_down_banner = false;
                    self.world = GameWorld::with_zone(Act1ZoneId::NeukoellnWgHub);
                    self.aoi_rig = AoiRigState::new();
                    if let Some(audio) = self.audio.as_mut() {
                        sync_rack_to_audio(&self.world, audio);
                    }
                    self.prev_zone = self.world.zone();
                }
                UiAction::ToggleEurorackMode(enabled) => {
                    self.ui_state.eurorack_mode = enabled;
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
}

impl WindowGpuState {
    fn new(window: Arc<Window>) -> Result<Self, String> {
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

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &surface_config);

        let vector_renderer = VectorGpuRenderer::new(&device, width, height)
            .map_err(|e| format!("VectorGpuRenderer::new failed: {e}"))?;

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
            is_fullscreen: false,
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

    fn toggle_fullscreen(&mut self) {
        self.is_fullscreen = !self.is_fullscreen;
        if self.is_fullscreen {
            self.window
                .set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            self.window.set_fullscreen(None);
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

    fn render_frame(&mut self) {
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
        if ctrl_flags.clear_egui_focus {
            gpu.egui_ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        if ctrl_flags.toggle_fullscreen {
            gpu.toggle_fullscreen();
        }

        // Acquire swapchain frame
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

        // 2. Run egui HUD / Synth Workbench pass
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let active_slots = self.session.active_slots();
        let inventory = self.session.world.inventory();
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
            inventory: &inventory,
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
                match WindowGpuState::new(win) {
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
            // Never pass Tab into egui unless the Workbench Base64 text field is actively focused.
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

            // Always track release, cursor motion, and Escape/F11 so held inputs never stick.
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
                    event_loop.exit();
                }
                WindowEvent::RedrawRequested => {
                    self.render_frame();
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

/// Runs the automated headless Act I end-to-end verification and writes a live 1280×720
/// gameplay + HUD screenshot PNG to `out_path`.
pub fn run_smoke_test(out_path: &Path) -> Result<(), String> {
    let mut session = KraftwerkSession::new()?;
    let gpu = HeadlessGpu::new().map_err(|e| format!("HeadlessGpu::new failed: {e}"))?;
    let mut vector_renderer = VectorGpuRenderer::new(&gpu.device, DEFAULT_WIDTH, DEFAULT_HEIGHT)
        .map_err(|e| format!("VectorGpuRenderer::new failed: {e}"))?;

    // Software SynthEngineCore mirror so headless smoke tests also render real DSP telemetry
    let mut headless_dsp = SynthEngineCore::new(48_000.0);
    let (mut dsp_tx, mut dsp_rx) = rtrb::RingBuffer::<DspMessage>::new(1024);
    let (mut telem_in, mut telem_out) = triple_buffer::triple_buffer(&AudioTelemetry::default());
    let mut dsp_scratch = [0.0_f32; 400 * 2];

    for slot in 0..4 {
        if let Some(patch) = session.world.slot_patch(slot) {
            let _ = dsp_tx.push(DspMessage::UpdateSlotParams {
                slot: slot as u8,
                params: synth_dsp::SlotSynthParams::from_patch(patch),
            });
        }
    }

    let step_sim = |session: &mut KraftwerkSession,
                    input: &SimInput,
                    dsp: &mut SynthEngineCore,
                    tx: &mut rtrb::Producer<DspMessage>,
                    rx: &mut rtrb::Consumer<DspMessage>,
                    t_in: &mut triple_buffer::Input<AudioTelemetry>,
                    scratch: &mut [f32]| {
        let cmds = session.world.step(input);
        if let Some(audio) = session.audio.as_mut() {
            dispatch_audio_commands(&cmds, audio);
        }
        for cmd in &cmds {
            if let Some(msg) = command_to_dsp_message(cmd) {
                let _ = tx.push(msg);
            }
        }
        dsp.process_block(scratch, 2, rx, t_in);
        let snap = session.world.snapshot();
        session.aoi_pose = session.aoi_rig.update(
            snap.player.anim_state,
            snap.player.expression,
            snap.player.vel,
            snap.player.aim_dir,
            snap.clock.beat_pulse,
            SIM_DT,
        );
    };

    // 1. TitleIntro -> NeukoellnWgHub
    assert_eq!(session.world.zone(), Act1ZoneId::TitleIntro);
    step_sim(
        &mut session,
        &SimInput {
            interact_pressed: true,
            ..Default::default()
        },
        &mut headless_dsp,
        &mut dsp_tx,
        &mut dsp_rx,
        &mut telem_in,
        &mut dsp_scratch,
    );
    if session.world.zone() != Act1ZoneId::NeukoellnWgHub {
        return Err(format!(
            "Expected NeukoellnWgHub after TitleIntro interact, got {:?}",
            session.world.zone()
        ));
    }

    // 2. Open Workbench, tweak MacroControls on Slot 1 (Acid303), & hit Soundcheck Dummy
    session.ui_state.workbench_open = true;
    session.world.apply_macro_controls(
        1,
        MacroControls {
            edge: 0.72,
            reach: 0.78,
            tail: 0.55,
            groove: GroovePreset::Acid303,
        },
    );
    if let Some(p) = session.world.slot_patch(1) {
        if let Some(audio) = session.audio.as_mut() {
            audio.update_patch(1, p);
        }
        let _ = dsp_tx.push(DspMessage::UpdateSlotParams {
            slot: 1,
            params: synth_dsp::SlotSynthParams::from_patch(p),
        });
    }

    for t in 0..90 {
        let snap = session.world.snapshot();
        let dummy_pos = snap
            .enemies
            .iter()
            .find(|e| e.kind == EnemyKind::SoundcheckDummy)
            .map(|e| e.pos)
            .ok_or("Missing SoundcheckDummy in NeukoellnWgHub")?;
        step_sim(
            &mut session,
            &SimInput {
                aim_world: dummy_pos,
                slot_held: [false, true, false, false],
                slot_just_pressed: [false, t % 16 == 0, false, false],
                workbench_open: true,
                ..Default::default()
            },
            &mut headless_dsp,
            &mut dsp_tx,
            &mut dsp_rx,
            &mut telem_in,
            &mut dsp_scratch,
        );
    }
    let sc_hits = session.world.snapshot().soundcheck.total_hits;
    if sc_hits == 0 {
        return Err("Soundcheck Dummy recorded 0 hits during Hub test".to_string());
    }
    session.ui_state.workbench_open = false;

    // 3. Walk into Hub portal -> SpaetiAlleyRun1
    for _ in 0..400 {
        let snap = session.world.snapshot();
        if snap.zone == Act1ZoneId::SpaetiAlleyRun1 {
            break;
        }
        let portal = snap.portal_pos.ok_or("Missing portal in Hub")?;
        let dir = (portal - snap.player.pos).normalize_or_zero();
        step_sim(
            &mut session,
            &SimInput {
                move_vec: dir,
                ..Default::default()
            },
            &mut headless_dsp,
            &mut dsp_tx,
            &mut dsp_rx,
            &mut telem_in,
            &mut dsp_scratch,
        );
    }
    if session.world.zone() != Act1ZoneId::SpaetiAlleyRun1 {
        return Err(format!(
            "Failed to enter SpaetiAlleyRun1, stayed in {:?}",
            session.world.zone()
        ));
    }

    // 4. Fight in Spaeti Alley until we capture a live waveform slash / Slide Ribbon frame
    let mut captured_combat_vfx = false;
    for t in 0..320 {
        let snap = session.world.snapshot();
        let target_pos = snap
            .enemies
            .first()
            .map(|e| e.pos)
            .unwrap_or(snap.player.pos + Vec2::X * 2.5);
        let dir = (target_pos - snap.player.pos).normalize_or_zero();
        let dist = target_pos.distance(snap.player.pos);
        let move_vec = if dist > 2.4 { dir } else { Vec2::ZERO };

        step_sim(
            &mut session,
            &SimInput {
                move_vec,
                aim_world: target_pos,
                slot_held: [t % 60 < 12, true, t == 30, false],
                slot_just_pressed: [t % 60 == 0, t % 12 == 0, t == 30, false],
                ..Default::default()
            },
            &mut headless_dsp,
            &mut dsp_tx,
            &mut dsp_rx,
            &mut telem_in,
            &mut dsp_scratch,
        );

        let cur = session.world.snapshot();
        if t >= 45 && (!cur.attacks.is_empty() || !cur.slide_ribbons.is_empty()) && !cur.enemies.is_empty() {
            captured_combat_vfx = true;
            break;
        }
    }

    let snapshot = session.world.snapshot();
    let telemetry = if let Some(audio) = session.audio.as_mut() {
        if audio.is_live() {
            let live = audio.latest_telemetry();
            if live.rms_level > 1e-4 {
                live
            } else {
                *telem_out.read()
            }
        } else {
            *telem_out.read()
        }
    } else {
        *telem_out.read()
    };

    // 5. Render 1280x720 vector scene + bloom + egui HUD to offscreen texture & save PNG
    let viewport = Vec2::new(DEFAULT_WIDTH as f32, DEFAULT_HEIGHT as f32);
    let iso = camera_for_snapshot(&snapshot, viewport);
    let (base_scene, emissive_scene) = session.scene_composer.compose_with_camera(
        &snapshot,
        &session.aoi_pose,
        &telemetry,
        viewport,
        iso,
        &session.svg_library,
    );

    let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;
    let offscreen_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kraftwerk_smoke_offscreen"),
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

    vector_renderer
        .render_to_view(
            &gpu.device,
            &gpu.queue,
            &offscreen_view,
            offscreen_format,
            DEFAULT_WIDTH,
            DEFAULT_HEIGHT,
            base_scene,
            emissive_scene,
        )
        .map_err(|e| format!("render_to_view failed: {e}"))?;

    let egui_ctx = egui::Context::default();
    let mut egui_renderer = egui_wgpu::Renderer::new(
        &gpu.device,
        offscreen_format,
        egui_wgpu::RendererOptions::PREDICTABLE,
    );

    let active_slots = session.active_slots();
    let inventory = session.world.inventory();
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
        inventory: &inventory,
        midi_port_name: midi_name,
        audio_backend_name: backend_name,
    };

    // Run 2 warm passes so egui fonts/layout settle cleanly on frame 1
    let mut full_output = None;
    for pass_idx in 0..2 {
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(DEFAULT_WIDTH as f32, DEFAULT_HEIGHT as f32),
            )),
            time: Some(pass_idx as f64 * 0.5),
            ..Default::default()
        };
        let mut out = egui_ctx.run_pass(raw_input, |ctx| {
            let _ = build_ui(ctx, &mut session.ui_state, &ui_data);
        });
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        for id in &out.textures_delta.free {
            egui_renderer.free_texture(id);
        }
        out.textures_delta.clear();
        if pass_idx == 1 {
            full_output = Some(out);
        }
    }
    let mut full_output = full_output.expect("egui pass ran");
    let tris = egui_ctx.tessellate(
        std::mem::take(&mut full_output.shapes),
        full_output.pixels_per_point,
    );
    let screen_desc = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [DEFAULT_WIDTH, DEFAULT_HEIGHT],
        pixels_per_point: full_output.pixels_per_point,
    };

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kraftwerk_smoke_egui_encoder"),
        });
    let extra_cmds = egui_renderer.update_buffers(
        &gpu.device,
        &gpu.queue,
        &mut encoder,
        &tris,
        &screen_desc,
    );
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kraftwerk_smoke_egui_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &offscreen_view,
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
        egui_renderer.render(&mut pass, &tris, &screen_desc);
    }
    gpu.queue
        .submit(extra_cmds.into_iter().chain(std::iter::once(encoder.finish())));

    save_texture_to_png(
        &gpu.device,
        &gpu.queue,
        &offscreen_tex,
        DEFAULT_WIDTH,
        DEFAULT_HEIGHT,
        out_path,
    )?;

    println!(
        "KRAFTWERK smoke-test PASSED | GPU: {} | Audio: {} | Zone: {:?} | SoundcheckHits: {} | CombatVfxActive: {} | Out: {}",
        gpu.adapter_name,
        session.audio_backend_name(),
        snapshot.zone,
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
