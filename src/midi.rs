use crate::argon8::{CC_ALL_NOTES_OFF, CC_ALL_SOUND_OFF};
use crate::dsp::float_to_pitch_bend_14bit;
use crate::error::AppError;
use midir::{MidiOutput, MidiOutputConnection};

pub fn open_midi_output(port_name_hint: &str) -> Result<MidiOutputConnection, AppError> {
    let midi_out = MidiOutput::new("movement-controller-v2")?;
    let ports = midi_out.ports();

    if ports.is_empty() {
        return Err(AppError::NoMidiPorts);
    }

    println!("Available MIDI output ports:");
    for (index, port) in ports.iter().enumerate() {
        let name = match midi_out.port_name(port) {
            Ok(name) => name,
            Err(err) => format!("<failed to read port name: {err}>"),
        };
        println!("  [{index}] {name}");
    }

    let desired = port_name_hint.to_uppercase();
    let selected = ports
        .iter()
        .find(|port| {
            midi_out
                .port_name(port)
                .map(|name| name.to_uppercase().contains(&desired))
                .unwrap_or(false)
        })
        .ok_or_else(|| AppError::MidiPortNotFound {
            hint: port_name_hint.to_string(),
        })?;

    let conn = midi_out.connect(selected, "argon8-connection")?;
    println!("Connected to MIDI output matching \"{port_name_hint}\"");
    Ok(conn)
}

// ── Raw send helpers ──────────────────────────────────────────────────────────

pub fn send_cc(
    midi: &mut MidiOutputConnection,
    channel: u8,
    control: u8,
    value: u8,
) -> Result<(), AppError> {
    midi.send(&[0xB0 | (channel & 0x0F), control, value])?;
    Ok(())
}

pub fn send_note_on(
    midi: &mut MidiOutputConnection,
    channel: u8,
    note: u8,
    velocity: u8,
) -> Result<(), AppError> {
    midi.send(&[0x90 | (channel & 0x0F), note, velocity])?;
    Ok(())
}

pub fn send_note_off(
    midi: &mut MidiOutputConnection,
    channel: u8,
    note: u8,
) -> Result<(), AppError> {
    midi.send(&[0x80 | (channel & 0x0F), note, 0])?;
    Ok(())
}

/// Send pitch bend from a pre-computed 14-bit word.
/// LSB = lower 7 bits, MSB = upper 7 bits.
pub fn send_pitch_bend_raw(
    midi: &mut MidiOutputConnection,
    channel: u8,
    value_14bit: u16,
) -> Result<(), AppError> {
    let lsb = (value_14bit & 0x7F) as u8;
    let msb = ((value_14bit >> 7) & 0x7F) as u8;
    midi.send(&[0xE0 | (channel & 0x0F), lsb, msb])?;
    Ok(())
}

/// MIDI panic: sends All Notes Off (CC 123) + All Sound Off (CC 120) on a
/// channel, then resets pitch bend to centre. Call on all channels you use.
pub fn send_panic(midi: &mut MidiOutputConnection, channel: u8) -> Result<(), AppError> {
    let status = 0xB0 | (channel & 0x0F);
    midi.send(&[status, CC_ALL_NOTES_OFF, 0])?;
    midi.send(&[status, CC_ALL_SOUND_OFF, 0])?;
    send_pitch_bend_raw(midi, channel, 8192)?; // pitch bend → centre
    Ok(())
}

/// Convenience: send pitch bend from a [-1.0, +1.0] float.
pub fn send_pitch_bend(
    midi: &mut MidiOutputConnection,
    channel: u8,
    value: f32,
) -> Result<(), AppError> {
    send_pitch_bend_raw(midi, channel, float_to_pitch_bend_14bit(value))
}
