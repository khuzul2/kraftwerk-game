//! Lock-free audio command messages emitted by `engine_core` for `synth_dsp`.

use game_data::{DarkScale, DrumInstrument, PatchCartridge};

/// Non-pitched tactile sound effects triggered by gameplay events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxKind {
    Dash,
    ParrySuccess,
    ShieldBreak,
    GateBreach,
    EnemyDown,
    PlayerHit,
    DropOverload,
    PickupCartridge,
    ZoneClear,
    PylonEmp,
    CrateBreak,
    UpgradeBuy,
    RankFanfare,
    MidBossPhase,
}

/// Commands pushed from the deterministic 120 Hz simulation to the real-time audio engine.
#[derive(Debug, Clone)]
pub enum AudioCommand {
    TriggerNote {
        slot: usize,
        hz: f32,
        velocity: f32,
        accent: bool,
        slide: bool,
        gate_secs: f32,
    },
    TriggerDrum {
        instrument: DrumInstrument,
        velocity: f32,
    },
    UpdatePatch {
        slot: usize,
        patch: Box<PatchCartridge>,
    },
    SetZoneMusic {
        bpm: f32,
        root_midi: u8,
        scale: DarkScale,
        intensity: f32,
        half_time: bool,
    },
    BackingPulse {
        beat_in_bar: u8,
        is_half_time: bool,
    },
    SetPauseMuffle(bool),
    SetAmbience {
        active: bool,
        rain_level: f32,
    },
    SetChannelActive {
        channel: u8,
        active: bool,
    },
    SetChannelMask(u8),
    SfxEvent(SfxKind),
}
