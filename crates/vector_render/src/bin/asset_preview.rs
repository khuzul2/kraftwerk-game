//! Offscreen headless PNG preview & animation contact-sheet generator for KRAFTWERK.

use std::path::PathBuf;

use anim_rig::AoiRigState;
use engine_core::world::{
    ArenaObstacle, AttackSnapshot, EnemySnapshot, GameWorld, HazardKind, HazardSnapshot,
    ObstacleKind, PadFieldSnapshot, PhaseTetherSnapshot, PickupKind, PickupSnapshot,
    RailSurgeSnapshot, RenderSnapshot, SimInput, SlideRibbonSnapshot, SpectralMixState,
    SupplyCrate, SupplyDropKind, VisualEvent, VoltagePylon,
};
use game_data::{
    Act1ZoneId, AoiAnimState, AoiExpression, AoiPaletteId, BeatPlatformKind, BeatPlatformSpec,
    BeatSubdiv, EnemyKind, LadderSpec, LevelRegistry, PadZoneKind, PadZoneSpec, ParallaxTheme,
    PlatformKind, PlatformSpec, RainDensity, SoundcheckMode, SpectrumBandTarget, SpectrumGateSpec,
    StagePerspective, Waveform, WorldRect,
};
use glam::Vec2;
use kurbo::{Affine, Ellipse, Line, Rect, Stroke};
use synth_dsp::telemetry::AudioTelemetry;
use vello::peniko::Fill;
use vector_render::{
    compose_fixed_2d_studio, draw_aoi_sidescroll, palette, HeadlessGpu, Isometric2To1,
    RenderEffectsConfig, SceneComposer, SideScroll25D, SideScrollVisualState, StudioHotspotId,
    SvgLibrary, VectorGpuRenderer,
};

struct CliArgs {
    asset: String,
    anim: Option<AoiAnimState>,
    parkour_sheet: bool,
    palette: AoiPaletteId,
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
        "jump_ascend" | "jump" => Some(AoiAnimState::JumpAscend),
        "double_jump" | "double_jump_spin" => Some(AoiAnimState::DoubleJumpSpin),
        "fall" | "fall_descend" => Some(AoiAnimState::FallDescend),
        "wall_slide" => Some(AoiAnimState::WallSlide),
        "ledge_hang" => Some(AoiAnimState::LedgeHang),
        "ledge_vault" => Some(AoiAnimState::LedgeVault),
        "ladder_climb" | "ladder" => Some(AoiAnimState::LadderClimb),
        "air_dash" => Some(AoiAnimState::AirDash),
        "bass_guard" => Some(AoiAnimState::BassGuard),
        "bass_slam" => Some(AoiAnimState::BassSlam),
        _ => None,
    }
}

fn parse_palette(s: &str) -> AoiPaletteId {
    match s {
        "tokyo" | "tokyo_midnight" => AoiPaletteId::TokyoMidnight,
        "acid" | "berlin_acid" => AoiPaletteId::BerlinAcid,
        "sodium" | "sodium_industrial" => AoiPaletteId::SodiumIndustrial,
        _ => AoiPaletteId::OliveClassic,
    }
}

