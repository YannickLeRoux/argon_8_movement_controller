// ── ChordRise mode ────────────────────────────────────────────────────────────
//
// Phone height (Y tilt) progressively builds a quartal chord, one note at
// a time. Close to the floor = only the root; lift the phone and notes are
// added. Lower it back and notes are removed cleanly (note off).
//
// Chord voicing — quartal stack (intervals in semitones from root):
//   Note 1 (lowest)  : root  (0)
//   Note 2           : +5    (perfect 4th up)
//   Note 3           : +10   (b7 — another 4th up)
//   Note 4           : +15   (b3 — another 4th up, wraps to next octave region)
//   Note 5 (highest) : +20   (b6 — another 4th up)
//
// Y axis mapping:
//   Y ≈ -1.0  (phone tilted top-toward-you / low)  → 0 notes active
//   Y ≈ +1.0  (phone tilted top-away / high)        → all 5 notes active
//
// Root note: follows the last Note On received from the Argon8 MIDI input.
// Every new key press immediately rebuilds the chord from the new root.

use midir::MidiOutputConnection;

use crate::dsp::{SmoothValue, apply_deadzone};
use crate::error::AppError;
use crate::midi::{send_note_off, send_note_on};
use crate::midi_input::SharedNote;

// ── Constants ─────────────────────────────────────────────────────────────────

const MIDI_CHANNEL: u8 = 0;
const SMOOTH_ALPHA: f32 = 0.10; // slow and calm — height changes should be deliberate
const DEADZONE: f32 = 0.06;
const NOTE_VELOCITY: u8 = 90;

/// Quartal stack intervals in semitones from root.
/// 1 – 4 – b7 – b3 – b6  →  0, 5, 10, 15, 20
const CHORD_INTERVALS: [u8; 5] = [0, 5, 10, 15, 20];

/// Y tilt range used for the full chord spread.
/// -1.0 = phone face-down / tilted low, +1.0 = tilted high.
/// Adjust these to match your natural playing posture.
const Y_LOW: f32 = -0.6; // below this → no notes
const Y_HIGH: f32 = 0.8; // above this → all 5 notes

/// Hysteresis: a note added at threshold T is only removed when Y drops
/// below T - HYSTERESIS, preventing flicker at the boundary.
const HYSTERESIS: f32 = 0.04;

// ── State ─────────────────────────────────────────────────────────────────────

pub struct ChordRiseState {
    smooth_y: SmoothValue,
    /// Which notes (by index 0–4) are currently sounding.
    active_notes: [bool; 5],
    /// MIDI note numbers for the current chord (recomputed on root change).
    notes: [u8; 5],
    /// Last root note we built the chord from — used to detect changes.
    last_root: u8,
    /// Shared note from the MIDI input thread.
    shared_note: SharedNote,
}

impl ChordRiseState {
    pub fn new(shared_note: SharedNote) -> Self {
        let root = *shared_note.lock().unwrap();
        let notes = build_notes(root);

        Self {
            smooth_y: SmoothValue::new(SMOOTH_ALPHA),
            active_notes: [false; 5],
            notes,
            last_root: root,
            shared_note,
        }
    }

    /// Called on every accelerometer packet.
    pub fn handle_accel(
        &mut self,
        _raw_x: f32,
        raw_y: f32,
        _raw_z: f32,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        // Check for a new root note from the keyboard.
        self.sync_root(midi)?;

        let y = self.smooth_y.update(apply_deadzone(raw_y, DEADZONE));

        // Map y from [Y_LOW, Y_HIGH] to [0.0, 1.0]
        let t = ((y - Y_LOW) / (Y_HIGH - Y_LOW)).clamp(0.0, 1.0);

        // Each note i is active when t exceeds its threshold.
        // Thresholds are evenly spaced: note 0 at 0.0, note 4 at 0.8.
        // With hysteresis: note turns ON  at threshold,
        //                  note turns OFF at threshold - HYSTERESIS.
        let step = 1.0 / 5.0; // 0.20 per note

        for i in 0..5 {
            let on_threshold = i as f32 * step;
            let off_threshold = on_threshold - HYSTERESIS;

            let should_be_active = if self.active_notes[i] {
                t >= off_threshold
            } else {
                t >= on_threshold
            };

            match (self.active_notes[i], should_be_active) {
                (false, true) => {
                    send_note_on(midi, MIDI_CHANNEL, self.notes[i], NOTE_VELOCITY)?;
                    self.active_notes[i] = true;
                    println!("ChordRise: note {} ON  (t={:.2})", self.notes[i], t);
                }
                (true, false) => {
                    send_note_off(midi, MIDI_CHANNEL, self.notes[i])?;
                    self.active_notes[i] = false;
                    println!("ChordRise: note {} OFF (t={:.2})", self.notes[i], t);
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// Called every tick — nothing to do here (no LFO, no decay).
    pub fn tick(&mut self, _midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        Ok(())
    }

    /// Send note off for every currently active note.
    /// Call this when leaving the mode so notes don't hang.
    pub fn all_notes_off(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        for i in 0..5 {
            if self.active_notes[i] {
                send_note_off(midi, MIDI_CHANNEL, self.notes[i])?;
                self.active_notes[i] = false;
            }
        }
        Ok(())
    }

    /// Check if the keyboard root has changed. If so, silence current notes
    /// and rebuild the chord from the new root immediately.
    fn sync_root(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        let current_root = *self.shared_note.lock().unwrap();

        if current_root != self.last_root {
            println!(
                "ChordRise: root {} → {} ({})",
                self.last_root,
                current_root,
                note_name(current_root),
            );

            // Silence whatever is currently playing with the old notes.
            self.all_notes_off(midi)?;

            // Rebuild chord from new root, preserving the current height level.
            // Active notes will be re-triggered naturally on the next accel packet.
            self.notes = build_notes(current_root);
            self.last_root = current_root;
        }

        Ok(())
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn build_notes(root: u8) -> [u8; 5] {
    std::array::from_fn(|i| root.saturating_add(CHORD_INTERVALS[i]))
}

fn note_name(note: u8) -> &'static str {
    match note % 12 {
        0 => "C",
        1 => "C#",
        2 => "D",
        3 => "D#",
        4 => "E",
        5 => "F",
        6 => "F#",
        7 => "G",
        8 => "G#",
        9 => "A",
        10 => "A#",
        11 => "B",
        _ => "?",
    }
}
