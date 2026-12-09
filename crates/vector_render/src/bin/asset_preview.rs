//! Offscreen headless PNG preview & animation contact-sheet generator for KRAFTWERK.

use std::path::PathBuf;

use anim_rig::AoiRigState;
use engine_core::world::{
    AttackSnapshot, GameWorld, HazardKind, HazardSnapshot, PadFieldSnapshot, RenderSnapshot,
    SimInput, SlideRibbonSnapshot,
};
use game_data::{Act1ZoneId, AoiAnimState, AoiExpression, EnemyKind, Waveform};
use glam::Vec2;
use kurbo::{Affine, Ellipse, Line, Rect, Stroke};
use synth_dsp::telemetry::AudioTelemetry;
use vello::peniko::Fill;
use vector_render::{
    palette, HeadlessGpu, Isometric2To1, SceneComposer, SvgLibrary, VectorGpuRenderer,
};

struct CliArgs {
    asset: String,
    anim: Option<AoiAnimState>,
    frames: usize,
    width: u32,
    height: u32,
    out: PathBuf,
}

fn parse_anim(s: &str) -> Option<AoiAnimState> {
    match s {
        "idle" => Some(AoiAnimState::Idle),
        "run" => Some(AoiAnimState::Run),
        "dash" | "tempo_dash" => Some(AoiAnimState::TempoDash),
        "lead_slash" | "slash" => Some(AoiAnimState::LeadSlash),
        "sub_slam" | "slam" => Some(AoiAnimState::SubSlam),
        "pad_cast" | "pad" => Some(AoiAnimState::PadCast),
        "perc_parry" | "parry" => Some(AoiAnimState::PercParry),
        "hit_recoil" | "recoil" => Some(AoiAnimState::HitRecoil),
        _ => None,
    }
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut asset = "aoi".to_string();
    let mut anim = None;
    let mut frames = 1usize;
    let mut width = 1280u32;
    let mut height = 720u32;
    let mut width_set = false;
    let mut height_set = false;
    let mut out = PathBuf::from("target/previews/preview.png");

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--asset" => {
                if let Some(v) = args.next() {
                    asset = v;
                }
            }
            "--anim" => {
                if let Some(v) = args.next() {
                    anim = parse_anim(&v);
                    if anim.is_none() {
                        eprintln!("Unknown --anim '{v}', defaulting to Idle");
                    }
                }
            }
            "--frames" => {
                if let Some(v) = args.next() {
                    frames = v.parse::<usize>().unwrap_or(1).max(1);
                }
            }
            "--width" => {
                if let Some(v) = args.next() {
                    width = v.parse::<u32>().unwrap_or(1280).max(64);
                    width_set = true;
                }
            }
            "--height" => {
                if let Some(v) = args.next() {
                    height = v.parse::<u32>().unwrap_or(720).max(64);
                    height_set = true;
                }
            }
            "--out" => {
                if let Some(v) = args.next() {
                    out = PathBuf::from(v);
                }
            }
            other => {
                eprintln!("Ignoring unrecognized argument: {other}");
            }
        }
    }

    if (anim.is_some() || frames > 1) && (!width_set || !height_set) {
        let cols = frames.min(6) as u32;
        let rows = (frames as u32).div_ceil(cols);
        if !width_set {
            width = cols * 300;
        }
        if !height_set {
            height = rows * 320;
        }
    }

    CliArgs {
        asset,
        anim,
        frames,
        width,
        height,
        out,
    }
}

fn synthetic_audio_telemetry(phase: f32) -> AudioTelemetry {
    let mut tel = AudioTelemetry::default();
    let wf_len = tel.waveform.len() as f32;
    for (i, s) in tel.waveform.iter_mut().enumerate() {
        let t = i as f32 / wf_len;
        *s = (t * std::f32::consts::TAU * 3.0 + phase).sin() * 0.65
            + (t * std::f32::consts::TAU * 9.0 - phase * 2.0).sin() * 0.25;
    }
    let bin_len = tel.fft_bins.len() as f32;
    for (i, bin) in tel.fft_bins.iter_mut().enumerate() {
        let f = i as f32 / bin_len;
        *bin = ((1.0 - f * 0.65) * (0.55 + 0.45 * (phase + i as f32 * 0.45).sin())).clamp(0.1, 1.0);
    }
    tel.rms_level = 0.72;
    tel.peak_transient = 0.68;
    tel.sub_bass_energy = 0.78;
    tel.mid_energy = 0.62;
    tel.high_energy = 0.48;
    tel.slot_envelopes = [0.75, 0.88, 0.52, 0.64];
    tel
}

