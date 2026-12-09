//! Hardware MIDI controller input (`midir`) mapped to KRAFTWERK's 4 Portable Rack slots and live CCs.

use std::sync::mpsc::{self, Receiver};

use midir::{Ignore, MidiInput, MidiInputConnection};

/// Decoded MIDI controller events consumed by `input.rs` and the Synth Workbench.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MidiEvent {
    SlotNoteOn { slot: usize, velocity: f32 },
    SlotNoteOff { slot: usize },
    CcChange { cc: u8, value_norm: f32 },
}

/// Maps a MIDI note number (`0..=127`) to a Portable Rack slot (`0..=3`).
///
/// - `< 48` (C3): Slot 0 (`SubBass`)
/// - `48..60` (C3..B3): Slot 1 (`LeadArp`)
/// - `60..72` (C4..B4): Slot 2 (`PadTexture`)
/// - `>= 72` (C5+): Slot 3 (`PercTrigger`)
#[inline]
pub fn note_to_slot(note: u8) -> usize {
    if note < 48 {
        0
    } else if note < 60 {
        1
    } else if note < 72 {
        2
    } else {
        3
    }
}

/// Parses a raw MIDI message slice into a [`MidiEvent`] when applicable.
pub fn parse_midi_message(message: &[u8]) -> Option<MidiEvent> {
    if message.len() < 3 {
        return None;
    }
    let status = message[0] & 0xF0;
    let d1 = message[1] & 0x7F;
    let d2 = message[2] & 0x7F;

    match status {
        0x90 => {
            let slot = note_to_slot(d1);
            if d2 == 0 {
                Some(MidiEvent::SlotNoteOff { slot })
            } else {
                Some(MidiEvent::SlotNoteOn {
                    slot,
                    velocity: (d2 as f32 / 127.0).clamp(0.0, 1.0),
                })
            }
        }
        0x80 => Some(MidiEvent::SlotNoteOff {
            slot: note_to_slot(d1),
        }),
        0xB0 => Some(MidiEvent::CcChange {
            cc: d1,
            value_norm: (d2 as f32 / 127.0).clamp(0.0, 1.0),
        }),
        _ => None,
    }
}

/// Non-blocking hardware MIDI controller listener. Gracefully operates with zero devices.
pub struct MidiController {
    connection: Option<MidiInputConnection<()>>,
    rx: Receiver<MidiEvent>,
    port_name: Option<String>,
}

impl Default for MidiController {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiController {
    /// Initializes MIDI input and automatically connects to the first available port if present.
    pub fn new() -> Self {
        let (_tx, rx) = mpsc::channel();
        let mut controller = Self {
            connection: None,
            rx,
            port_name: None,
        };
        controller.rescan();
        controller
    }

    /// Returns the connected MIDI input port name, if any.
    pub fn connected_port_name(&self) -> Option<&str> {
        self.port_name.as_deref()
    }

    /// Re-scans system MIDI input ports and connects to the first available hardware/virtual port.
    pub fn rescan(&mut self) {
        self.connection = None;
        self.port_name = None;

        let Ok(mut midi_in) = MidiInput::new("kraftwerk_midi") else {
            log::debug!("midir: failed to initialize MidiInput");
            return;
        };
        midi_in.ignore(Ignore::Sysex | Ignore::Time | Ignore::ActiveSense);

        let ports = midi_in.ports();
        let Some(port) = ports.into_iter().next() else {
            return;
        };

        let port_name = midi_in
            .port_name(&port)
            .unwrap_or_else(|_| "MIDI Controller".to_string());

        let (tx, rx) = mpsc::channel();
        match midi_in.connect(
            &port,
            "kraftwerk_midi_in",
            move |_stamp, message, _| {
                if let Some(ev) = parse_midi_message(message) {
                    let _ = tx.send(ev);
                }
            },
            (),
        ) {
            Ok(conn) => {
                self.connection = Some(conn);
                self.rx = rx;
                self.port_name = Some(port_name.clone());
                log::info!("MIDI connected: {port_name}");
            }
            Err(err) => {
                log::warn!("midir: could not connect to '{port_name}': {err}");
            }
        }
    }

    /// Drains all pending MIDI events since the previous frame without blocking.
    pub fn poll_events(&mut self) -> Vec<MidiEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_note_ranges_and_cc_mapping() {
        assert_eq!(note_to_slot(36), 0);
        assert_eq!(note_to_slot(47), 0);
        assert_eq!(note_to_slot(48), 1);
        assert_eq!(note_to_slot(59), 1);
        assert_eq!(note_to_slot(60), 2);
        assert_eq!(note_to_slot(71), 2);
        assert_eq!(note_to_slot(72), 3);
        assert_eq!(note_to_slot(96), 3);

        assert_eq!(
            parse_midi_message(&[0x90, 36, 100]),
            Some(MidiEvent::SlotNoteOn {
                slot: 0,
                velocity: 100.0 / 127.0
            })
        );
        // Velocity 0 Note-On is Note-Off
        assert_eq!(
            parse_midi_message(&[0x90, 52, 0]),
            Some(MidiEvent::SlotNoteOff { slot: 1 })
        );
        assert_eq!(
            parse_midi_message(&[0x80, 64, 64]),
            Some(MidiEvent::SlotNoteOff { slot: 2 })
        );
        assert_eq!(
            parse_midi_message(&[0xB0, 74, 127]),
            Some(MidiEvent::CcChange {
                cc: 74,
                value_norm: 1.0
            })
        );
    }
}
