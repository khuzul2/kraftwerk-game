//! Bridge translating deterministic `engine_core::AudioCommand` events into
//! allocation-free, `Copy` `synth_dsp::DspMessage` commands.

use engine_core::{AudioCommand, GameWorld, SfxKind};
use game_data::Act1ZoneId;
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
        Act1ZoneId::EvictionTransformerBoss => 1.0,
        Act1ZoneId::TransformerYardRun2 => 0.8,
        Act1ZoneId::SpaetiAlleyRun1 => 0.65,
        _ => 0.35,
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
