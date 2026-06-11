use midir::MidiOutputConnection;
use rosc::{OscMessage, OscPacket};
use std::time::{Duration, Instant};

use crate::error::AppError;
use crate::midi::send_panic;
use crate::midi_input::SharedNote;
use crate::modes::aura_drift::AuraDriftState;
use crate::modes::chord_rise::ChordRiseState;
use crate::modes::pitch_ride::PitchRideState;
use crate::modes::whoosh::WhooshSculptState;
use crate::osc::{osc_button_pressed, parse_accel_xyz};

// ── OSC addresses ─────────────────────────────────────────────────────────────

const OSC_ADDRESS_ACCEL: &str = "/accxyz";
const OSC_BUTTON_NEXT_MODE: &str = "/button1"; // cycles PerformanceMode
const OSC_BUTTON_TRIGGER_NOTE: &str = "/button2"; // manual note (WhooshSculpt only)
const OSC_BUTTON_PANIC: &str = "/button3"; // emergency: all notes off, pitch centre

// ── WhooshSculpt note trigger ─────────────────────────────────────────────────

const MIDI_CHANNEL: u8 = 0;
const SHAKE_NOTE: u8 = 62;
const SHAKE_VELOCITY: u8 = 105;
const NOTE_DURATION_MS: u64 = 180;

/// How long (ms) all accel output is suppressed after a panic press.
/// Gives you time to reposition the phone without immediately re-triggering.
const PANIC_MUTE_MS: u64 = 2000;

// ── PerformanceMode ───────────────────────────────────────────────────────────

/// Top-level mode selector — cycled with /button1 on TouchOSC.
/// Add new variants here as you build more modes; each gets its own file
/// under src/modes/.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PerformanceMode {
    /// Mode 1: motion energy shapes filter/timbre/FX via the WhooshEngine.
    WhooshSculpt,

    /// Mode 2: Y tilt = pitch bend (±1 oct), X tilt = vibrato depth.
    /// Works with keyboard-played notes; no notes triggered from phone.
    /// Argon8 setup: Settings → Pitch Bend Range → 12
    PitchRide,

    /// Mode 3: phone height progressively builds a quartal chord (D3 root).
    /// Low = root only, high = all 5 notes. Notes held until lowered.
    ChordRise,

    /// Mode 4: pad mode for a dancer. Tilt picks a pentatonic chord centre,
    /// motion blooms chord density, height controls brightness. Self-contained.
    AuraDrift,
}

impl PerformanceMode {
    fn next(self) -> Self {
        match self {
            PerformanceMode::WhooshSculpt => PerformanceMode::PitchRide,
            PerformanceMode::PitchRide => PerformanceMode::ChordRise,
            PerformanceMode::ChordRise => PerformanceMode::AuraDrift,
            PerformanceMode::AuraDrift => PerformanceMode::WhooshSculpt,
        }
    }

    fn name(self) -> &'static str {
        match self {
            PerformanceMode::WhooshSculpt => "WhooshSculpt",
            PerformanceMode::PitchRide => "PitchRide",
            PerformanceMode::ChordRise => "ChordRise",
            PerformanceMode::AuraDrift => "AuraDrift",
        }
    }
}

// ── MovementController ────────────────────────────────────────────────────────

pub struct MovementController {
    performance_mode: PerformanceMode,
    whoosh: WhooshSculptState,
    pitch_ride: PitchRideState,
    chord_rise: ChordRiseState,
    aura_drift: AuraDriftState,
    /// Set to a future Instant after panic; accel + tick output suppressed until then.
    muted_until: Option<Instant>,
}

impl MovementController {
    pub fn new(shared_note: SharedNote) -> Self {
        Self {
            performance_mode: PerformanceMode::WhooshSculpt,
            whoosh: WhooshSculptState::new(),
            pitch_ride: PitchRideState::new(),
            chord_rise: ChordRiseState::new(shared_note),
            aura_drift: AuraDriftState::new(),
            muted_until: None,
        }
    }

    // ── Packet dispatch ───────────────────────────────────────────────────────

