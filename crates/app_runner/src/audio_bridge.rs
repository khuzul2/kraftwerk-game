//! Bridge translating deterministic `engine_core::AudioCommand` events and user settings
//! into allocation-free, `Copy` `synth_dsp::DspMessage` commands.

use engine_core::{AudioCommand, GameWorld, SfxKind};
use game_data::{Act1ZoneId, GameSettings, RainDensity};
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
        Act1ZoneId::NeukoellnWgStudio | Act1ZoneId::Act1Victory => 0.25,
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

/// Pushes all 4 active Portable Rack slot patches plus the current zone's BPM / Dark Scale
/// transport profile to the live DSP engine. Call on startup, audio backend switch,
/// or active bank/patch swap.
pub fn sync_rack_to_audio(world: &GameWorld, audio: &mut AudioHandle) {
    for slot in 0..4 {
        if let Some(patch) = world.slot_patch(slot) {
            audio.update_patch(slot, patch);
        }
    }
    let zone = world.zone();
    let profile = zone.audio_profile();
    let _ = audio.send(DspMessage::SetZoneMusic {
        bpm: profile.bpm,
        root_midi: profile.root_midi,
        scale: profile.scale,
        intensity: zone_music_intensity(zone),
        half_time: world.clock().is_half_time(),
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
        match settings.rain_density {
            RainDensity::Low => 0.35,
            RainDensity::Medium => 0.65,
            RainDensity::High => 1.0,
        }
    } else {
        0.0
    };
    let _ = audio.send(DspMessage::SetAmbience { active, rain_level });
}
