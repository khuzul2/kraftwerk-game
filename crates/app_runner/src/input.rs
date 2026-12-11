//! Unified keyboard, mouse, `gilrs` gamepad, and `midir` MIDI input handling
//! with exact 2:1 isometric screen-to-world direction and ground-plane aiming.

use std::collections::HashSet;

use engine_core::SimInput;
use game_data::{FxNode, PatchCartridge, SynthEngine};
use gilrs::{Axis, Button, EventType, Gilrs};
use glam::Vec2;
use vector_render::{Isometric2To1, SideScroll25D};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::midi::{MidiController, MidiEvent};

/// Non-simulation UI / window actions triggered by hotkeys.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameHotkeys {
    pub toggle_workbench: bool,
    pub close_workbench: bool,
    pub toggle_fullscreen: bool,
    pub fire_workbench_test: bool,
    pub toggle_studio_preview: bool,
    /// `Some(0)` selects DRUMS track, `Some(1..=4)` selects Synth Slot `0..=3`.
    pub select_daw_track: Option<u8>,
}

/// Live MIDI CC delta / value captured during frame polling.
#[derive(Debug, Clone, Copy)]
pub struct MidiCcUpdate {
    pub cc: u8,
    pub value_norm: f32,
}

/// Context passed to [`InputManager::build_sim_input`].
pub struct SimInputContext<'a> {
    pub iso: &'a Isometric2To1,
    pub side_cam: Option<&'a SideScroll25D>,
    pub viewport: Vec2,
    pub player_pos: Vec2,
    pub workbench_open: bool,
    pub egui_wants_pointer: bool,
    pub egui_wants_keyboard: bool,
    pub consume_edges: bool,
}

/// Aggregates keyboard, mouse, gamepad (`gilrs`), and MIDI (`midir`) input.
pub struct InputManager {
    keys_held: HashSet<KeyCode>,
    keys_just_pressed: HashSet<KeyCode>,
    mouse_held: [bool; 3], // 0: Left, 1: Right, 2: Middle
    mouse_just_pressed: [bool; 3],
    mouse_pos_px: Vec2,
    scroll_delta_y: f32,

    gilrs: Option<Gilrs>,
    pad_move: Vec2,
    pad_aim: Vec2,
    pad_slot_held: [bool; 4],
    pad_slot_just_pressed: [bool; 4],
    pad_jump_held: bool,
    pad_jump_pressed: bool,
    pad_dash_pressed: bool,
    pad_drop_pressed: bool,
    pad_interact_pressed: bool,
    pad_bank_pressed: bool,
    pad_workbench_toggle: bool,
    pad_dpad_channel_pressed: [bool; 4],

    pub midi: MidiController,
    midi_slot_held: [bool; 4],
    midi_slot_just_pressed: [bool; 4],
    pending_midi_ccs: Vec<MidiCcUpdate>,
}

impl Default for InputManager {
    fn default() -> Self {
        Self::new()
    }
}

impl InputManager {
    pub fn new() -> Self {
        let gilrs = match Gilrs::new() {
            Ok(g) => Some(g),
            Err(err) => {
                log::warn!("gilrs initialization skipped: {err}");
                None
            }
        };
        Self {
            keys_held: HashSet::new(),
            keys_just_pressed: HashSet::new(),
            mouse_held: [false; 3],
            mouse_just_pressed: [false; 3],
            mouse_pos_px: Vec2::new(640.0, 360.0),
            scroll_delta_y: 0.0,
            gilrs,
            pad_move: Vec2::ZERO,
            pad_aim: Vec2::ZERO,
            pad_slot_held: [false; 4],
            pad_slot_just_pressed: [false; 4],
            pad_jump_held: false,
            pad_jump_pressed: false,
            pad_dash_pressed: false,
            pad_drop_pressed: false,
            pad_interact_pressed: false,
            pad_bank_pressed: false,
            pad_workbench_toggle: false,
            pad_dpad_channel_pressed: [false; 4],
            midi: MidiController::new(),
            midi_slot_held: [false; 4],
            midi_slot_just_pressed: [false; 4],
            pending_midi_ccs: Vec::new(),
        }
    }