    pub fn handle_packet(
        &mut self,
        packet: OscPacket,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        match packet {
            OscPacket::Message(msg) => self.handle_message(msg, midi),
            OscPacket::Bundle(bundle) => {
                for packet in bundle.content {
                    self.handle_packet(packet, midi)?;
                }
                Ok(())
            }
        }
    }

    fn handle_message(
        &mut self,
        msg: OscMessage,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        match msg.addr.as_str() {
            OSC_ADDRESS_ACCEL => self.handle_accel(msg, midi),

            OSC_BUTTON_NEXT_MODE => {
                if osc_button_pressed(&msg.args) {
                    // Leave current mode cleanly before switching.
                    match self.performance_mode {
                        PerformanceMode::PitchRide => {
                            self.pitch_ride.reset_pitch_bend(midi)?;
                        }
                        PerformanceMode::ChordRise => {
                            self.chord_rise.all_notes_off(midi)?;
                        }
                        PerformanceMode::AuraDrift => {
                            self.aura_drift.all_notes_off(midi)?;
                        }
                        _ => {}
                    }
                    self.performance_mode = self.performance_mode.next();
                    println!("Performance mode → {}", self.performance_mode.name());
                }
                Ok(())
            }

            OSC_BUTTON_TRIGGER_NOTE => {
                // Only active in WhooshSculpt.
                if self.performance_mode == PerformanceMode::WhooshSculpt
                    && osc_button_pressed(&msg.args)
                {
                    self.whoosh.trigger_note(
                        midi,
                        MIDI_CHANNEL,
                        SHAKE_NOTE,
                        SHAKE_VELOCITY,
                        Duration::from_millis(NOTE_DURATION_MS),
                    )?;
                }
                Ok(())
            }

            OSC_BUTTON_PANIC => {
                if osc_button_pressed(&msg.args) {
                    // Clean up all mode state first so nothing re-sends stale values.
                    self.chord_rise.all_notes_off(midi)?;
                    self.aura_drift.all_notes_off(midi)?;
                    self.pitch_ride.reset_pitch_bend(midi)?;

                    // Nuclear option: MIDI All Notes Off + All Sound Off.
                    send_panic(midi, MIDI_CHANNEL)?;

                    // Suppress all accel + tick output for PANIC_MUTE_MS so the
                    // phone's continued motion doesn't immediately re-trigger anything.
                    self.muted_until = Some(Instant::now() + Duration::from_millis(PANIC_MUTE_MS));

                    println!("⚠ PANIC — all notes off, muted for {}ms", PANIC_MUTE_MS);
                }
                Ok(())
            }

            _ => Ok(()),
        }
    }

    fn is_muted(&self) -> bool {
        self.muted_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }

    fn handle_accel(
        &mut self,
        msg: OscMessage,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        if self.is_muted() {
            return Ok(());
        }

        let (raw_x, raw_y, raw_z) = parse_accel_xyz(&msg.args)?;

        match self.performance_mode {
            PerformanceMode::WhooshSculpt => self.whoosh.handle_accel(raw_x, raw_y, raw_z, midi),
            PerformanceMode::PitchRide => {
                self.pitch_ride.handle_accel(raw_x, raw_y, raw_z);
                Ok(())
            }
            PerformanceMode::ChordRise => self.chord_rise.handle_accel(raw_x, raw_y, raw_z, midi),
            PerformanceMode::AuraDrift => self.aura_drift.handle_accel(raw_x, raw_y, raw_z, midi),
        }
    }

    // ── Tick (called every loop iteration) ───────────────────────────────────

    pub fn tick(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        if self.is_muted() {
            return Ok(());
        }

        match self.performance_mode {
            PerformanceMode::WhooshSculpt => self.whoosh.tick(midi),
            PerformanceMode::PitchRide => self.pitch_ride.tick(midi),
            PerformanceMode::ChordRise => self.chord_rise.tick(midi),
            PerformanceMode::AuraDrift => self.aura_drift.tick(midi),
        }
    }
}
