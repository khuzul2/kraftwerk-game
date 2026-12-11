//! Bridge translating deterministic `engine_core::AudioCommand` events and user settings
//! into allocation-free, `Copy` `synth_dsp::DspMessage` commands.

use engine_core::{AudioCommand, GameWorld, SfxKind};
use game_data::{Act1ZoneId, GameSettings, LevelDefinition, RainDensity};
use synth_dsp::{AudioHandle, DspMessage, DspSfx, SlotSynthParams};

/// Converts an `engine_core::SfxKind` into a `synth_dsp::DspSfx`.
#[inline]
pub fn sfx_to_dsp(kind: SfxKind) -> DspSfx {
    match kind {
        SfxKind::Dash => DspSfx::Dash,
        SfxKind::ParrySuccess => DspSfx::ParrySuccess,
        SfxKind::ShieldBreak => DspSfx::ShieldBreak,
        SfxKind::GateBreach => DspSfx::GateBreach,
        SfxKind::EnemyDown => DspSfx::EnemyDown,
        SfxKind::PlayerHit => DspSfx::PlayerHit,
        SfxKind::DropOverload => DspSfx::DropOverload,
        SfxKind::PickupCartridge => DspSfx::PickupCartridge,
        SfxKind::ZoneClear => DspSfx::ZoneClear,
        SfxKind::PylonEmp => DspSfx::PylonEmp,
        SfxKind::CrateBreak => DspSfx::CrateBreak,
        SfxKind::UpgradeBuy => DspSfx::UpgradeBuy,
        SfxKind::RankFanfare => DspSfx::RankFanfare,
        SfxKind::MidBossPhase => DspSfx::MidBossPhase,
    }
}

/// Converts an `engine_core::AudioCommand` into a `Copy` `synth_dsp::DspMessage`
/// on the main thread (extracting `SlotSynthParams` from any `PatchCartridge`).
///
/// Returns `None` only if a slot index is outside `0..4`.
pub fn command_to_dsp_message(cmd: &AudioCommand) -> Option<DspMessage> {
    match cmd {
        AudioCommand::TriggerNote {
            slot,
            hz,
            velocity,
            accent,
            slide,
            gate_secs,
        } => {
            if *slot >= 4 {
                return None;
            }
            Some(DspMessage::TriggerNote {
                slot: *slot as u8,
                hz: *hz,
                velocity: *velocity,
                accent: *accent,
                slide: *slide,
                gate_secs: *gate_secs,
            })
        }
        AudioCommand::TriggerDrum {
            instrument,
            velocity,
        } => Some(DspMessage::TriggerDrum {
            instrument: *instrument,
            velocity: *velocity,
        }),
        AudioCommand::UpdatePatch { slot, patch } => {
            if *slot >= 4 {
                return None;
            }
            Some(DspMessage::UpdateSlotParams {
                slot: *slot as u8,
                params: SlotSynthParams::from_patch(patch),
            })
        }
        AudioCommand::SetZoneMusic {
            bpm,
            root_midi,
            scale,
            intensity,
            half_time,
        } => Some(DspMessage::SetZoneMusic {
            bpm: *bpm,
            root_midi: *root_midi,
            scale: *scale,
            intensity: *intensity,
            half_time: *half_time,
        }),
        AudioCommand::BackingPulse {
            beat_in_bar,
            is_half_time,
        } => Some(DspMessage::BackingPulse {
            beat_in_bar: *beat_in_bar,
            is_half_time: *is_half_time,
        }),
        AudioCommand::SetPauseMuffle(muffled) => Some(DspMessage::SetPauseMuffle(*muffled)),
        AudioCommand::SetAmbience { active, rain_level } => Some(DspMessage::SetAmbience {
            active: *active,
            rain_level: *rain_level,
        }),
        AudioCommand::SetChannelActive { channel, active } => Some(DspMessage::SetChannelActive {
            channel: *channel,
            active: *active,
        }),
        AudioCommand::SetChannelMask(mask) => Some(DspMessage::SetChannelMask(*mask)),
        AudioCommand::SfxEvent(kind) => Some(DspMessage::Sfx(sfx_to_dsp(*kind))),
    }
}

/// Pushes a batch of simulation `AudioCommand`s into the lock-free `rtrb` audio queue.
pub fn dispatch_audio_commands(commands: &[AudioCommand], audio: &mut AudioHandle) {
    for cmd in commands {
        if let Some(msg) = command_to_dsp_message(cmd) {
            let _ = audio.send(msg);
        }
    }
}

/// Returns the canonical music intensity for an Act I zone.
#[inline]
pub fn zone_music_intensity(zone: Act1ZoneId) -> f32 {
    match zone {
        Act1ZoneId::NeukoellnWgStudio
        | Act1ZoneId::AnechoicChamber
        | Act1ZoneId::Act1Victory => 0.25,
        Act1ZoneId::Stage1SpaetiRain => 0.55,
        Act1ZoneId::Stage2BackAlley => 0.65,
        Act1ZoneId::Stage3AltbauHinterhof => 0.72,
        Act1ZoneId::Stage4BoilerMidBoss => 0.88,
        Act1ZoneId::Stage5UBahnTunnel => 0.78,
        Act1ZoneId::Stage6RelayPerimeter => 0.85,
        Act1ZoneId::Stage7SwitchyardGauntlet => 0.92,
        Act1ZoneId::Stage8SubstationBoss | Act1ZoneId::BSideKottiUnderground => 1.0,
    }
}