    pub fn handle_key_event(&mut self, physical_key: PhysicalKey, state: ElementState, repeat: bool) {
        let PhysicalKey::Code(code) = physical_key else {
            return;
        };
        match state {
            ElementState::Pressed => {
                if !repeat && self.keys_held.insert(code) {
                    self.keys_just_pressed.insert(code);
                }
            }
            ElementState::Released => {
                self.keys_held.remove(&code);
            }
        }
    }

    pub fn handle_mouse_move(&mut self, pos_px: Vec2) {
        if pos_px.is_finite() {
            self.mouse_pos_px = pos_px;
        }
    }

    pub fn mouse_pos_px(&self) -> Vec2 {
        self.mouse_pos_px
    }

    /// Consumes a fresh LMB click for Fixed 2D Studio hotspot selection.
    pub fn take_studio_lmb_click(&mut self) -> bool {
        let clicked = self.mouse_just_pressed[0];
        self.mouse_just_pressed[0] = false;
        clicked
    }

    pub fn handle_mouse_button(&mut self, button: MouseButton, state: ElementState) {
        let idx = match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            _ => return,
        };
        match state {
            ElementState::Pressed => {
                if !self.mouse_held[idx] {
                    self.mouse_just_pressed[idx] = true;
                }
                self.mouse_held[idx] = true;
            }
            ElementState::Released => {
                self.mouse_held[idx] = false;
            }
        }
    }

    pub fn handle_mouse_wheel(&mut self, delta: MouseScrollDelta) {
        let y = match delta {
            MouseScrollDelta::LineDelta(_, lines_y) => lines_y,
            MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 40.0,
        };
        if y.is_finite() {
            self.scroll_delta_y += y;
        }
    }

    pub fn clear_focus_loss(&mut self) {
        self.keys_held.clear();
        self.mouse_held = [false; 3];
        self.midi_slot_held = [false; 4];
        self.pad_slot_held = [false; 4];
        self.pad_jump_held = false;
        self.clear_edge_triggers();
    }

    /// Clears all buffered one-shot edge triggers so inputs pressed during menus/pause
    /// never leak into combat on resume.
    pub fn clear_edge_triggers(&mut self) {
        self.keys_just_pressed.clear();
        self.mouse_just_pressed = [false; 3];
        self.scroll_delta_y = 0.0;
        self.pad_slot_just_pressed = [false; 4];
        self.pad_jump_pressed = false;
        self.pad_dash_pressed = false;
        self.pad_drop_pressed = false;
        self.pad_interact_pressed = false;
        self.pad_bank_pressed = false;
        self.pad_workbench_toggle = false;
        self.pad_dpad_channel_pressed = [false; 4];
        self.midi_slot_just_pressed = [false; 4];
        self.pending_midi_ccs.clear();
    }

    /// Polls `gilrs` gamepad events and `midir` MIDI events once per display frame.
    pub fn poll_peripherals(&mut self) {
        // 1. Poll gilrs gamepad
        if let Some(gilrs) = self.gilrs.as_mut() {
            while let Some(ev) = gilrs.next_event() {
                match ev.event {
                    EventType::ButtonPressed(btn, _) => match btn {
                        Button::West | Button::RightTrigger => {
                            self.pad_slot_held[1] = true;
                            self.pad_slot_just_pressed[1] = true;
                        }
                        Button::North | Button::LeftTrigger => {
                            self.pad_slot_held[0] = true;
                            self.pad_slot_just_pressed[0] = true;
                        }
                        Button::LeftTrigger2 => {
                            self.pad_slot_held[2] = true;
                            self.pad_slot_just_pressed[2] = true;
                        }
                        Button::RightTrigger2 => {
                            self.pad_slot_held[3] = true;
                            self.pad_slot_just_pressed[3] = true;
                        }
                        Button::South => {
                            self.pad_jump_held = true;
                            self.pad_jump_pressed = true;
                        }
                        Button::East => self.pad_dash_pressed = true,
                        Button::DPadUp => self.pad_dpad_channel_pressed[0] = true,
                        Button::DPadDown => self.pad_dpad_channel_pressed[1] = true,
                        Button::DPadLeft => self.pad_dpad_channel_pressed[2] = true,
                        Button::DPadRight => self.pad_dpad_channel_pressed[3] = true,
                        Button::Select => self.pad_bank_pressed = true,
                        Button::Start => self.pad_workbench_toggle = true,
                        Button::LeftThumb | Button::RightThumb => self.pad_drop_pressed = true,
                        _ => {}
                    },
                    EventType::ButtonReleased(btn, _) => match btn {
                        Button::West | Button::RightTrigger => self.pad_slot_held[1] = false,
                        Button::North | Button::LeftTrigger => self.pad_slot_held[0] = false,
                        Button::LeftTrigger2 => self.pad_slot_held[2] = false,
                        Button::RightTrigger2 => self.pad_slot_held[3] = false,
                        Button::South => self.pad_jump_held = false,
                        _ => {}
                    },
                    EventType::AxisChanged(axis, val, _) => match axis {
                        Axis::LeftStickX => {
                            self.pad_move.x = if val.abs() > 0.18 { val } else { 0.0 };
                        }
                        Axis::LeftStickY => {
                            // gilrs +Y is up on stick; screen_up expects +Y
                            self.pad_move.y = if val.abs() > 0.18 { val } else { 0.0 };
                        }
                        Axis::RightStickX => {
                            self.pad_aim.x = if val.abs() > 0.22 { val } else { 0.0 };
                        }
                        Axis::RightStickY => {
                            self.pad_aim.y = if val.abs() > 0.22 { val } else { 0.0 };
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }

        // 2. Poll midir MIDI events
        for ev in self.midi.poll_events() {
            match ev {
                MidiEvent::SlotNoteOn { slot, velocity: _ } => {
                    if slot < 4 {
                        self.midi_slot_held[slot] = true;
                        self.midi_slot_just_pressed[slot] = true;
                    }
                }
                MidiEvent::SlotNoteOff { slot } => {
                    if slot < 4 {
                        self.midi_slot_held[slot] = false;
                    }
                }
                MidiEvent::CcChange { cc, value_norm } => {
                    self.pending_midi_ccs.push(MidiCcUpdate { cc, value_norm });
                }
            }
        }
    }

    /// Drains any pending MIDI CC changes received this frame.
    pub fn drain_midi_ccs(&mut self) -> Vec<MidiCcUpdate> {
        std::mem::take(&mut self.pending_midi_ccs)
    }

    /// Re-scans MIDI devices and clears any held MIDI note state to prevent stuck inputs.
    pub fn rescan_midi(&mut self) {
        self.midi_slot_held = [false; 4];
        self.midi_slot_just_pressed = [false; 4];
        self.midi.rescan();
    }

    /// Extracts one-shot UI / window hotkeys for the current frame and immediately consumes
    /// them so sub-8.33ms render frames never double-toggle overlays or fullscreen.
    #[allow(dead_code)]
    pub fn take_hotkeys(&mut self, text_edit_focused: bool) -> FrameHotkeys {
        self.take_hotkeys_with_studio(text_edit_focused, false)
    }

    /// Extracts one-shot UI / window / Studio DAW hotkeys (`Space` preview toggle, `0`/`1-4` track switch).
    pub fn take_hotkeys_with_studio(
        &mut self,
        text_edit_focused: bool,
        studio_daw_open: bool,
    ) -> FrameHotkeys {
        let mut hk = FrameHotkeys {
            toggle_workbench: self.pad_workbench_toggle,
            ..Default::default()
        };
        if !text_edit_focused {
            hk.toggle_workbench |= self.keys_just_pressed.remove(&KeyCode::KeyB);
            hk.toggle_fullscreen |= self.keys_just_pressed.remove(&KeyCode::F11);
            hk.fire_workbench_test |= self.keys_just_pressed.remove(&KeyCode::KeyT);
            if studio_daw_open {
                hk.toggle_studio_preview = self.keys_just_pressed.remove(&KeyCode::Space);
                if self.keys_just_pressed.remove(&KeyCode::Digit0)
                    || self.keys_just_pressed.remove(&KeyCode::Backquote)
                {
                    hk.select_daw_track = Some(0);
                } else if self.keys_just_pressed.remove(&KeyCode::Digit1) {
                    hk.select_daw_track = Some(1);
                } else if self.keys_just_pressed.remove(&KeyCode::Digit2) {
                    hk.select_daw_track = Some(2);
                } else if self.keys_just_pressed.remove(&KeyCode::Digit3) {
                    hk.select_daw_track = Some(3);
                } else if self.keys_just_pressed.remove(&KeyCode::Digit4) {
                    hk.select_daw_track = Some(4);
                }
            }
        }
        hk.close_workbench |= self.keys_just_pressed.remove(&KeyCode::Escape);
        self.pad_workbench_toggle = false;
        hk
    }

    /// Builds a deterministic [`SimInput`] for the current 120 Hz simulation tick.
    ///
    /// When `consume_edges` is `true` (first tick of the display frame), one-shot edge triggers
    /// are consumed so multi-tick frame catch-up never double-fires a single press.
    pub fn build_sim_input(&mut self, ctx: &SimInputContext<'_>) -> SimInput {
        let iso = ctx.iso;
        let viewport = ctx.viewport;
        let player_pos = ctx.player_pos;
        let workbench_open = ctx.workbench_open;
        let egui_wants_pointer = ctx.egui_wants_pointer;
        let egui_wants_keyboard = ctx.egui_wants_keyboard;
        let consume_edges = ctx.consume_edges;
        let mut screen_right = 0.0_f32;
        let mut screen_up = 0.0_f32;

        if !egui_wants_keyboard && !workbench_open {
            if self.keys_held.contains(&KeyCode::KeyD)
                || self.keys_held.contains(&KeyCode::ArrowRight)
            {
                screen_right += 1.0;
            }
            if self.keys_held.contains(&KeyCode::KeyA)
                || self.keys_held.contains(&KeyCode::ArrowLeft)
            {
                screen_right -= 1.0;
            }
            if self.keys_held.contains(&KeyCode::KeyW)
                || self.keys_held.contains(&KeyCode::ArrowUp)
            {
                screen_up += 1.0;
            }
            if self.keys_held.contains(&KeyCode::KeyS)
                || self.keys_held.contains(&KeyCode::ArrowDown)
            {
                screen_up -= 1.0;
            }
        }

        if !workbench_open {
            screen_right = (screen_right + self.pad_move.x).clamp(-1.0, 1.0);
            screen_up = (screen_up + self.pad_move.y).clamp(-1.0, 1.0);
        } else {
            screen_right = 0.0;
            screen_up = 0.0;
        }

        let move_vec = if ctx.side_cam.is_some() {
            Vec2::new(screen_right, screen_up)
        } else {
            screen_axes_to_iso_world(screen_right, screen_up)
        };

        // Aim: right stick override if tilted, otherwise exact 2.5D world-plane or 2:1 ground raycast
        let aim_world = if self.pad_aim.length_squared() > 0.09 {
            if ctx.side_cam.is_some() {
                player_pos + self.pad_aim.normalize_or_zero() * 4.5
            } else {
                let stick_world = screen_axes_to_iso_world(self.pad_aim.x, self.pad_aim.y);
                player_pos + stick_world * 4.5
            }
        } else if let Some(side_cam) = ctx.side_cam {
            side_cam.screen_to_world_plane(self.mouse_pos_px, viewport)
        } else {
            iso.screen_to_world_ground(self.mouse_pos_px, viewport)
        };

        let block_mouse = egui_wants_pointer || workbench_open;
        let lmb_held = !block_mouse && self.mouse_held[0];
        let rmb_held = !block_mouse && self.mouse_held[1];
        let lmb_just = !block_mouse && self.mouse_just_pressed[0];
        let rmb_just = !block_mouse && self.mouse_just_pressed[1];

        let kb_held = |code: KeyCode| {
            !egui_wants_keyboard && !workbench_open && self.keys_held.contains(&code)
        };
        let kb_just = |code: KeyCode| {
            !egui_wants_keyboard && !workbench_open && self.keys_just_pressed.contains(&code)
        };

        // Slot 0: SubBass / Bass Guard (RMB / K)
        // Slot 1: LeadArp (LMB / J)
        // Slot 2: PadTexture (Q)
        // Slot 3: PercTrigger (E)
        let bass_guard_held =
            rmb_held || kb_held(KeyCode::KeyK) || self.pad_slot_held[0] || self.midi_slot_held[0];

        let slot_held = [
            if ctx.side_cam.is_some() {
                false
            } else {
                bass_guard_held
            },
            lmb_held
                || kb_held(KeyCode::KeyJ)
                || self.pad_slot_held[1]
                || self.midi_slot_held[1],
            kb_held(KeyCode::KeyQ) || self.pad_slot_held[2] || self.midi_slot_held[2],
            kb_held(KeyCode::KeyE) || self.pad_slot_held[3] || self.midi_slot_held[3],
        ];

        let mut slot_just_pressed = [
            rmb_just
                || kb_just(KeyCode::KeyK)
                || self.pad_slot_just_pressed[0]
                || self.midi_slot_just_pressed[0],
            lmb_just
                || kb_just(KeyCode::KeyJ)
                || self.pad_slot_just_pressed[1]
                || self.midi_slot_just_pressed[1],
            kb_just(KeyCode::KeyQ)
                || self.pad_slot_just_pressed[2]
                || self.midi_slot_just_pressed[2],
            kb_just(KeyCode::KeyE)
                || self.pad_slot_just_pressed[3]
                || self.midi_slot_just_pressed[3],
        ];

        let mut channel_toggle_pressed = [
            kb_just(KeyCode::Digit1) || kb_just(KeyCode::KeyZ) || self.pad_dpad_channel_pressed[0],
            kb_just(KeyCode::Digit2) || kb_just(KeyCode::KeyX) || self.pad_dpad_channel_pressed[1],
            kb_just(KeyCode::Digit3) || kb_just(KeyCode::KeyC) || self.pad_dpad_channel_pressed[2],
            kb_just(KeyCode::Digit4) || kb_just(KeyCode::KeyV) || self.pad_dpad_channel_pressed[3],
            kb_just(KeyCode::Digit5),
            kb_just(KeyCode::Digit6),
            kb_just(KeyCode::Digit7),
            kb_just(KeyCode::Digit8),
        ];

        let (mut jump_pressed, jump_held, mut dash_pressed) = if ctx.side_cam.is_some() {
            (
                kb_just(KeyCode::Space) || self.pad_jump_pressed,
                !egui_wants_keyboard
                    && !workbench_open
                    && (self.keys_held.contains(&KeyCode::Space) || self.pad_jump_held),
                kb_just(KeyCode::ShiftLeft)
                    || kb_just(KeyCode::ShiftRight)
                    || self.pad_dash_pressed,
            )
        } else {
            (
                false,
                false,
                kb_just(KeyCode::Space) || self.pad_dash_pressed || self.pad_jump_pressed,
            )
        };
        let climb_axis = if ctx.side_cam.is_some() {
            screen_up
        } else {
            0.0
        };
        let mut drop_overload_pressed = kb_just(KeyCode::KeyR) || self.pad_drop_pressed;
        let mut bank_next_pressed = false;
        let mut interact_pressed =
            kb_just(KeyCode::KeyF) || kb_just(KeyCode::Enter) || self.pad_interact_pressed;

        let mut macro_cutoff_delta = 0.0_f32;
        if !egui_wants_keyboard && !workbench_open {
            if self.keys_just_pressed.contains(&KeyCode::BracketRight) {
                macro_cutoff_delta += 0.35;
            }
            if self.keys_just_pressed.contains(&KeyCode::BracketLeft) {
                macro_cutoff_delta -= 0.35;
            }
        }
        if !egui_wants_pointer && !workbench_open && self.scroll_delta_y.abs() > 1e-3 {
            macro_cutoff_delta += self.scroll_delta_y * 0.25;
        }

        let mut macro_drive_delta = 0.0_f32;
        if !egui_wants_keyboard && !workbench_open {
            if self.keys_just_pressed.contains(&KeyCode::Equal) {
                macro_drive_delta += 0.35;
            }
            if self.keys_just_pressed.contains(&KeyCode::Minus) {
                macro_drive_delta -= 0.35;
            }
        }

        if consume_edges {
            self.keys_just_pressed.clear();
            self.mouse_just_pressed = [false; 3];
            self.scroll_delta_y = 0.0;
            self.pad_slot_just_pressed = [false; 4];
            self.pad_jump_pressed = false;
            self.pad_dash_pressed = false;
            self.pad_drop_pressed = false;
            self.pad_interact_pressed = false;
            self.pad_bank_pressed = false;
            self.pad_dpad_channel_pressed = [false; 4];
            self.midi_slot_just_pressed = [false; 4];
        } else {
            slot_just_pressed = [false; 4];
            channel_toggle_pressed = [false; 8];
            jump_pressed = false;
            dash_pressed = false;
            drop_overload_pressed = false;
            bank_next_pressed = false;
            interact_pressed = false;
            macro_cutoff_delta = 0.0;
            macro_drive_delta = 0.0;
        }

        SimInput {
            move_vec,
            aim_world,
            slot_held,
            slot_just_pressed,
            dash_pressed,
            drop_overload_pressed,
            bank_next_pressed,
            interact_pressed,
            workbench_open,
            macro_cutoff_delta,
            macro_drive_delta,
            channel_toggle_pressed,
            jump_pressed,
            jump_held,
            climb_axis,
            bass_guard_held,
        }
    }
}

/// Maps screen-aligned input (`+right`, `+up`) to normalized 2:1 isometric world ground directions:
/// - `screen_right (+1, 0) -> world (+1, -1).normalize()`
/// - `screen_up    (0, +1) -> world (-1, -1).normalize()`
#[inline]
pub fn screen_axes_to_iso_world(screen_right: f32, screen_up: f32) -> Vec2 {
    let right_world = Vec2::new(1.0, -1.0).normalize();
    let up_world = Vec2::new(-1.0, -1.0).normalize();
    (right_world * screen_right + up_world * screen_up).normalize_or_zero()
}

/// Applies a hardware MIDI CC change onto a target [`PatchCartridge`].
///
/// Supported CCs:
/// - `74`: Filter Cutoff Hz (`160..5800 Hz` log)
/// - `71`: Filter Resonance Q (`0.05..0.92`)
/// - `73`: Envelope Attack (`1.0..250.0 ms`)
/// - `72`: Envelope Release (`10.0..600.0 ms`)
/// - `91`: Delay Mix (`0.0..0.75`)
/// - `1`: Mod Wheel -> Diode Clipper Overdrive (`0.0..24.0 dB`)
pub fn apply_midi_cc_to_patch(patch: &mut PatchCartridge, cc: u8, value_norm: f32) -> bool {
    let v = value_norm.clamp(0.0, 1.0);
    let SynthEngine::Subtractive {
        filter,
        envelope,
        fx_chain,
        ..
    } = &mut patch.engine;

    match cc {
        74 => {
            filter.cutoff_hz = 160.0 * (5800.0_f32 / 160.0).powf(v);
            true
        }
        71 => {
            filter.resonance_q = 0.05 + v * 0.87;
            true
        }
        73 => {
            envelope.attack_ms = 1.0 + v * 249.0;
            true
        }
        72 => {
            envelope.release_ms = 10.0 + v * 590.0;
            true
        }
        91 => {
            let mut updated = false;
            for node in fx_chain.iter_mut() {
                if let FxNode::StereoPingPongDelay { mix, .. } = node {
                    *mix = v * 0.75;
                    updated = true;
                }
            }
            if !updated {
                fx_chain.push(FxNode::StereoPingPongDelay {
                    time_ms: 234.0,
                    feedback: 0.35,
                    mix: v * 0.75,
                });
            }
            true
        }
        1 => {
            let mut updated = false;
            for node in fx_chain.iter_mut() {
                if let FxNode::DiodeClipper { drive_db } = node {
                    *drive_db = v * 24.0;
                    updated = true;
                }
            }
            if !updated {
                fx_chain.push(FxNode::DiodeClipper { drive_db: v * 24.0 });
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vector_render::Projection25D;

    #[test]
    fn screen_axes_project_cardinally_in_2_to_1_isometric() {
        let iso = Isometric2To1::default();
        let vp = Vec2::new(1280.0, 720.0);
        let center = iso.project(glam::Vec3::ZERO, vp);

        let w_up = screen_axes_to_iso_world(0.0, 1.0);
        let p_up = iso.project(glam::Vec3::new(w_up.x, w_up.y, 0.0), vp);
        assert!((p_up.x - center.x).abs() < 1e-4);
        assert!(p_up.y < center.y);

        let w_right = screen_axes_to_iso_world(1.0, 0.0);
        let p_right = iso.project(glam::Vec3::new(w_right.x, w_right.y, 0.0), vp);
        assert!(p_right.x > center.x);
        assert!((p_right.y - center.y).abs() < 1e-4);
    }

    #[test]
    fn midi_cc_updates_cutoff_and_overdrive() {
        let mut patch = PatchCartridge::starter_cartridges().remove(1);
        assert!(apply_midi_cc_to_patch(&mut patch, 74, 1.0));
        let SynthEngine::Subtractive { filter, fx_chain, .. } = &patch.engine;
        assert!((filter.cutoff_hz - 5800.0).abs() < 1.0);
        assert!(fx_chain.iter().any(|n| matches!(n, FxNode::DiodeClipper { .. })));

        assert!(apply_midi_cc_to_patch(&mut patch, 1, 0.5));
        let SynthEngine::Subtractive { fx_chain, .. } = &patch.engine;
        let drive = fx_chain
            .iter()
            .find_map(|n| match n {
                FxNode::DiodeClipper { drive_db } => Some(*drive_db),
                _ => None,
            })
            .unwrap();
        assert!((drive - 12.0).abs() < 0.01);
    }

    #[test]
    fn workbench_open_blocks_wasd_and_macros_and_sidescroll_rmb_does_not_hold_slot0() {
        let mut input = InputManager::new();
        let iso = Isometric2To1::default();
        let side = SideScroll25D::default();
        let vp = Vec2::new(1280.0, 720.0);

        for code in [
            KeyCode::KeyD,
            KeyCode::KeyW,
            KeyCode::BracketRight,
            KeyCode::Equal,
        ] {
            input.handle_key_event(PhysicalKey::Code(code), ElementState::Pressed, false);
        }
        let daw_sim = input.build_sim_input(&SimInputContext {
            iso: &iso,
            side_cam: Some(&side),
            viewport: vp,
            player_pos: Vec2::ZERO,
            workbench_open: true,
            egui_wants_pointer: false,
            egui_wants_keyboard: false,
            consume_edges: true,
        });
        assert_eq!(daw_sim.move_vec, Vec2::ZERO);
        assert_eq!(daw_sim.macro_cutoff_delta, 0.0);
        assert_eq!(daw_sim.macro_drive_delta, 0.0);

        // Holding RMB in SideScroll25D engages bass_guard_held without holding slot_held[0]
        input.handle_mouse_button(MouseButton::Right, ElementState::Pressed);
        let tap = input.build_sim_input(&SimInputContext {
            iso: &iso,
            side_cam: Some(&side),
            viewport: vp,
            player_pos: Vec2::ZERO,
            workbench_open: false,
            egui_wants_pointer: false,
            egui_wants_keyboard: false,
            consume_edges: true,
        });
        assert!(tap.bass_guard_held);
        assert!(tap.slot_just_pressed[0]);
        assert!(!tap.slot_held[0]);

        let hold = input.build_sim_input(&SimInputContext {
            iso: &iso,
            side_cam: Some(&side),
            viewport: vp,
            player_pos: Vec2::ZERO,
            workbench_open: false,
            egui_wants_pointer: false,
            egui_wants_keyboard: false,
            consume_edges: true,
        });
        assert!(hold.bass_guard_held);
        assert!(!hold.slot_just_pressed[0]);
        assert!(!hold.slot_held[0]);
    }
}