fn parse_args() -> CliArgs {
    let mut args = std::env::args().skip(1);
    let mut asset = "aoi".to_string();
    let mut anim = None;
    let mut parkour_sheet = false;
    let mut palette_id = AoiPaletteId::OliveClassic;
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
                    if v == "parkour" {
                        parkour_sheet = true;
                    } else {
                        anim = parse_anim(&v);
                        if anim.is_none() {
                            eprintln!("Unknown --anim '{v}', defaulting to Idle");
                        }
                    }
                }
            }
            "--palette" => {
                if let Some(v) = args.next() {
                    palette_id = parse_palette(&v);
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

    if (anim.is_some() || parkour_sheet || frames > 1) && (!width_set || !height_set) {
        let count = if parkour_sheet { 10 } else { frames };
        let cols = if parkour_sheet { 5 } else { count.min(6) as u32 };
        let rows = (count as u32).div_ceil(cols);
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
        parkour_sheet,
        palette: palette_id,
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
        *bin =
            ((1.0 - f * 0.65) * (0.55 + 0.45 * (phase + i as f32 * 0.45).sin())).clamp(0.1, 1.0);
    }
    tel.rms_level = 0.72;
    tel.peak_transient = 0.68;
    tel.sub_bass_energy = 0.78;
    tel.mid_energy = 0.62;
    tel.high_energy = 0.48;
    tel.slot_envelopes = [0.75, 0.88, 0.52, 0.64];
    tel
}

fn make_enemy(id: u64, kind: EnemyKind, pos: Vec2) -> EnemySnapshot {
    let mut e = EnemySnapshot {
        id,
        kind,
        pos,
        vel: Vec2::ZERO,
        radius: 0.7,
        hp: 80.0,
        max_hp: 100.0,
        shield: if kind == EnemyKind::SubGolemBouncer {
            85.0
        } else {
            0.0
        },
        max_shield: if kind == EnemyKind::SubGolemBouncer {
            110.0
        } else {
            0.0
        },
        gate_threshold: 32.0,
        gate_breached: false,
        poise: 50.0,
        max_poise: 100.0,
        staggered: false,
        boss_phase: match kind {
            EnemyKind::EvictionTransformerBoss => 3,
            EnemyKind::RadiatorWardenMidBoss => 2,
            _ => 0,
        },
        telegraph_ratio: 0.45,
        hit_flash: false,
        tethered_shielded: false,
    };
    if kind == EnemyKind::EvictionTransformerBoss {
        e.hp = 420.0;
        e.max_hp = 660.0;
        e.shield = 60.0;
        e.max_shield = 120.0;
        e.radius = 1.4;
    } else if kind == EnemyKind::RadiatorWardenMidBoss {
        e.hp = 210.0;
        e.max_hp = 420.0;
        e.radius = 1.25;
    }
    e
}

fn warmup_vfx(composer: &mut SceneComposer, snap: &RenderSnapshot, density: RainDensity) {
    let cfg = RenderEffectsConfig {
        bloom_intensity: 1.0,
        screen_shake: 0.0,
        rain_density: density,
    };
    let mut s = snap.clone();
    for step_idx in 0..36 {
        s.tick = snap.tick + step_idx;
        if step_idx != 18 {
            s.visual_events.clear();
        } else {
            s.visual_events = snap.visual_events.clone();
        }
        composer.update_effects(&s, cfg, 1.0 / 60.0);
    }
}

fn render_aoi_strip(
    anim: AoiAnimState,
    palette_id: AoiPaletteId,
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

    let world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
    let mut snap = world.snapshot();
    snap.player.pos = Vec2::ZERO;
    snap.player.anim_state = anim;
    snap.player.palette = palette_id;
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

        let mut cell_snap = snap.clone();
        cell_snap.enemies.clear();
        cell_snap.obstacles.clear();
        cell_snap.pylons.clear();
        cell_snap.crates.clear();
        cell_snap.pickups.clear();
        cell_snap.portal_pos = None;
        cell_snap.player.expression = pose.expression;
        cell_snap.player.is_dashing = anim == AoiAnimState::TempoDash;
        cell_snap.player.is_parrying = anim == AoiAnimState::PercParry;

        let cell_center_y_offset = cell_h * 0.25;
        let cell_origin_xform = Affine::translate((cell_x0, cell_y0 + cell_center_y_offset));

        let card = Rect::new(
            cell_x0 + 4.0,
            cell_y0 + 4.0,
            cell_x0 + cell_w - 4.0,
            cell_y0 + cell_h - 4.0,
        );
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

        base.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        base.append(c_base, Some(cell_origin_xform));
        base.pop_layer();

        emissive.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        emissive.append(c_emit, Some(cell_origin_xform));
        emissive.pop_layer();
    }

    (base, emissive)
}

