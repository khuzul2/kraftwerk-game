//! KRAFTWERK Standalone Map & Level Editor (`kraftwerk_editor`).
//!
//! Features live 2:1 isometric `vector_render` + `vello` Berlin previewing,
//! Top-Down CAD grid editing, full `.level.ron` & `enemies.ron` authoring,
//! and headless `--editor-screenshot <out.png> [--level <path>] [--top-down]` verification.

mod state;
mod ui;

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anim_rig::AoiRigState;
use egui::{Pos2, Rect};
use game_data::{AoiAnimState, EnemyKind};
use glam::Vec2;
use synth_dsp::telemetry::AudioTelemetry;
use vector_render::{HeadlessGpu, SceneComposer, SvgLibrary, VectorGpuRenderer};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::state::{EditorState, EditorViewMode, InspectorTab, Selection};
use crate::ui::build_editor_ui;

const DEFAULT_WIDTH: u32 = 1440;
const DEFAULT_HEIGHT: u32 = 860;
const SCREENSHOT_WIDTH: u32 = 1280;
const SCREENSHOT_HEIGHT: u32 = 720;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().collect();
    let mut screenshot_out: Option<PathBuf> = None;
    let mut initial_level: Option<PathBuf> = None;
    let mut top_down = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--editor-screenshot" if i + 1 < args.len() => {
                screenshot_out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--level" if i + 1 < args.len() => {
                initial_level = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--top-down" | "--topdown" | "--cad" => {
                top_down = true;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    if let Some(out_path) = screenshot_out {
        if let Err(err) = run_headless_screenshot(&out_path, initial_level.as_deref(), top_down) {
            eprintln!("kraftwerk_editor --editor-screenshot failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    match EditorApp::new(initial_level.as_deref(), top_down) {
        Ok(app) => {
            if let Err(err) = app.run() {
                eprintln!("kraftwerk_editor failed: {err}");
                std::process::exit(1);
            }
        }
        Err(err) => {
            eprintln!("Failed to initialize kraftwerk_editor: {err}");
            std::process::exit(1);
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
            label: Some("kraftwerk_editor_device"),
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
}

struct EditorApp {
    state: EditorState,
    scene_composer: SceneComposer,
    svg_library: SvgLibrary,
    gpu: Option<WindowGpuState>,
    last_canvas_rect: Option<Rect>,
    last_frame_time: Instant,
    init_error: Option<String>,
}

impl EditorApp {
    fn new(initial_level: Option<&Path>, top_down: bool) -> Result<Self, String> {
        let mut state = EditorState::new(initial_level)?;
        if top_down {
            state.view_mode = EditorViewMode::cad_for_perspective(state.level.perspective);
        }
        let svg_library = SvgLibrary::new().map_err(|e| format!("Failed to load SVGs: {e}"))?;
        Ok(Self {
            state,
            scene_composer: SceneComposer::new(),
            svg_library,
            gpu: None,
            last_canvas_rect: None,
            last_frame_time: Instant::now(),
            init_error: None,
        })
    }

    fn run(mut self) -> Result<(), String> {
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
        let dt = now.duration_since(self.last_frame_time).as_secs_f32();
        self.last_frame_time = now;
        self.state.tick_toast(dt);

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let width = gpu.surface_config.width.max(1);
        let height = gpu.surface_config.height.max(1);
        let viewport = Vec2::new(width as f32, height as f32);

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

        // 1. Run egui FIRST so `canvas_rect` reflects the CURRENT frame (zero 1-frame lag)
        //    and we have `full_output.pixels_per_point` for HiDPI 2:1 Iso camera alignment.
        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let mut next_canvas_rect = Rect::NOTHING;
        let mut full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            next_canvas_rect = build_editor_ui(ui, &mut self.state);
        });
        if next_canvas_rect.is_positive() {
            self.last_canvas_rect = Some(next_canvas_rect);
        }
        let ppp = full_output.pixels_per_point;
        let canvas_rect = if next_canvas_rect.is_positive() {
            next_canvas_rect
        } else {
            self.last_canvas_rect.unwrap_or_else(|| {
                Rect::from_min_max(
                    Pos2::new(230.0, 40.0),
                    Pos2::new((viewport.x / ppp - 300.0).max(240.0), viewport.y / ppp),
                )
            })
        };

        let is_live_vec = self.state.view_mode.is_live_vector();
        match self.state.view_mode {
            EditorViewMode::Isometric2To1 => {
                let iso = self.state.aligned_iso_camera_hidpi(viewport, canvas_rect, ppp);
                let snapshot = self.state.build_preview_snapshot();
                let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 0, 8);
                let telemetry = AudioTelemetry::default();
                let (base_scene, emissive_scene) = self.scene_composer.compose_with_camera(
                    &snapshot,
                    &aoi_pose,
                    &telemetry,
                    viewport,
                    iso,
                    &self.svg_library,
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
            }
            EditorViewMode::SideScroll25D => {
                let cam = self
                    .state
                    .aligned_sidescroll_camera_hidpi(viewport, canvas_rect, ppp);
                let snapshot = self.state.build_preview_snapshot();
                let mut vis_state = self.state.build_sidescroll_visual_state();
                vis_state.content_rect_px = Some([
                    canvas_rect.min.x * ppp,
                    canvas_rect.min.y * ppp,
                    canvas_rect.max.x * ppp,
                    canvas_rect.max.y * ppp,
                ]);
                let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 0, 8);
                let telemetry = AudioTelemetry::default();
                let (base_scene, emissive_scene) = self.scene_composer.compose_sidescroll_level(
                    &self.state.level,
                    &snapshot,
                    &vis_state,
                    &aoi_pose,
                    &telemetry,
                    viewport,
                    cam,
                    &self.svg_library,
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
            }
            EditorViewMode::TopDownGrid | EditorViewMode::OrthoSchematic => {}
        }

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
                label: Some("kraftwerk_editor_egui_encoder"),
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
                label: Some("kraftwerk_editor_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if is_live_vec {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.043,
                                g: 0.051,
                                b: 0.078,
                                a: 1.0,
                            })
                        },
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
    }
}

