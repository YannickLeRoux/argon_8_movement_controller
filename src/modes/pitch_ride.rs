// ── PitchRide mode ────────────────────────────────────────────────────────────
//
// Y axis → pitch bend across ±1 octave (set Argon8 pitch bend range to 12 st)
//   Menu → Settings → Pitch Bend Range → 12
//
//   Flat phone (Y ≈ 0)         = centre pitch
//   Tilt top away (Y → +1.0)  = bend up one octave
//   Tilt top toward (Y → -1.0) = bend down one octave
//
// X axis → vibrato depth
//   Upright (X ≈ 0)   = no vibrato
//   Tilt left/right   = vibrato depth scales with |X|
//
// No notes are triggered from the phone; works with keyboard-played notes.

use midir::MidiOutputConnection;

use crate::dsp::{SmoothValue, apply_deadzone, float_to_pitch_bend_14bit};
use crate::error::AppError;
use crate::midi::send_pitch_bend_raw;

// ── Constants ─────────────────────────────────────────────────────────────────

const MIDI_CHANNEL: u8          = 0;
const SMOOTH_ALPHA: f32         = 0.12; // tighter than WhooshSculpt for pitch responsiveness
const DEADZONE: f32             = 0.08;
const VIBRATO_RATE_HZ: f32      = 5.5;
const VIBRATO_TICK_MS: u64      = 20;   // should match MAIN_LOOP_POLL_TIMEOUT_MS
const VIBRATO_MAX_DEPTH: f32    = 0.18; // fraction of full bend range

// ── State ─────────────────────────────────────────────────────────────────────

pub struct PitchRideState {
    smooth_x:        SmoothValue,
    smooth_y:        SmoothValue,
    bend_position:   f32,   // [-1.0, +1.0] driven by Y axis
    vibrato_depth:   f32,   // [0.0,  1.0] driven by |X| axis
    vibrato_phase:   f32,   // radians, advances every tick
    last_sent_bend:  u16,   // 14-bit; 8192 = centre
}

impl PitchRideState {
    pub fn new() -> Self {
        Self {
            smooth_x:       SmoothValue::new(SMOOTH_ALPHA),
            smooth_y:       SmoothValue::new(SMOOTH_ALPHA),
            bend_position:  0.0,
            vibrato_depth:  0.0,
            vibrato_phase:  0.0,
            last_sent_bend: 8192,
        }
    }

    /// Called on every accelerometer packet.
    /// Only updates internal state; pitch bend is actually sent in `tick()`.
    pub fn handle_accel(&mut self, raw_x: f32, raw_y: f32, _raw_z: f32) {
        let y = self.smooth_y.update(apply_deadzone(raw_y, DEADZONE));
        let x = self.smooth_x.update(apply_deadzone(raw_x, DEADZONE));

        self.bend_position = y.clamp(-1.0, 1.0);
        self.vibrato_depth = x.abs().clamp(0.0, 1.0);
    }

    /// Called every loop tick (~20 ms). Advances the vibrato LFO and sends
    /// pitch bend if the value has changed.
    pub fn tick(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        let phase_increment =
            2.0 * std::f32::consts::PI * VIBRATO_RATE_HZ * (VIBRATO_TICK_MS as f32 / 1000.0);

        self.vibrato_phase =
            (self.vibrato_phase + phase_increment) % (2.0 * std::f32::consts::PI);

        let vibrato = self.vibrato_depth * VIBRATO_MAX_DEPTH * self.vibrato_phase.sin();
        let bend    = (self.bend_position + vibrato).clamp(-1.0, 1.0);

        let bend_14bit = float_to_pitch_bend_14bit(bend);
        if bend_14bit != self.last_sent_bend {
            send_pitch_bend_raw(midi, MIDI_CHANNEL, bend_14bit)?;
            self.last_sent_bend = bend_14bit;
        }

        Ok(())
    }

    /// Reset pitch bend to centre. Call this when leaving PitchRide mode so
    /// keyboard notes don't stay bent.
    pub fn reset_pitch_bend(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        send_pitch_bend_raw(midi, MIDI_CHANNEL, 8192)?;
        self.last_sent_bend = 8192;
        self.bend_position  = 0.0;
        self.vibrato_depth  = 0.0;
        Ok(())
    }
}
