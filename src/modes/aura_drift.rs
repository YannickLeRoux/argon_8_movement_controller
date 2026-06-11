// ── AuraDrift mode ──────────────────────────────────────────────────────────
//
// A pad-oriented mode for a dancer holding the phone. There is no "wrong note":
// tilt picks a chord centre on a pentatonic scale, and how much the dancer MOVES
// decides how dense the chord is. Stillness contracts the sound to a single
// drone; flowing motion blooms it into a wide stacked chord. Notes never stab in
// all at once — the chord re-voices one note per packet, so centre changes glide
// like a real evolving pad. An internal breath LFO keeps the filter alive even
// when the dancer freezes.
//
// Mapping:
//   X tilt   → chord centre (which pentatonic degree the chord is built from)
//   motion   → chord density (1 drone … MAX_VOICES wide)
//   Y height → filter brightness + FX amount
//   (always) → slow breath LFO on the cutoff
//
// Self-contained: root is fixed (no keyboard / SharedNote dependency), so a
// dancer can play it with nothing but the phone.

use midir::MidiOutputConnection;
use std::collections::HashMap;

use crate::argon8::{CC_CUTOFF, CC_FX_AMOUNT, CC_RESONANCE};
use crate::dsp::{MotionEnergy, SmoothValue, apply_deadzone, unit_float_to_cc};
use crate::error::AppError;
use crate::midi::{send_cc, send_note_off, send_note_on};

// ── Constants ───────────────────────────────────────────────────────────────

const MIDI_CHANNEL: u8 = 0;

/// Fixed root of the scale (D3). Everything is built relative to this.
const ROOT_NOTE: u8 = 50;

/// Minor pentatonic intervals (semitones). No avoid-notes → always consonant.
const PENTA: [u8; 5] = [0, 3, 5, 7, 10];

/// Most voices the chord can bloom to.
const MAX_VOICES: usize = 4;

/// Velocity for pad voices — gentle so notes layer instead of punch.
const VELOCITY: u8 = 70;

const TILT_ALPHA: f32 = 0.08; // slow: chord centre should drift, not jump
const HEIGHT_ALPHA: f32 = 0.06; // slower still: brightness breathes
const ENERGY_ALPHA: f32 = 0.20;
const DEADZONE: f32 = 0.06;

/// How many pentatonic degrees the X-tilt sweep spans (~1.5 octaves).
const DEGREE_RANGE: f32 = 8.0;

/// Scales raw motion energy into a voice count target.
const ENERGY_GAIN: f32 = 6.0;

/// Breath LFO speed (radians per tick). At ~20 ms ticks this is a ~6 s swell.
const BREATH_RATE: f32 = 0.05;
const BREATH_DEPTH: f32 = 0.07;

/// Don't resend a CC unless it moved by more than this (avoids MIDI spam).
const MIDI_CHANGE_THRESHOLD: u8 = 1;

// ── State ─────────────────────────────────────────────────────────────────────

pub struct AuraDriftState {
    smooth_x: SmoothValue,
    smooth_height: SmoothValue,
    energy: MotionEnergy,
    /// Currently sounding note per voice slot (None = silent).
    voices: [Option<u8>; MAX_VOICES],
    /// Latest smoothed height (0..1), read by the breathing tick.
    height: f32,
    /// Latest smoothed motion energy, read by the breathing tick.
    last_energy: f32,
    breath_phase: f32,
    midi_cache: HashMap<u8, u8>,
}

impl AuraDriftState {
    pub fn new() -> Self {
        Self {
            smooth_x: SmoothValue::new(TILT_ALPHA),
            smooth_height: SmoothValue::new(HEIGHT_ALPHA),
            energy: MotionEnergy::new(ENERGY_ALPHA),
            voices: [None; MAX_VOICES],
            height: 0.0,
            last_energy: 0.0,
            breath_phase: 0.0,
            midi_cache: HashMap::new(),
        }
    }