impl ApplicationHandler for EditorApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("KRAFTWERK — Map & Level Editor")
            .with_inner_size(LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT))
            .with_resizable(true);
        match event_loop.create_window(attrs) {
            Ok(win) => {
                let win = Arc::new(win);
                match WindowGpuState::new(Arc::clone(&win)) {
                    Ok(gpu) => self.gpu = Some(gpu),
                    Err(e) => {
                        self.init_error = Some(e);
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                self.init_error = Some(format!("create_window failed: {e}"));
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
            let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
            if resp.repaint {
                gpu.window.request_redraw();
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.window.request_redraw();
        }
    }
}

fn run_headless_screenshot(
    out_path: &Path,
    initial_level: Option<&Path>,
    top_down: bool,
) -> Result<(), String> {
    let mut state = EditorState::new(initial_level)?;
    if top_down {
        state.view_mode = EditorViewMode::cad_for_perspective(state.level.perspective);
    }
    if state.level.perspective == game_data::StagePerspective::SideScroll25D
        && !state.level.beat_platforms.is_empty()
    {
        state.selection = Selection::BeatPlatform(0);
        state.inspector_tab = InspectorTab::SelectedEntity;
    }

    // Select a NoiseGateTurret (or first enemy) so the Inspector showcases per-enemy overrides
    let preferred = state
        .level
        .waves
        .iter()
        .enumerate()
        .find_map(|(w_idx, w)| {
            w.enemies
                .iter()
                .position(|e| e.kind == EnemyKind::NoiseGateTurret)
                .map(|e_idx| Selection::Enemy {
                    wave: w_idx,
                    index: e_idx,
                })
        })
        .or_else(|| {
            state
                .level
                .waves
                .iter()
                .enumerate()
                .find_map(|(w_idx, w)| {
                    (!w.enemies.is_empty()).then_some(Selection::Enemy {
                        wave: w_idx,
                        index: 0,
                    })
                })
        });
    if let Some(sel) = preferred {
        state.selection = sel;
        state.inspector_tab = InspectorTab::SelectedEntity;
    }

    let gpu = HeadlessGpu::new().map_err(|e| format!("HeadlessGpu::new failed: {e}"))?;
    let mut vector_renderer =
        VectorGpuRenderer::new(&gpu.device, SCREENSHOT_WIDTH, SCREENSHOT_HEIGHT)
            .map_err(|e| format!("VectorGpuRenderer::new failed: {e}"))?;
    let offscreen_format = wgpu::TextureFormat::Rgba8Unorm;
    let offscreen_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kraftwerk_editor_offscreen"),
        size: wgpu::Extent3d {
            width: SCREENSHOT_WIDTH,
            height: SCREENSHOT_HEIGHT,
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
    let mut egui_renderer = egui_wgpu::Renderer::new(
        &gpu.device,
        offscreen_format,
        egui_wgpu::RendererOptions::PREDICTABLE,
    );

    let svg_library = SvgLibrary::new().map_err(|e| format!("SvgLibrary::new failed: {e}"))?;
    let mut scene_composer = SceneComposer::new();

    let mut canvas_rect = Rect::from_min_max(
        Pos2::new(230.0, 40.0),
        Pos2::new(SCREENSHOT_WIDTH as f32 - 300.0, SCREENSHOT_HEIGHT as f32),
    );
    let mut final_output = None;

    for pass_idx in 0..2 {
        let raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::Vec2::new(SCREENSHOT_WIDTH as f32, SCREENSHOT_HEIGHT as f32),
            )),
            time: Some(pass_idx as f64 * 0.016),
            ..Default::default()
        };
        let mut out = egui_ctx.run_ui(raw_input, |ui| {
            let r = build_editor_ui(ui, &mut state);
            if r.is_positive() {
                canvas_rect = r;
            }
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
            final_output = Some(out);
        }
    }

    let mut full_output = final_output.expect("egui pass ran");
    let ppp = full_output.pixels_per_point;
    let is_live_vec = state.view_mode.is_live_vector();
    match state.view_mode {
        EditorViewMode::Isometric2To1 => {
            let viewport = Vec2::new(SCREENSHOT_WIDTH as f32, SCREENSHOT_HEIGHT as f32);
            let iso = state.aligned_iso_camera_hidpi(viewport, canvas_rect, ppp);
            let snapshot = state.build_preview_snapshot();
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 0, 8);
            let telemetry = AudioTelemetry::default();
            let (base_scene, emissive_scene) = scene_composer.compose_with_camera(
                &snapshot,
                &aoi_pose,
                &telemetry,
                viewport,
                iso,
                &svg_library,
            );
            vector_renderer
                .render_to_view(
                    &gpu.device,
                    &gpu.queue,
                    &offscreen_view,
                    offscreen_format,
                    SCREENSHOT_WIDTH,
                    SCREENSHOT_HEIGHT,
                    base_scene,
                    emissive_scene,
                )
                .map_err(|e| format!("render_to_view failed: {e}"))?;
        }
        EditorViewMode::SideScroll25D => {
            let viewport = Vec2::new(SCREENSHOT_WIDTH as f32, SCREENSHOT_HEIGHT as f32);
            let cam = state.aligned_sidescroll_camera_hidpi(viewport, canvas_rect, ppp);
            let snapshot = state.build_preview_snapshot();
            let mut vis_state = state.build_sidescroll_visual_state();
            vis_state.content_rect_px = Some([
                canvas_rect.min.x * ppp,
                canvas_rect.min.y * ppp,
                canvas_rect.max.x * ppp,
                canvas_rect.max.y * ppp,
            ]);
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 0, 8);
            let telemetry = AudioTelemetry::default();
            let (base_scene, emissive_scene) = scene_composer.compose_sidescroll_level(
                &state.level,
                &snapshot,
                &vis_state,
                &aoi_pose,
                &telemetry,
                viewport,
                cam,
                &svg_library,
            );
            vector_renderer
                .render_to_view(
                    &gpu.device,
                    &gpu.queue,
                    &offscreen_view,
                    offscreen_format,
                    SCREENSHOT_WIDTH,
                    SCREENSHOT_HEIGHT,
                    base_scene,
                    emissive_scene,
                )
                .map_err(|e| format!("render_to_view failed: {e}"))?;
        }
        EditorViewMode::TopDownGrid | EditorViewMode::OrthoSchematic => {}
    }

    let tris = egui_ctx.tessellate(
        std::mem::take(&mut full_output.shapes),
        full_output.pixels_per_point,
    );
    let screen_desc = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [SCREENSHOT_WIDTH, SCREENSHOT_HEIGHT],
        pixels_per_point: full_output.pixels_per_point,
    };

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("kraftwerk_editor_headless_egui_encoder"),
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
            label: Some("kraftwerk_editor_headless_egui_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &offscreen_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if is_live_vec {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.043,
                            g: 0.051,
                            b: 0.078,
                            a: 1.0,
                        })
                    },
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
        SCREENSHOT_WIDTH,
        SCREENSHOT_HEIGHT,
        out_path,
    )?;

    println!(
        "KRAFTWERK Editor screenshot saved | GPU: {} | Level: {} | Mode: {:?} | Out: {}",
        gpu.adapter_name,
        state.level.id,
        state.view_mode,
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
        label: Some("kraftwerk_editor_readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("kraftwerk_editor_readback_copy"),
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