fn render_parkour_contact_sheet(
    palette_id: AoiPaletteId,
    width: u32,
    height: u32,
    svg: &SvgLibrary,
) -> (vello::Scene, vello::Scene) {
    let poses_spec = [
        (AoiAnimState::JumpAscend, 8usize, 16usize, false),
        (AoiAnimState::DoubleJumpSpin, 6, 16, false),
        (AoiAnimState::FallDescend, 8, 16, false),
        (AoiAnimState::WallSlide, 8, 16, false),
        (AoiAnimState::LedgeHang, 8, 16, false),
        (AoiAnimState::LedgeVault, 10, 16, false),
        (AoiAnimState::LadderClimb, 4, 16, false),
        (AoiAnimState::AirDash, 8, 16, false),
        (AoiAnimState::BassGuard, 10, 16, true),
        (AoiAnimState::BassSlam, 14, 16, false),
    ];
    let cols = 5usize;
    let rows = 2usize;
    let cell_w = width as f64 / cols as f64;
    let cell_h = height as f64 / rows as f64;

    let mut base = vello::Scene::new();
    let mut emissive = vello::Scene::new();

    // Clean studio slate background
    base.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        palette::BG_NIGHT_SLATE,
        None,
        &Rect::new(0.0, 0.0, width as f64, height as f64),
    );

    let world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
    let mut base_snap = world.snapshot();
    base_snap.player.pos = Vec2::new(0.0, -0.9);
    base_snap.player.palette = palette_id;
    let telemetry = synthetic_audio_telemetry(0.8);

    for (idx, (state, f_idx, total, bass_guard)) in poses_spec.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cell_x0 = col as f64 * cell_w;
        let cell_y0 = row as f64 * cell_h;

        let card = Rect::new(
            cell_x0 + 5.0,
            cell_y0 + 5.0,
            cell_x0 + cell_w - 5.0,
            cell_y0 + cell_h - 5.0,
        );
        base.fill(
            Fill::NonZero,
            Affine::IDENTITY,
            palette::INK_SECONDARY,
            None,
            &card,
        );
        base.stroke(
            &Stroke::new(1.5),
            Affine::IDENTITY,
            palette::CONCRETE_BRUTAL,
            None,
            &card,
        );

        let pose = AoiRigState::sample_animation_frame(*state, *f_idx, *total);
        let cell_vp = Vec2::new(cell_w as f32, cell_h as f32);
        let cam = SideScroll25D::for_viewport(Vec2::new(0.0, 0.05), 2.95);
        let mut cell_base = vello::Scene::new();
        let mut cell_emit = vello::Scene::new();

        // Contextual reference geometry (ground line, wall edge, ledge lip, or ladder rungs)
        let ground_p = cam.project_ground(Vec2::new(0.0, -0.9), cell_vp);
        match *state {
            AoiAnimState::WallSlide => {
                let wall_x = ground_p.x - 24.0;
                cell_base.stroke(
                    &Stroke::new(3.0),
                    Affine::IDENTITY,
                    palette::CONCRETE_BRUTAL,
                    None,
                    &Line::new((wall_x, 22.0), (wall_x, cell_h - 22.0)),
                );
            }
            AoiAnimState::LedgeHang => {
                let ledge_y = ground_p.y - 108.0;
                cell_base.stroke(
                    &Stroke::new(3.5),
                    Affine::IDENTITY,
                    palette::NEON_CYAN_OSC,
                    None,
                    &Line::new((ground_p.x - 16.0, ledge_y), (cell_w - 22.0, ledge_y)),
                );
            }
            AoiAnimState::LadderClimb => {
                for r in [-14.0_f64, 14.0] {
                    cell_base.stroke(
                        &Stroke::new(2.2),
                        Affine::IDENTITY,
                        palette::CONCRETE_BRUTAL,
                        None,
                        &Line::new((ground_p.x + r, 24.0), (ground_p.x + r, cell_h - 24.0)),
                    );
                }
                for ry in (36..((cell_h as i32) - 30)).step_by(24) {
                    cell_base.stroke(
                        &Stroke::new(1.8),
                        Affine::IDENTITY,
                        palette::CONCRETE_BRUTAL,
                        None,
                        &Line::new((ground_p.x - 14.0, ry as f64), (ground_p.x + 14.0, ry as f64)),
                    );
                }
            }
            _ => {
                cell_base.stroke(
                    &Stroke::new(1.2),
                    Affine::IDENTITY,
                    palette::with_alpha(palette::NEON_CYAN_OSC, 0.35),
                    None,
                    &Line::new((18.0, ground_p.y), (cell_w - 18.0, ground_p.y)),
                );
            }
        }

        let vis_state = SideScrollVisualState {
            bass_guard_active: *bass_guard,
            bass_guard_waveform: Waveform::Sine,
            jump_trail_alpha: if matches!(
                *state,
                AoiAnimState::JumpAscend | AoiAnimState::DoubleJumpSpin | AoiAnimState::AirDash
            ) {
                0.75
            } else {
                0.0
            },
            ..Default::default()
        };

        draw_aoi_sidescroll(
            &mut cell_base,
            &mut cell_emit,
            &base_snap,
            &vis_state,
            &pose,
            &telemetry,
            cell_vp,
            cam,
            svg,
            0.5,
        );

        let origin_xform = Affine::translate((cell_x0, cell_y0));
        base.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        base.append(&cell_base, Some(origin_xform));
        base.pop_layer();

        emissive.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &card);
        emissive.append(&cell_emit, Some(origin_xform));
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
    composer.draw_world_boss_bar = true;
    let mut world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
    let mut snap = world.snapshot();
    snap.enemies.clear();
    snap.obstacles.clear();
    snap.pylons.clear();
    snap.crates.clear();
    snap.pickups.clear();
    snap.portal_pos = None;
    snap.player.pos = Vec2::new(-50.0, -50.0);
    snap.tick = 42;
    snap.clock.beat_pulse = 0.72;

    let telemetry = synthetic_audio_telemetry(1.2);
    let vp = Vec2::new(width as f32, height as f32);

    let iso = match asset {
        "enemies_sheet" => {
            snap.enemies
                .push(make_enemy(1, EnemyKind::GroundHum, Vec2::new(-4.8, 3.6)));
            snap.enemies
                .push(make_enemy(2, EnemyKind::StaticGlitch, Vec2::new(-2.4, 1.8)));
            let mut ng_closed = make_enemy(3, EnemyKind::NoiseGateTurret, Vec2::new(0.0, 0.0));
            ng_closed.gate_breached = false;
            snap.enemies.push(ng_closed);
            let mut ng_open = make_enemy(4, EnemyKind::NoiseGateTurret, Vec2::new(2.2, -1.8));
            ng_open.gate_breached = true;
            snap.enemies.push(ng_open);
            snap.enemies
                .push(make_enemy(5, EnemyKind::SubGolemBouncer, Vec2::new(4.8, -3.6)));
            Isometric2To1::new(Vec2::ZERO, (height as f32 / 720.0) * 1.15, 44.0)
        }
        "new_enemies" => {
            snap.zone = Act1ZoneId::Stage6RelayPerimeter;
            snap.enemies
                .push(make_enemy(1, EnemyKind::HiPassDrone, Vec2::new(-4.2, 3.2)));
            snap.enemies
                .push(make_enemy(2, EnemyKind::FeedbackSwarmer, Vec2::new(-1.4, 1.1)));
            let linker_pos = Vec2::new(1.6, -1.2);
            snap.enemies.push(make_enemy(3, EnemyKind::PhaseLinker, linker_pos));
            let mut cap = make_enemy(4, EnemyKind::CapacitorTower, Vec2::new(4.5, -3.4));
            cap.tethered_shielded = true;
            snap.enemies.push(cap);
            snap.phase_tethers.push(PhaseTetherSnapshot {
                from: linker_pos,
                to: Vec2::new(-1.4, 1.1),
            });
            Isometric2To1::new(Vec2::new(0.0, -0.4), (height as f32 / 720.0) * 1.25, 44.0)
        }
        "radiator_warden" => {
            snap.zone = Act1ZoneId::Stage4BoilerMidBoss;
            snap.enemies.push(make_enemy(
                1,
                EnemyKind::RadiatorWardenMidBoss,
                Vec2::new(0.0, 0.2),
            ));
            snap.hazards.push(HazardSnapshot {
                id: 1,
                kind: HazardKind::SteamWave,
                origin: Vec2::new(0.0, 0.2),
                pos: Vec2::new(0.0, 0.2),
                radius: 3.1,
                parried: false,
                age_norm: 0.35,
            });
            snap.visual_events.push(VisualEvent::ParticleBurst {
                pos: Vec2::new(0.0, 0.2),
                color: [255, 158, 44, 255],
                count: 18,
                speed: 5.5,
            });
            Isometric2To1::new(Vec2::new(0.0, -1.0), (height as f32 / 720.0) * 1.45, 44.0)
        }
        "ground_hum" => {
            snap.enemies
                .push(make_enemy(1, EnemyKind::GroundHum, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 2.2, 44.0)
        }
        "static_glitch" => {
            snap.enemies
                .push(make_enemy(1, EnemyKind::StaticGlitch, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 2.2, 44.0)
        }
        "noise_gate" => {
            let mut closed = make_enemy(1, EnemyKind::NoiseGateTurret, Vec2::new(-1.5, 1.5));
            closed.gate_breached = false;
            let mut open = make_enemy(2, EnemyKind::NoiseGateTurret, Vec2::new(1.5, -1.5));
            open.gate_breached = true;
            snap.enemies.push(closed);
            snap.enemies.push(open);
            Isometric2To1::new(Vec2::new(0.0, -0.5), (height as f32 / 720.0) * 1.8, 44.0)
        }
        "sub_golem" => {
            snap.enemies
                .push(make_enemy(1, EnemyKind::SubGolemBouncer, Vec2::ZERO));
            Isometric2To1::new(Vec2::new(0.0, -0.8), (height as f32 / 720.0) * 1.8, 44.0)
        }
        "eviction_boss" => {
            snap.zone = Act1ZoneId::Stage8SubstationBoss;
            snap.enemies
                .push(make_enemy(1, EnemyKind::EvictionTransformerBoss, Vec2::ZERO));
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

    warmup_vfx(&mut composer, &snap, RainDensity::Medium);
    let (b, e) = composer.compose_with_camera(&snap, &aoi_pose, &telemetry, vp, iso, svg);
    (b.clone(), e.clone())
}

fn render_full_scene(
    asset: &str,
    palette_id: AoiPaletteId,
    width: u32,
    height: u32,
    svg: &SvgLibrary,
) -> (vello::Scene, vello::Scene) {
    let mut composer = SceneComposer::new();
    composer.draw_world_boss_bar = true;
    let vp = Vec2::new(width as f32, height as f32);
    let telemetry = synthetic_audio_telemetry(1.4);

    match asset {
        "wg_hub" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::NeukoellnWgStudio);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.palette = palette_id;
            snap.soundcheck_mode = SoundcheckMode::NoiseGate;
            let mut rig = AoiRigState::new();
            let aoi_pose = rig.update(
                snap.player.anim_state,
                snap.player.expression,
                snap.player.vel,
                snap.player.aim_dir,
                snap.clock.beat_pulse,
                1.0 / 120.0,
            );
            warmup_vfx(&mut composer, &snap, RainDensity::Medium);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "spaeti_street" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
            let _ = world.step(&SimInput {
                move_vec: Vec2::new(1.0, 0.2),
                aim_world: Vec2::new(4.0, -1.0),
                ..Default::default()
            });
            let mut snap = world.snapshot();
            snap.player.palette = palette_id;
            snap.clock.beat_pulse = 0.78;
            warmup_vfx(&mut composer, &snap, RainDensity::High);
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Run, 4, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "stage3_hinterhof" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::Stage3AltbauHinterhof);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::new(-3.4, 1.5);
            snap.player.palette = palette_id;
            snap.clock.beat_pulse = 0.75;
            snap.obstacles = vec![
                ArenaObstacle {
                    id: 1,
                    pos: Vec2::new(-1.8, -1.5),
                    radius: 0.72,
                    kind: ObstacleKind::ConcretePillar,
                },
                ArenaObstacle {
                    id: 2,
                    pos: Vec2::new(2.2, 2.0),
                    radius: 0.72,
                    kind: ObstacleKind::ConcretePillar,
                },
            ];
            snap.pylons = vec![VoltagePylon {
                id: 1,
                pos: Vec2::new(0.2, 0.2),
                charge: 1.0,
                cooldown_ticks: 0,
            }];
            snap.crates = vec![SupplyCrate {
                id: 1,
                pos: Vec2::new(-4.5, -2.5),
                hp: 30.0,
                drop: SupplyDropKind::CryoHeatVent,
            }];
            snap.pickups = vec![
                PickupSnapshot {
                    id: 1,
                    pos: Vec2::new(-2.0, 3.0),
                    kind: PickupKind::SignalShards(15),
                    label: "+15 SHARDS".to_string(),
                },
                PickupSnapshot {
                    id: 2,
                    pos: Vec2::new(1.5, 3.2),
                    kind: PickupKind::BatteryHp(25.0),
                    label: "+25 HP".to_string(),
                },
            ];
            snap.enemies.push(make_enemy(
                10,
                EnemyKind::NoiseGateTurret,
                Vec2::new(3.8, -1.6),
            ));
            snap.visual_events.push(VisualEvent::EmpRing {
                pos: Vec2::new(0.2, 0.2),
                radius: 3.4,
                color: [0, 245, 212, 255],
            });
            warmup_vfx(&mut composer, &snap, RainDensity::Medium);
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::LeadSlash, 5, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "stage5_ubahn" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::Stage5UBahnTunnel);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::new(-3.2, -2.0);
            snap.player.palette = palette_id;
            snap.clock.beat_pulse = 0.8;
            snap.rail_surge = Some(RailSurgeSnapshot {
                active: true,
                telegraphing: false,
                y_min: 0.4,
                y_max: 2.2,
            });
            snap.obstacles = vec![ArenaObstacle {
                id: 1,
                pos: Vec2::new(-0.8, -1.5),
                radius: 0.72,
                kind: ObstacleKind::UBahnBeam,
            }];
            snap.enemies = vec![
                make_enemy(21, EnemyKind::HiPassDrone, Vec2::new(2.2, -2.4)),
                make_enemy(22, EnemyKind::FeedbackSwarmer, Vec2::new(3.4, 2.8)),
                make_enemy(23, EnemyKind::StaticGlitch, Vec2::new(4.8, -0.5)),
            ];
            snap.hazards.push(HazardSnapshot {
                id: 1,
                kind: HazardKind::HiPassDart,
                origin: Vec2::new(2.2, -2.4),
                pos: Vec2::new(-0.6, -2.1),
                radius: 0.35,
                parried: false,
                age_norm: 0.25,
            });
            warmup_vfx(&mut composer, &snap, RainDensity::Medium);
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::Run, 3, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "stage8_boss" => {
            let mut world = GameWorld::with_zone(Act1ZoneId::Stage8SubstationBoss);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::new(-4.5, 2.8);
            snap.player.aim_dir = Vec2::new(0.85, -0.5).normalize();
            snap.player.palette = palette_id;
            snap.clock.beat_pulse = 0.88;
            snap.enemies = vec![
                make_enemy(1, EnemyKind::EvictionTransformerBoss, Vec2::new(0.0, -0.4)),
                make_enemy(2, EnemyKind::CapacitorTower, Vec2::new(-6.2, -4.2)),
                make_enemy(3, EnemyKind::CapacitorTower, Vec2::new(6.2, -4.2)),
                make_enemy(4, EnemyKind::CapacitorTower, Vec2::new(-6.2, 4.2)),
                make_enemy(5, EnemyKind::CapacitorTower, Vec2::new(6.2, 4.2)),
            ];
            snap.visual_events = vec![
                VisualEvent::ParticleBurst {
                    pos: Vec2::new(0.0, -0.4),
                    color: [255, 42, 133, 255],
                    count: 24,
                    speed: 6.5,
                },
                VisualEvent::BeatRing {
                    color: [0, 245, 212, 255],
                    radius: 3.0,
                },
            ];
            warmup_vfx(&mut composer, &snap, RainDensity::High);
            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::SubSlam, 6, 12);
            let (b, e) = composer.compose(&snap, &aoi_pose, &telemetry, vp, svg);
            (b.clone(), e.clone())
        }
        "studio_2d" => {
            let mut base = vello::Scene::new();
            let mut emissive = vello::Scene::new();
            compose_fixed_2d_studio(
                &mut base,
                &mut emissive,
                vp,
                1,
                Some(StudioHotspotId::LeadSynth),
                None,
                [true, true, true, true, false, false, false, false],
                &telemetry,
                0.25,
                1.4,
                palette_id,
            );
            (base, emissive)
        }
        "sidescroll_vista" => {
            let reg = LevelRegistry::load_from_disk_or_embedded();
            let mut lvl = reg.levels[0].1.clone();
            lvl.display_name = "Neukölln Viaduct Vista".to_string();
            lvl.perspective = StagePerspective::SideScroll25D;
            lvl.parallax_theme = ParallaxTheme::NeukoellnRain;
            lvl.platforms = vec![
                PlatformSpec {
                    rect: WorldRect::new([-16.0, -5.0], [-2.2, 0.0]),
                    kind: PlatformKind::SolidBlock,
                    depth_z: 0.6,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([3.8, -5.0], [16.0, 0.0]),
                    kind: PlatformKind::SolidBlock,
                    depth_z: 0.6,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([9.2, 0.0], [16.0, 9.5]),
                    kind: PlatformKind::SolidBlock,
                    depth_z: 0.85,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([5.0, 2.4], [8.2, 2.75]),
                    kind: PlatformKind::OneWayLedge,
                    depth_z: 0.4,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([6.2, 5.2], [9.2, 5.75]),
                    kind: PlatformKind::SolidBlock,
                    depth_z: 0.5,
                    ..Default::default()
                },
            ];
            lvl.ladders = vec![LadderSpec {
                x: 8.65,
                y_min: 0.0,
                y_max: 5.2,
                width: 0.85,
            }];
            lvl.beat_platforms = vec![BeatPlatformSpec {
                rect: WorldRect::new([-8.8, 0.0], [-6.6, 0.55]),
                kind: BeatPlatformKind::KickPiston,
                active_beats_mask: 0b1111,
                subdivision: BeatSubdiv::Quarter,
                piston_lift: 1.5,
                one_way: false,
            }];
            lvl.pad_zones = vec![PadZoneSpec {
                rect: WorldRect::new([-2.2, -0.34], [3.8, 0.04]),
                kind: PadZoneKind::HarmonicBridge,
                lift_force: 18.0,
                min_cutoff_hz: 0.0,
            }];
            lvl.spectrum_gates = vec![SpectrumGateSpec {
                rect: WorldRect::new([6.8, 5.75], [7.35, 9.2]),
                target_band: SpectrumBandTarget::High,
                min_threshold: 0.4,
                max_threshold: None,
                sustain_secs: 0.5,
                stay_open_once_breached: true,
                label: "HIGH".to_string(),
            }];

            let mut world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::new(-0.1, 2.05);
            snap.player.anim_state = AoiAnimState::JumpAscend;
            snap.player.palette = palette_id;
            snap.clock.beat_pulse = 0.82;
            snap.spectrum.channel_active = [true, true, true, true, false, false, false, false];
            snap.spectrum.high = 0.31;
            snap.enemies = vec![
                make_enemy(1, EnemyKind::GroundHum, Vec2::new(-11.2, 0.0)),
                make_enemy(2, EnemyKind::HiPassDrone, Vec2::new(5.6, 0.9)),
            ];
            snap.pickups = vec![PickupSnapshot {
                id: 1,
                pos: Vec2::new(6.6, 2.9),
                kind: PickupKind::SignalShards(10),
                label: "+10".to_string(),
            }];

            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::JumpAscend, 8, 16);
            let cam = SideScroll25D::for_viewport(Vec2::new(0.4, 2.2), 0.94);
            let state = SideScrollVisualState {
                scale: lvl.scale,
                beat_platform_active: vec![true],
                beat_platform_lifts: vec![1.25],
                gate_breach_progress: vec![0.74],
                gate_open: vec![false],
                jump_trail_alpha: 1.0,
                drum_flashes: [0.25, 0.45, 0.6],
                time_secs: 1.8,
                ..Default::default()
            };
            let (b, e) = composer.compose_sidescroll_level(
                &lvl, &snap, &state, &aoi_pose, &telemetry, vp, cam, svg,
            );
            (b.clone(), e.clone())
        }
        "anechoic_chamber" => {
            let reg = LevelRegistry::load_from_disk_or_embedded();
            let mut lvl = reg.levels[0].1.clone();
            lvl.display_name = "Anechoic Chamber".to_string();
            lvl.perspective = StagePerspective::SideScroll25D;
            lvl.parallax_theme = ParallaxTheme::AnechoicVoid;
            lvl.platforms = vec![
                PlatformSpec {
                    rect: WorldRect::new([-15.0, -3.5], [15.0, 0.0]),
                    kind: PlatformKind::SolidBlock,
                    depth_z: 0.65,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([-9.5, 2.2], [-5.5, 2.6]),
                    kind: PlatformKind::OneWayLedge,
                    depth_z: 0.4,
                    ..Default::default()
                },
                PlatformSpec {
                    rect: WorldRect::new([5.5, 2.2], [9.5, 2.6]),
                    kind: PlatformKind::OneWayLedge,
                    depth_z: 0.4,
                    ..Default::default()
                },
            ];

            let mut world = GameWorld::with_zone(Act1ZoneId::AnechoicChamber);
            let _ = world.step(&SimInput::default());
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::new(-2.4, 0.0);
            snap.player.anim_state = AoiAnimState::BassGuard;
            snap.player.palette = palette_id;
            snap.soundcheck_mode = SoundcheckMode::Shielded;
            snap.spectrum.low = 0.72;
            snap.spectrum.mid = 0.80;
            snap.spectrum.high = 0.66;
            snap.spectrum.mix_state = SpectralMixState::MasteredFlow;
            let mut dummy = make_enemy(1, EnemyKind::SoundcheckDummy, Vec2::new(3.6, 0.0));
            dummy.shield = 75.0;
            dummy.max_shield = 100.0;
            snap.enemies = vec![dummy];

            let aoi_pose = AoiRigState::sample_animation_frame(AoiAnimState::BassGuard, 8, 16);
            let cam = SideScroll25D::for_viewport(Vec2::new(0.2, 2.3), 0.96);
            let state = SideScrollVisualState {
                scale: lvl.scale,
                bass_guard_active: true,
                bass_guard_waveform: Waveform::Sine,
                time_secs: 1.0,
                ..Default::default()
            };
            let (b, e) = composer.compose_sidescroll_level(
                &lvl, &snap, &state, &aoi_pose, &telemetry, vp, cam, svg,
            );
            (b.clone(), e.clone())
        }
        _ => {
            // Rich combat_scene showcase in Stage7SwitchyardGauntlet
            let mut world = GameWorld::with_zone(Act1ZoneId::Stage7SwitchyardGauntlet);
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
            snap.player.palette = palette_id;
            snap.player.voice_heat = 64.0;
            snap.clock.beat_pulse = 0.85;

            snap.enemies.clear();
            snap.enemies
                .push(make_enemy(101, EnemyKind::GroundHum, Vec2::new(1.5, -2.5)));
            snap.enemies
                .push(make_enemy(102, EnemyKind::StaticGlitch, Vec2::new(2.2, 2.4)));
            let mut ng = make_enemy(103, EnemyKind::NoiseGateTurret, Vec2::new(4.8, -1.8));
            ng.gate_breached = true;
            snap.enemies.push(ng);
            let mut golem = make_enemy(104, EnemyKind::SubGolemBouncer, Vec2::new(5.6, 1.8));
            golem.tethered_shielded = true;
            snap.enemies.push(golem);
            snap.enemies
                .push(make_enemy(105, EnemyKind::PhaseLinker, Vec2::new(6.8, -0.2)));
            snap.phase_tethers.push(PhaseTetherSnapshot {
                from: Vec2::new(6.8, -0.2),
                to: Vec2::new(5.6, 1.8),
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
            snap.visual_events = vec![
                VisualEvent::ParticleBurst {
                    pos: Vec2::new(2.2, 2.4),
                    color: [255, 42, 133, 255],
                    count: 20,
                    speed: 6.0,
                },
                VisualEvent::BeatRing {
                    color: [0, 245, 212, 255],
                    radius: 2.4,
                },
            ];

            warmup_vfx(&mut composer, &snap, RainDensity::High);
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
        if cli.parkour_sheet {
            render_parkour_contact_sheet(cli.palette, cli.width, cli.height, &svg)
        } else {
            let anim = cli.anim.unwrap_or(AoiAnimState::Idle);
            if cli.frames > 1 || cli.anim.is_some() {
                render_aoi_strip(anim, cli.palette, cli.frames, cli.width, cli.height, &svg)
            } else {
            let mut composer = SceneComposer::new();
            let world = GameWorld::with_zone(Act1ZoneId::Stage1SpaetiRain);
            let mut snap = world.snapshot();
            snap.player.pos = Vec2::ZERO;
            snap.player.palette = cli.palette;
            snap.player.voice_heat = 52.0;
            snap.clock.beat_pulse = 0.75;
            let pose = AoiRigState::sample_animation_frame(AoiAnimState::Idle, 4, 12);
            let telemetry = synthetic_audio_telemetry(0.5);
            let vp = Vec2::new(cli.width as f32, cli.height as f32);
            let iso = Isometric2To1::new(
                Vec2::new(0.0, -0.8),
                (cli.height as f32 / 720.0) * 1.9,
                44.0,
            );
            let (b, e) = composer.compose_with_camera(&snap, &pose, &telemetry, vp, iso, &svg);
            let mut b_clone = b.clone();
            let mut e_clone = e.clone();
            let center = iso.project_ground(Vec2::ZERO, vp);
            let ring = Ellipse::new(
                center,
                (64.0 * iso.zoom as f64, 32.0 * iso.zoom as f64),
                0.0,
            );
            b_clone.stroke(
                &Stroke::new(2.5),
                Affine::IDENTITY,
                palette::NEON_CYAN_OSC,
                None,
                &ring,
            );
            e_clone.stroke(
                &Stroke::new(3.0),
                Affine::IDENTITY,
                palette::NEON_CYAN_OSC,
                None,
                &ring,
            );
                (b_clone, e_clone)
            }
        }
    } else if matches!(
        cli.asset.as_str(),
        "ground_hum"
            | "static_glitch"
            | "noise_gate"
            | "sub_golem"
            | "eviction_boss"
            | "enemies_sheet"
            | "new_enemies"
            | "radiator_warden"
    ) {
        render_single_enemy_or_sheet(&cli.asset, cli.width, cli.height, &svg)
    } else {
        render_full_scene(&cli.asset, cli.palette, cli.width, cli.height, &svg)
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
