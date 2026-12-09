//! Integration test verifying strict zero-allocation / zero-deallocation behavior
//! inside `SynthEngineCore::process_block` using a custom `#[global_allocator]`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use game_data::{DarkScale, PatchCartridge};
use synth_dsp::{AudioTelemetry, DspMessage, DspSfx, SlotSynthParams, SynthEngineCore};

static COUNTING_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static REALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING_ACTIVE.load(Ordering::Relaxed) {
            DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING_ACTIVE.load(Ordering::Relaxed) {
            REALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn process_block_performs_zero_allocations_and_zero_deallocations() {
    // 1. Pre-initialize everything outside the real-time window
    let mut engine = SynthEngineCore::new(48_000.0);
    let (mut tx, mut rx) = rtrb::RingBuffer::<DspMessage>::new(1024);
    let (mut telem_in, mut telem_out) = triple_buffer::triple_buffer(&AudioTelemetry::default());

    let starters = PatchCartridge::starter_cartridges();
    let slot_params: [SlotSynthParams; 4] = [
        SlotSynthParams::from_patch(&starters[0]),
        SlotSynthParams::from_patch(&starters[1]),
        SlotSynthParams::from_patch(&starters[2]),
        SlotSynthParams::from_patch(&starters[3]),
    ];
    let alt_params = SlotSynthParams::from_patch(&starters[4]);

    let mut interleaved_stereo = [0.0_f32; 128 * 2];

    let all_sfx = [
        DspSfx::Dash,
        DspSfx::ParrySuccess,
        DspSfx::ShieldBreak,
        DspSfx::GateBreach,
        DspSfx::EnemyDown,
        DspSfx::PlayerHit,
        DspSfx::DropOverload,
        DspSfx::PickupCartridge,
        DspSfx::ZoneClear,
    ];

    // 2. Reset counters & activate strict zero-alloc gate
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    DEALLOC_COUNT.store(0, Ordering::SeqCst);
    REALLOC_COUNT.store(0, Ordering::SeqCst);
    COUNTING_ACTIVE.store(true, Ordering::SeqCst);

    for (slot, &params) in slot_params.iter().enumerate() {
        let _ = tx.push(DspMessage::UpdateSlotParams {
            slot: slot as u8,
            params,
        });
    }
    let _ = tx.push(DspMessage::SetZoneMusic {
        bpm: 128.0,
        root_midi: 45,
        scale: DarkScale::Hirajoshi,
        intensity: 0.85,
        half_time: false,
    });

    // 3. Render 200 consecutive 128-sample blocks (100 full 256-sample FFT telemetry frames)
    for block in 0..200u32 {
        if block % 8 == 0 {
            let beat = ((block / 8) % 4) as u8;
            let _ = tx.push(DspMessage::BackingPulse {
                beat_in_bar: beat,
                is_half_time: block >= 120,
            });
        }
        if block % 4 == 0 {
            let slot = ((block / 4) % 4) as u8;
            let hz = match slot {
                0 => 55.0,
                1 => 220.0 + (block % 5) as f32 * 55.0,
                2 => 164.81,
                _ => 440.0,
            };
            let _ = tx.push(DspMessage::TriggerNote {
                slot,
                hz,
                velocity: 0.95,
                accent: block % 8 == 0,
                slide: block % 8 == 4,
                gate_secs: 0.18,
            });
        }
        if block == 64 {
            let _ = tx.push(DspMessage::UpdateSlotParams {
                slot: 1,
                params: alt_params,
            });
            let _ = tx.push(DspMessage::SetMasterVolume(0.9));
        }
        if block % 20 == 0 {
            let sfx = all_sfx[((block / 20) as usize) % all_sfx.len()];
            let _ = tx.push(DspMessage::Sfx(sfx));
        }

        engine.process_block(&mut interleaved_stereo, 2, &mut rx, &mut telem_in);
    }

    // 4. Snapshot counters and disable gate before asserting
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    let deallocs = DEALLOC_COUNT.load(Ordering::SeqCst);
    let reallocs = REALLOC_COUNT.load(Ordering::SeqCst);
    COUNTING_ACTIVE.store(false, Ordering::SeqCst);

    assert_eq!(allocs, 0, "Expected zero heap allocations inside process_block");
    assert_eq!(deallocs, 0, "Expected zero heap deallocations inside process_block");
    assert_eq!(reallocs, 0, "Expected zero heap reallocations inside process_block");

    // Sanity check that audio and telemetry actually ran
    assert!(interleaved_stereo.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    let telem = *telem_out.read();
    assert!(telem.rms_level > 0.0);
    assert!(telem.fft_bins.iter().any(|&v| v > 0.01));
}