fn render_aoi_strip(
    anim: AoiAnimState,
    frames: usize,
    width: u32,
    height: u32,
    svg: &SvgLibrary,
) -> (vello::Scene, vello::Scene) {
    let cols = frames.clamp(1, 6);
    let rows = frames.div_ceil(cols);
    let cell_w = width as f64 / cols as f64;
    let cell_h = height as f64 / rows as f64;
    let zoom = (cell_h / 240.0).clamp(0.5, 2.5) as f32;

    let mut base = vello::Scene::new();
    let mut emissive = vello::Scene::new();
    let mut composer = SceneComposer::new();

    let world = GameWorld::with_zone(Act1ZoneId::TitleIntro);
    let mut snap = world.snapshot();
    snap.player.pos = Vec2::ZERO;
    snap.player.anim_state = anim;
    snap.player.voice_heat = 42.0;
    snap.clock.beat_pulse = 0.65;

    let telemetry = synthetic_audio_telemetry(0.8);

    for frame_idx in 0..frames {
        let col = frame_idx % cols;
        let row = frame_idx / cols;
        let cell_x0 = col as f64 * cell_w;
        let cell_y0 = row as f64 * cell_h;

        let pose = AoiRigState::sample_animation_frame(anim, frame_idx, frames);
        let cell_vp = Vec2::new(cell_w as f32, cell_h as f32);
        let cell_iso = Isometric2To1::new(Vec2::new(0.0, 0.0), zoom, 44.0);

        // Build isolated cell snapshot (shifted so Aoi stands cleanly at 78% cell height)
        let mut cell_snap = snap.clone();
        cell_snap.enemies.clear();
        cell_snap.pickups.clear();
        cell_snap.portal_pos = None;
        cell_snap.player.expression = pose.expression;
        cell_snap.player.is_dashing = anim == AoiAnimState::TempoDash;
        cell_snap.player.is_parrying = anim == AoiAnimState::PercParry;

        let cell_center_y_offset = cell_h * 0.25;
        let cell_origin_xform = Affine::translate((cell_x0, cell_y0 + cell_center_y_offset));

        // Draw subtle studio grid card in cell
        let card = Rect::new(cell_x0 + 4.0, cell_y0 + 4.0, cell_x0 + cell_w - 4.0, cell_y0 + cell_h - 4.0);
        base.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            palette::CONCRETE_BRUTAL,
            None,
            &card,
        );
        let ground_y = cell_y0 + cell_h * 0.5 + cell_center_y_offset;
        base.stroke(
            &Stroke::new(1.2),
            Affine::IDENTITY,
            palette::with_alpha(palette::NEON_CYAN_OSC, 0.3),
            None,
            &Line::new((cell_x0 + 18.0, ground_y), (cell_x0 + cell_w - 18.0, ground_y)),
        );

        let (c_base, c_emit) =
            composer.compose_with_camera(&cell_snap, &pose, &telemetry, cell_vp, cell_iso, svg);

        // Clip each cell so skyline/ground from TitleIntro stays crisp inside its cell
        base.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        base.append(c_base, Some(cell_origin_xform));
        base.pop_layer();

        emissive.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        emissive.append(c_emit, Some(cell_origin_xform));
        emissive.pop_layer();
    }

    (base, emissive)
}

