//! 4K / 120 FPS synthetic stress benchmark measuring GPU-synchronized frame time
//! (`vello` compute + half-res `wgpu` emissive bloom + rain/particles/ripples) on the local hardware GPU.

use std::time::Instant;

use anim_rig::AoiRigState;
use engine_core::world::{GameWorld, VisualEvent};
use game_data::{Act1ZoneId, AoiAnimState, RainDensity};
use glam::Vec2;
use kurbo::{Affine, BezPath, Point, Stroke};
use synth_dsp::telemetry::AudioTelemetry;
use vector_render::{
    construct_waveform_slash, palette, HeadlessGpu, RenderEffectsConfig, SceneComposer, SvgLibrary,
    VectorGpuRenderer,
};

struct BenchArgs {
    width: u32,
    height: u32,
    paths: usize,
    frames: usize,
}

fn parse_args() -> BenchArgs {
    let mut args = std::env::args().skip(1);
    let mut width = 3840u32;
    let mut height = 2160u32;
    let mut paths = 5000usize;
    let mut frames = 60usize;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--res" => {
                if let Some(v) = args.next() {
                    if let Some((w_str, h_str)) = v.split_once('x') {
                        width = w_str.parse().unwrap_or(3840).max(64);
                        height = h_str.parse().unwrap_or(2160).max(64);
                    }
                }
            }
            "--paths" => {
                if let Some(v) = args.next() {
                    paths = v.parse().unwrap_or(5000);
                }
            }
            "--frames" => {
                if let Some(v) = args.next() {
                    frames = v.parse().unwrap_or(60).max(1);
                }
            }
            _ => {}
        }
    }

    BenchArgs {
        width,
        height,
        paths,
        frames,
    }
}

fn main() {
    let args = parse_args();
    let gpu = HeadlessGpu::new().expect("Headless wgpu GPU initialization failed");
    println!("perf_bench GPU: {}", gpu.adapter_name);
    println!(
        "perf_bench config: {}x{}, {} dynamic paths, {} measured frames (+10 warmup, rain+particles+bloom)",
        args.width, args.height, args.paths, args.frames
    );

    let svg = SvgLibrary::new().expect("SVGs load cleanly");
    let mut composer = SceneComposer::new();
    let mut renderer = VectorGpuRenderer::new(&gpu.device, args.width, args.height)
        .expect("VectorGpuRenderer created");
    renderer.set_bloom_intensity(1.15);

    let world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
    let mut snap = world.snapshot();
    let mut rig = AoiRigState::new();
    let vp = Vec2::new(args.width as f32, args.height as f32);

    let effects_cfg = RenderEffectsConfig {
        bloom_intensity: 1.15,
        screen_shake: 1.0,
        rain_density: RainDensity::High,
    };

    let mut telemetry = AudioTelemetry::default();
    for (i, s) in telemetry.waveform.iter_mut().enumerate() {
        *s = ((i as f32 / 128.0) * std::f32::consts::TAU * 3.0).sin() * 0.7;
    }
    for (i, b) in telemetry.fft_bins.iter_mut().enumerate() {
        *b = 0.25 + 0.6 * ((i as f32 * 0.3).sin() * 0.5 + 0.5);
    }
    telemetry.sub_bass_energy = 0.8;
    telemetry.peak_transient = 0.7;

    let mut stress_paths: Vec<(BezPath, bool)> = Vec::with_capacity(args.paths);
    let warmup_frames = 10usize;
    let total_frames = warmup_frames + args.frames;
    let mut frame_times_ms = Vec::with_capacity(args.frames);

    for frame_idx in 0..total_frames {
        let phase = frame_idx as f32 * 0.08;
        snap.tick = frame_idx as u64;
        snap.visual_events.clear();
        if frame_idx % 8 == 0 {
            snap.visual_events.push(VisualEvent::ParticleBurst {
                pos: Vec2::new((phase.sin()) * 3.0, (phase.cos()) * 2.0),
                color: [0, 245, 212, 255],
                count: 16,
                speed: 6.5,
            });
            snap.visual_events.push(VisualEvent::BeatRing {
                color: [255, 42, 133, 255],
                radius: 2.8,
            });
        }

        let aoi_pose = rig.update(
            AoiAnimState::Run,
            snap.player.expression,
            Vec2::new(6.8, 0.0),
            Vec2::X,
            phase.sin() * 0.5 + 0.5,
            1.0 / 120.0,
        );

        stress_paths.clear();
        let cols = 100usize;
        let rows = args.paths.div_ceil(cols).max(1);
        for i in 0..args.paths {
            let cx = ((i % cols) as f64 / cols as f64) * (args.width as f64 * 0.9)
                + (args.width as f64 * 0.05);
            let cy = ((i / cols) as f64 / rows as f64) * (args.height as f64 * 0.85)
                + (args.height as f64 * 0.08);
            let wobble = ((phase + i as f32 * 0.13).sin() as f64) * 18.0;
            let p0 = Point::new(cx - 22.0, cy + wobble);
            let p1 = Point::new(cx + 22.0, cy - wobble);
            let path = construct_waveform_slash(p0, p1, &telemetry.waveform[0..16], 10.0);
            stress_paths.push((path, i % 7 == 0));
        }

        let t0 = Instant::now();
        composer.update_effects(&snap, effects_cfg, 1.0 / 60.0);
        let (base_ref, emit_ref) = composer.compose(&snap, &aoi_pose, &telemetry, vp, &svg);
        let mut base = base_ref.clone();
        let mut emissive = emit_ref.clone();

        let base_stroke = Stroke::new(1.8);
        let emit_stroke = Stroke::new(2.2);
        for (idx, (path, is_emit)) in stress_paths.iter().enumerate() {
            let col = if idx % 3 == 0 {
                palette::NEON_CYAN_OSC
            } else if idx % 3 == 1 {
                palette::ACID_MAGENTA
            } else {
                palette::SODIUM_AMBER
            };
            base.stroke(&base_stroke, Affine::IDENTITY, col, None, path);
            if *is_emit {
                emissive.stroke(&emit_stroke, Affine::IDENTITY, col, None, path);
            }
        }

        renderer
            .render_offscreen_frame(
                &gpu.device,
                &gpu.queue,
                args.width,
                args.height,
                &base,
                &emissive,
            )
            .expect("render_offscreen_frame failed");

        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        if frame_idx >= warmup_frames {
            frame_times_ms.push(elapsed_ms);
        }
    }

    frame_times_ms.sort_by(|a, b| a.total_cmp(b));
    let sum: f64 = frame_times_ms.iter().sum();
    let avg_ms = sum / frame_times_ms.len() as f64;
    let p95_idx = ((frame_times_ms.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(frame_times_ms.len() - 1);
    let p99_idx = ((frame_times_ms.len() as f64 * 0.99).ceil() as usize)
        .saturating_sub(1)
        .min(frame_times_ms.len() - 1);
    let p95_ms = frame_times_ms[p95_idx];
    let p99_ms = frame_times_ms[p99_idx];
    let fps = 1000.0 / avg_ms;

    println!(
        "=== perf_bench Results ({}x{}, {} paths) ===",
        args.width, args.height, args.paths
    );
    println!("avg_ms: {avg_ms:.3} ms");
    println!("p95_ms: {p95_ms:.3} ms");
    println!("p99_ms: {p99_ms:.3} ms");
    println!("fps:    {fps:.2} FPS");
}