    /// Called on every accelerometer packet — drives note choice / chord shape.
    pub fn handle_accel(
        &mut self,
        raw_x: f32,
        raw_y: f32,
        raw_z: f32,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        let x = self.smooth_x.update(apply_deadzone(raw_x, DEADZONE));
        // Height: Y from [-1, +1] → [0, 1] (held high = bright).
        self.height = ((self.smooth_height.update(raw_y) + 1.0) * 0.5).clamp(0.0, 1.0);
        self.last_energy = self.energy.update(raw_x, raw_y, raw_z);

        let centre = self.centre_degree(x);
        let voice_count = self.target_voice_count(self.last_energy);

        // 1. Contract immediately: silence any voice beyond the current density.
        for i in voice_count..MAX_VOICES {
            if let Some(note) = self.voices[i] {
                send_note_off(midi, MIDI_CHANNEL, note)?;
                self.voices[i] = None;
            }
        }

        // 2. Re-voice gradually: bring at most ONE slot to its target per packet.
        //    This staggers blooms and centre changes into a smooth glide instead
        //    of a chord stab.
        for i in 0..voice_count {
            let target = note_for_slot(centre, i);
            if self.voices[i] == Some(target) {
                continue;
            }
            if let Some(old) = self.voices[i] {
                send_note_off(midi, MIDI_CHANNEL, old)?;
            }
            send_note_on(midi, MIDI_CHANNEL, target, VELOCITY)?;
            self.voices[i] = Some(target);
            println!(
                "AuraDrift: voice {i} → {target} ({}) | centre deg {centre}, voices {voice_count}",
                note_name(target),
            );
            break; // one change per packet
        }

        Ok(())
    }

    /// Called every loop tick — breathes the filter so the pad is never static.
    pub fn tick(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        self.breath_phase += BREATH_RATE;
        let breath = self.breath_phase.sin() * BREATH_DEPTH;

        let cutoff = (0.30 + self.height * 0.50 + breath).clamp(0.0, 1.0);
        let fx = (0.20 + self.height * 0.40).clamp(0.0, 1.0);
        let resonance = (0.15 + self.last_energy * 0.20).clamp(0.0, 1.0);

        self.send_cached_cc(midi, CC_CUTOFF, unit_float_to_cc(cutoff))?;
        self.send_cached_cc(midi, CC_FX_AMOUNT, unit_float_to_cc(fx))?;
        self.send_cached_cc(midi, CC_RESONANCE, unit_float_to_cc(resonance))?;

        Ok(())
    }

    /// Silence every sounding voice. Call when leaving the mode or on panic.
    pub fn all_notes_off(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        for slot in self.voices.iter_mut() {
            if let Some(note) = slot.take() {
                send_note_off(midi, MIDI_CHANNEL, note)?;
            }
        }
        Ok(())
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    /// Map smoothed X tilt to a pentatonic scale-degree centre.
    fn centre_degree(&self, x: f32) -> usize {
        let t = ((x + 1.0) * 0.5).clamp(0.0, 1.0);
        (t * DEGREE_RANGE).round() as usize
    }

    /// How many voices the chord should hold given current motion energy.
    fn target_voice_count(&self, energy: f32) -> usize {
        let raw = 1.0 + energy * ENERGY_GAIN;
        (raw.round() as usize).clamp(1, MAX_VOICES)
    }

    fn send_cached_cc(
        &mut self,
        midi: &mut MidiOutputConnection,
        control: u8,
        value: u8,
    ) -> Result<(), AppError> {
        let should_send = match self.midi_cache.get(&control) {
            Some(previous) => previous.abs_diff(value) > MIDI_CHANGE_THRESHOLD,
            None => true,
        };
        if should_send {
            send_cc(midi, MIDI_CHANNEL, control, value)?;
            self.midi_cache.insert(control, value);
        }
        Ok(())
    }
}

/// Note for voice slot `i` of a chord centred on pentatonic degree `centre`.
/// Voices stack in skips of two scale steps → airy, quartal-flavoured spread.
fn note_for_slot(centre: usize, slot: usize) -> u8 {
    let degree = centre + slot * 2;
    ROOT_NOTE.saturating_add(degree_to_semitone(degree))
}

/// Convert a pentatonic scale degree (may exceed one octave) to a semitone
/// offset from the root.
fn degree_to_semitone(degree: usize) -> u8 {
    let octave = (degree / PENTA.len()) as u8;
    let step = degree % PENTA.len();
    octave * 12 + PENTA[step]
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