fn render_single_enemy_or_sheet(
    asset: &str,
    width: u32,
    height: u32,
    svg: &SvgLibrary,
) -> (vello::Scene, vello::Scene) {
    let mut composer = SceneComposer::new();
    let mut world = GameWorld::with_zone(Act1ZoneId::SpaetiAlleyRun1);
    let mut snap = world.snapshot();
    snap.enemies.clear();
    snap.pickups.clear();
    snap.portal_pos = None;
    snap.player.pos = Vec2::new(-50.0, -50.0); // hide player offscreen for isolated enemy showcase
    snap.tick = 42;
    snap.clock.beat_pulse = 0.72;

    let telemetry = synthetic_audio_telemetry(1.2);
    let vp = Vec2::new(width as f32, height as f32);

    let make_enemy = |kind: EnemyKind, pos: Vec2| {
        let mut w = GameWorld::with_zone(Act1ZoneId::TitleIntro);
        let _ = w.step(&SimInput::default());
        let mut e = engine_core::world::EnemySnapshot {
            id: 1,
            kind,
            pos,
            vel: Vec2::ZERO,
            radius: 0.7,
            hp: 80.0,
            max_hp: 100.0,
            shield: if kind == EnemyKind::SubGolemBouncer { 85.0 } else { 0.0 },
            max_shield: if kind == EnemyKind::SubGolemBouncer { 110.0 } else { 0.0 },
            gate_threshold: 32.0,
            gate_breached: false,
            poise: 50.0,
            max_poise: 100.0,
            staggered: false,
            boss_phase: if kind == EnemyKind::EvictionTransformerBoss { 3 } else { 0 },
            telegraph_ratio: 0.45,
            hit_flash: false,
        };
        if kind == EnemyKind::EvictionTransformerBoss {
            e.hp = 420.0;
            e.max_hp = 660.0;
            e.shield = 60.0;
            e.max_shield = 120.0;
        }
        e
    };

    let iso = match asset {
        "enemies_sheet" => {
            snap.enemies.push(make_enemy(EnemyKind::GroundHum, Vec2::new(-4.8, 3.6)));
            snap.enemies.push(make_enemy(EnemyKind::StaticGlitch, Vec2::new(-2.4, 1.8)));
            let mut ng_closed = make_enemy(EnemyKind::NoiseGateTurret, Vec2::new(0.0, 0.0));
            ng_closed.gate_breached = false;
            snap.enemies.push(ng_closed);
            let mut ng_open = make_enemy(EnemyKind::NoiseGateTurret, Vec2::new(2.2, -1.8));
            ng_open.id = 2;
            ng_open.gate_breached = true;
            snap.enemies.push(ng_open);
            snap.enemies.push(make_enemy(EnemyKind::SubGolemBouncer, Vec2::new(4.8, -3.6)));
            Isometric2To1::new(Vec2::new(0.0, 0.0), (height as f32 / 720.0) * 1.15, 44.0)
        }
        "ground_hum" => {
            snap.enemies.push(make_enemy(EnemyKind::GroundHum, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 2.2, 44.0)
        }
        "static_glitch" => {
            snap.enemies.push(make_enemy(EnemyKind::StaticGlitch, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 2.2, 44.0)
        }
        "noise_gate" => {
            let mut closed = make_enemy(EnemyKind::NoiseGateTurret, Vec2::new(-1.5, 1.5));
            closed.gate_breached = false;
            let mut open = make_enemy(EnemyKind::NoiseGateTurret, Vec2::new(1.5, -1.5));
            open.id = 2;
            open.gate_breached = true;
            snap.enemies.push(closed);
            snap.enemies.push(open);
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 1.8, 44.0)
        }
        "sub_golem" => {
            snap.enemies.push(make_enemy(EnemyKind::SubGolemBouncer, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.8), (height as f32 / 720.0) * 1.8, 44.0)
        }
        "eviction_boss" => {
            snap.zone = Act1ZoneId::EvictionTransformerBoss;
            snap.enemies.push(make_enemy(EnemyKind::EvictionTransformerBoss, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -1.2), (height as f32 / 720.0) * 1.45, 44.0)
        }
        _ => Isometric2To1::for_viewport(Vec2::ZERO, vp),
    };

    let _ = world.step(&SimInput::default());
    let mut rig = AoiRigState::new();
    let aoi_pose = rig.update(
        AoiAnimState::Idle,
        AoiExpression::Focused,
        Vec2::ZERO,
        Vec2::X,
        0.5,
        1.0 / 120.0,
    );

    let (b, e) = composer.compose_with_camera(&snap, &aoi_pose, &telemetry, vp, iso, svg);
    (b.clone(), e.clone())
}

fn render_full_scene(
    asset: &str,
    width: u32,
    height: u32,
    svg: &SvgLibrary,
) -> (vello::Scene, vello::Scene) {
    let mut composer = SceneComposer::new();
    let vp = Vec2::new(width as f32, height as f32);
    let telemetry = synthetic_audio_telemetry(1.4);

    match asset {
        "wg_hub" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::NeukoellnWgHub);
            let _ = world.step(&SimInput::default());
            let snap = world.snapshot();
            let mut rig = AoiRigState::new();
            let aoi_pose = rig.update(
                snap.player.anim_state,
                snap.player.expression,
                snap.player.vel,
                snap.player.aim_dir,
                snap.clock.beat_pulse,
                1.0 / 120.0,
            );
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "spaeti_street" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::SpaetiAlleyRun1);
            let _ = world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.2),
                aim_world: Vec2::new(4.0, -1.0),
                ..Default::default()
            });
            let mut snap = world.snapshot();
            snap.clock.beat_pulse = 0.78;
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Run, 4, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        _ => {
            // Rich combat_scene showcase in TransformerYardRun2 with active slashes, slides, pad dome & enemies
            let mut world = GameWorld::with_zone(Act1ZoneId::TransformerYardRun2);
            for _ in 0..16 {
                let _ = world.step(&SimInput {
                    move_vec: Vec2::new(0.8, 0.0),
                    aim_world: Vec2::new(5.0, 0.0),
                    ..Default::default()
                });
            }
            let mut snap: RenderSnapshot = world.snapshot();
            snap.player.pos = Vec2::new(-2.8, 0.6);
            snap.player.aim_dir = Vec2::new(0.95, -0.31).normalize();
            snap.player.anim_state = AoiAnimState::LeadSlash;
            snap.player.expression = AoiExpression::Determined;
            snap.player.voice_heat = 64.0;
            snap.clock.beat_pulse = 0.85;

            // Ensure rich enemy variety in frame
            snap.enemies.clear();
            snap.enemies.push(engine_core::world::EnemySnapshot {
                id: 101,
                kind: EnemyKind::GroundHum,
                pos: Vec2::new(1.5, -2.5),
                vel: Vec2::ZERO,
                radius: 0.55,
                hp: 42.0,
                max_hp: 65.0,
                shield: 0.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                gate_breached: false,
                poise: 25.0,
                max_poise: 45.0,
                staggered: false,
                boss_phase: 0,
                telegraph_ratio: 0.65,
                hit_flash: false,
            });
            snap.enemies.push(engine_core::world::EnemySnapshot {
                id: 102,
                kind: EnemyKind::StaticGlitch,
                pos: Vec2::new(2.2, 2.4),
                vel: Vec2::ZERO,
                radius: 0.48,
                hp: 36.0,
                max_hp: 52.0,
                shield: 0.0,
                max_shield: 0.0,
                gate_threshold: 0.0,
                gate_breached: false,
                poise: 15.0,
                max_poise: 30.0,
                staggered: false,
                boss_phase: 0,
                telegraph_ratio: 0.35,
                hit_flash: false,
            });
            snap.enemies.push(engine_core::world::EnemySnapshot {
                id: 103,
                kind: EnemyKind::NoiseGateTurret,
                pos: Vec2::new(4.8, -1.8),
                vel: Vec2::ZERO,
                radius: 0.62,
                hp: 70.0,
                max_hp: 95.0,
                shield: 0.0,
                max_shield: 0.0,
                gate_threshold: 32.0,
                gate_breached: true,
                poise: 40.0,
                max_poise: 60.0,
                staggered: false,
                boss_phase: 0,
                telegraph_ratio: 0.2,
                hit_flash: false,
            });
            snap.enemies.push(engine_core::world::EnemySnapshot {
                id: 104,
                kind: EnemyKind::SubGolemBouncer,
                pos: Vec2::new(5.6, 1.8),
                vel: Vec2::ZERO,
                radius: 0.85,
                hp: 135.0,
                max_hp: 160.0,
                shield: 80.0,
                max_shield: 110.0,
                gate_threshold: 0.0,
                gate_breached: false,
                poise: 70.0,
                max_poise: 90.0,
                staggered: false,
                boss_phase: 0,
                telegraph_ratio: 0.5,
                hit_flash: false,
            });

            snap.pad_fields.push(PadFieldSnapshot {
                id: 1,
                center: Vec2::new(-2.2, 0.5),
                radius: 3.4,
                alpha: 0.82,
                stroke_rgba: [0, 245, 212, 255],
                emissive_rgba: [0, 180, 150, 255],
            });
            snap.slide_ribbons.push(SlideRibbonSnapshot {
                id: 1,
                slot: 1,
                start: Vec2::new(-2.2, 0.3),
                end: Vec2::new(2.2, 2.4),
                alpha: 0.9,
                stroke_rgba: [255, 42, 133, 255],
                emissive_rgba: [255, 42, 133, 255],
            });
            snap.attacks.push(AttackSnapshot {
                id: 1,
                slot: 1,
                waveform: Waveform::Sawtooth,
                origin: Vec2::new(-2.1, 0.3),
                pos: Vec2::new(4.6, -1.6),
                dir: Vec2::new(0.95, -0.31).normalize(),
                width: 0.75,
                accent: true,
                slide: true,
                is_echo: false,
                age_norm: 0.15,
                stroke_rgba: [0, 245, 212, 255],
                emissive_rgba: [0, 245, 212, 255],
            });
            snap.hazards.push(HazardSnapshot {
                id: 1,
                kind: HazardKind::SineRing,
                origin: Vec2::new(1.5, -2.5),
                pos: Vec2::new(1.5, -2.5),
                radius: 2.1,
                parried: false,
                age_norm: 0.3,
            });

            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::LeadSlash, 6, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
    }
}