/// Returns the settings multiplier (`0.35`, `0.65`, `1.0`) for Berlin rain ambience density.
#[inline]
pub fn rain_density_scale(density: RainDensity) -> f32 {
    match density {
        RainDensity::Low => 0.35,
        RainDensity::Medium => 0.65,
        RainDensity::High => 1.0,
    }
}

/// Pushes all 4 active Portable Rack slot patches plus the current zone's BPM / Dark Scale
/// transport profile to the live DSP engine. Call on startup, audio backend switch,
/// or patch swap.
pub fn sync_rack_to_audio(world: &GameWorld, audio: &mut AudioHandle) {
    for slot in 0..4 {
        if let Some(patch) = world.slot_patch(slot) {
            audio.update_patch(slot, patch);
        }
    }
    let zone = world.zone();
    let snap = world.snapshot();
    let music_zone = if zone == Act1ZoneId::NeukoellnWgStudio && !snap.is_custom_level {
        snap.studio_audition_stage
    } else {
        zone
    };
    let (bpm, root_midi, scale) = if let Some(lvl) = world.level_registry().level_for_zone(music_zone)
    {
        (lvl.bpm, lvl.root_midi, lvl.scale)
    } else {
        let p = music_zone.audio_profile();
        (p.bpm, p.root_midi, p.scale)
    };
    let _ = audio.send(DspMessage::SetZoneMusic {
        bpm,
        root_midi,
        scale,
        intensity: zone_music_intensity(zone),
        half_time: world.clock().is_half_time(),
    });
    let _ = audio.send(DspMessage::SetChannelMask(world.channel_mask()));
}

/// Pushes a custom standalone `LevelDefinition`'s BPM, Dark Scale, and rain ambience to `synth_dsp`.
pub fn sync_custom_level_audio(
    level: &LevelDefinition,
    settings: &GameSettings,
    half_time: bool,
    audio: &mut AudioHandle,
) {
    let intensity = if level.waves.is_empty() { 0.25 } else { 0.85 };
    let _ = audio.send(DspMessage::SetZoneMusic {
        bpm: level.bpm,
        root_midi: level.root_midi,
        scale: level.scale,
        intensity,
        half_time,
    });
    let rain_level = (level.rain_level * rain_density_scale(settings.rain_density)).clamp(0.0, 1.0);
    let _ = audio.send(DspMessage::SetAmbience {
        active: rain_level > 0.005,
        rain_level,
    });
}

/// Returns `true` for rainy outdoor / studio-window zones where Berlin rain ambience is audible.
#[inline]
pub fn zone_has_rain_ambience(zone: Act1ZoneId) -> bool {
    matches!(
        zone,
        Act1ZoneId::NeukoellnWgStudio
            | Act1ZoneId::Stage1SpaetiRain
            | Act1ZoneId::Stage2BackAlley
            | Act1ZoneId::Stage3AltbauHinterhof
    )
}

/// Synchronizes 4-bus mixer volumes and zone-gated Berlin rain ambience smoothly into `synth_dsp`.
pub fn sync_settings_to_audio(settings: &GameSettings, zone: Act1ZoneId, audio: &mut AudioHandle) {
    let _ = audio.send(DspMessage::SetMixVolumes {
        master: settings.master_vol,
        synth: settings.synth_vol,
        music: settings.music_vol,
        sfx: settings.sfx_vol,
    });
    let active = zone_has_rain_ambience(zone);
    let rain_level = if active {
        rain_density_scale(settings.rain_density)
    } else {
        0.0
    };
    let _ = audio.send(DspMessage::SetAmbience { active, rain_level });
}

/// Synchronizes 4-bus mixer volumes, level-defined rain ambience, and custom level music if active.
pub fn sync_settings_for_world(
    settings: &GameSettings,
    world: &GameWorld,
    custom_level: Option<&LevelDefinition>,
    audio: &mut AudioHandle,
) {
    let _ = audio.send(DspMessage::SetMixVolumes {
        master: settings.master_vol,
        synth: settings.synth_vol,
        music: settings.music_vol,
        sfx: settings.sfx_vol,
    });
    let snap = world.snapshot();
    if snap.is_custom_level {
        if let Some(lvl) = custom_level {
            sync_custom_level_audio(lvl, settings, world.clock().is_half_time(), audio);
            return;
        }
    }
    let zone = world.zone();
    if let Some(lvl) = world.level_registry().level_for_zone(zone) {
        let rain_level =
            (lvl.rain_level * rain_density_scale(settings.rain_density)).clamp(0.0, 1.0);
        let _ = audio.send(DspMessage::SetAmbience {
            active: rain_level > 0.005,
            rain_level,
        });
    } else {
        sync_settings_to_audio(settings, zone, audio);
    }
}
