// ── MIDI input — root note tracker ───────────────────────────────────────────
//
// Opens the first MIDI input port whose name contains `port_name_hint`
// (case-insensitive) and spawns a callback thread that listens for Note On
// messages. The last received note number is stored in a SharedNote
// (Arc<Mutex<u8>>) that the main thread can read at any time.
//
// The callback is intentionally minimal — no allocation, no blocking.
// It only writes to the mutex on Note On (status 0x9n, velocity > 0).
// Note Off and all other messages are ignored.

use midir::{MidiInput, MidiInputConnection};
use std::sync::{Arc, Mutex};

use crate::error::AppError;

/// Shared last-played note between the MIDI input thread and the main thread.
/// Initialised to 50 (D3) as a safe default so ChordRise works even before
/// the first key is pressed.
pub type SharedNote = Arc<Mutex<u8>>;

pub const DEFAULT_ROOT: u8 = 50; // D3

/// Opens MIDI input matching `port_name_hint` and returns:
///   - The active connection (must be kept alive — dropping it stops the listener)
///   - A SharedNote that updates on every Note On received
pub fn open_midi_input(
    port_name_hint: &str,
) -> Result<(MidiInputConnection<()>, SharedNote), AppError> {
    let midi_in = MidiInput::new("movement-controller-input")?;
    let ports = midi_in.ports();

    if ports.is_empty() {
        return Err(AppError::NoMidiPorts);
    }

    println!("Available MIDI input ports:");
    for (index, port) in ports.iter().enumerate() {
        let name = match midi_in.port_name(port) {
            Ok(name) => name,
            Err(err) => format!("<failed to read port name: {err}>"),
        };
        println!("  [{index}] {name}");
    }

    let desired = port_name_hint.to_uppercase();
    let selected = ports
        .iter()
        .find(|port| {
            midi_in
                .port_name(port)
                .map(|name| name.to_uppercase().contains(&desired))
                .unwrap_or(false)
        })
        .ok_or_else(|| AppError::MidiPortNotFound {
            hint: port_name_hint.to_string(),
        })?;

    let shared_note: SharedNote = Arc::new(Mutex::new(DEFAULT_ROOT));
    let note_writer = Arc::clone(&shared_note);

    let conn = midi_in.connect(
        selected,
        "argon8-input",
        move |_timestamp, message, _| {
            // MIDI Note On: status byte 0x9n (n = channel), velocity > 0
            if message.len() >= 3 {
                let status = message[0] & 0xF0;
                let note = message[1];
                let velocity = message[2];

                if status == 0x90 && velocity > 0 {
                    if let Ok(mut guard) = note_writer.lock() {
                        *guard = note;
                    }
                }
            }
        },
        (),
    )?;

    println!("Listening for MIDI input from \"{port_name_hint}\" (root note tracking)");
    Ok((conn, shared_note))
}