fn main() {
    let cli = parse_args();
    let svg = SvgLibrary::new().expect("embedded SVGs load cleanly");
    let gpu = HeadlessGpu::new().expect("headless wgpu GPU initialized");
    println!("asset_preview GPU: {}", gpu.adapter_name);

    let mut renderer = VectorGpuRenderer::new(&gpu.device, cli.width, cli.height)
        .expect("VectorGpuRenderer created");

    let (base, emissive) = if cli.asset == "aoi" {
        let anim = cli.anim.unwrap_or(AoiAnimState::Idle);
        if cli.frames > 1 || cli.anim.is_some() {
            render_aoi_strip(anim, cli.frames, cli.width, cli.height, &svg)
        } else {
            // Single hero portrait card of Aoi in Idle/Focused
            let mut composer = SceneComposer::new();
            let world = GameWorld::with_zone(Act1ZoneId::TitleIntro);
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::ZERO;
            snap.player.voice_heat = 52.0;
            snap.clock.beat_pulse = 0.75;
            let pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 4, 12);
            let telemetry = synthetic_audio_telemetry(0.5);
            let vp = Vec2::new(cli.width as f32, cli.height as f32);
            let iso = Isometric2To1::new(Vec2::new(0.0, -0.8), (cli.height as f32 / 720.0) * 1.9, 44.0);
            let (b, e) = composer.compose_with_camera(&snap, &pose, &telemetry, vp, iso, &svg);
            let mut b_clone = b.clone();
            let mut e_clone = e.clone();
            // Highlight silhouette pedestal ellipse
            let center = iso.project_ground(Vec2::ZERO, vp);
            let ring = Ellipse::new(center, (64.0 * iso.zoom as f64, 32.0 * iso.zoom as f64), 0.0);
            b_clone.stroke(&Stroke::new(2.5), Affine::IDENTITY, palette::NEON_CYAN_OSC, None, &ring);
            e_clone.stroke(&Stroke::new(3.0), Affine::IDENTITY, palette::NEON_CYAN_OSC, None, &ring);
            (b_clone, e_clone)
        }
    } else if matches!(
        cli.asset.as_str(),
        "ground_hum"
            | "static_glitch"
            | "noise_gate"
            | "sub_golem"
            | "eviction_boss"
            | "enemies_sheet"
    ) {
        render_single_enemy_or_sheet(&cli.asset, cli.width, cli.height, &svg)
    } else {
        render_full_scene(&cli.asset, cli.width, cli.height, &svg)
    };

    renderer
        .render_offscreen_png(
            &gpu.device,
            &gpu.queue,
            cli.width,
            cli.height,
            &base,
            &emissive,
            &cli.out,
        )
        .expect("offscreen PNG render succeeded");

    println!(
        "Wrote {}x{} preview to {}",
        cli.width,
        cli.height,
        cli.out.display()
    );
}
