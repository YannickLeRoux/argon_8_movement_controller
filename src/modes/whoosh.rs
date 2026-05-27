use midir::MidiOutputConnection;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::error::AppError;
use crate::dsp::{SmoothValue, MotionEnergy, ShakeDetector, apply_deadzone, unit_float_to_cc, positive_unit};
use crate::midi::{send_cc, send_note_on, send_note_off};

// ── Constants ─────────────────────────────────────────────────────────────────

const MIDI_CHANNEL: u8 = 0;

pub const CC_CUTOFF: u8    = 34;
pub const CC_TIMBRE: u8    = 17;
pub const CC_FX: u8        = 91;
pub const CC_RESONANCE: u8 = 35;
pub const CC_EXTRA: u8     = 12;

const SMOOTHING_ALPHA: f32      = 0.18;
const DEADZONE: f32             = 0.08;
const ENERGY_ALPHA: f32         = 0.22;
const SHAKE_THRESHOLD: f32      = 1.45;
const SHAKE_COOLDOWN_MS: u64    = 320;
const MIDI_CHANGE_THRESHOLD: u8 = 1;

pub const SHAKE_NOTE: u8        = 62;
pub const SHAKE_VELOCITY: u8    = 105;
pub const NOTE_DURATION_MS: u64 = 180;

// ── WhooshMode ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
pub enum WhooshMode {
    AiryRise,
    DarkDive,
    Shimmer,
    Punch,
    Wide,
}

impl WhooshMode {
    pub fn next(self) -> Self {
        match self {
            WhooshMode::AiryRise => WhooshMode::DarkDive,
            WhooshMode::DarkDive => WhooshMode::Shimmer,
            WhooshMode::Shimmer  => WhooshMode::Punch,
            WhooshMode::Punch    => WhooshMode::Wide,
            WhooshMode::Wide     => WhooshMode::AiryRise,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            WhooshMode::AiryRise => "AiryRise",
            WhooshMode::DarkDive => "DarkDive",
            WhooshMode::Shimmer  => "Shimmer",
            WhooshMode::Punch    => "Punch",
            WhooshMode::Wide     => "Wide",
        }
    }
}

// ── WhooshEngine ──────────────────────────────────────────────────────────────

pub struct WhooshEngine {
    mode: WhooshMode,
    intensity: f32,
    direction_y: f32,
    shimmer_phase: f32,
}

pub struct WhooshState {
    pub cutoff_boost:    f32,
    pub timbre_boost:    f32,
    pub fx_boost:        f32,
    pub resonance_boost: f32,
    pub extra:           f32,
}

impl WhooshEngine {
    pub fn new() -> Self {
        Self { mode: WhooshMode::AiryRise, intensity: 0.0, direction_y: 0.0, shimmer_phase: 0.0 }
    }

    pub fn next_mode(&mut self) { self.mode = self.mode.next(); }
    pub fn mode_name(&self) -> &'static str { self.mode.name() }

    pub fn update(&mut self, x: f32, y: f32, _z: f32, energy: f32) -> WhooshState {
        self.direction_y = y.clamp(-1.0, 1.0);
        self.shimmer_phase += 0.18;

        let rise_scale = match self.mode {
            WhooshMode::AiryRise => 1.8,
            WhooshMode::DarkDive => 1.4,
            WhooshMode::Shimmer  => 1.7,
            WhooshMode::Punch    => 2.2,
            WhooshMode::Wide     => 1.9,
        };

        let target = (energy * rise_scale).clamp(0.0, 1.0);
        if target > self.intensity { self.intensity = target; }

        let shimmer    = ((self.shimmer_phase.sin() + 1.0) * 0.5) * self.intensity * 0.25;
        let horizontal = x.abs().clamp(0.0, 1.0) * self.intensity;

        match self.mode {
            WhooshMode::AiryRise => {
                let upward = positive_unit(self.direction_y);
                WhooshState {
                    cutoff_boost:    self.intensity * 0.70 + upward * 0.12,
                    timbre_boost:    self.intensity * 0.35,
                    fx_boost:        self.intensity * 0.60,
                    resonance_boost: self.intensity * 0.15,
                    extra:           shimmer + horizontal * 0.20,
                }
            }
            WhooshMode::DarkDive => {
                let downward = positive_unit(-self.direction_y);
                WhooshState {
                    cutoff_boost:    self.intensity * 0.20,
                    timbre_boost:    0.05,
                    fx_boost:        self.intensity * 0.38,
                    resonance_boost: self.intensity * 0.30 + downward * 0.18,
                    extra:           downward * self.intensity * 0.65,
                }
            }
            WhooshMode::Shimmer => WhooshState {
                cutoff_boost:    self.intensity * 0.55,
                timbre_boost:    self.intensity * 0.40 + shimmer,
                fx_boost:        self.intensity * 0.78,
                resonance_boost: self.intensity * 0.10,
                extra:           shimmer + self.intensity * 0.30,
            },
            WhooshMode::Punch => WhooshState {
                cutoff_boost:    self.intensity * 0.82,
                timbre_boost:    self.intensity * 0.18,
                fx_boost:        self.intensity * 0.22,
                resonance_boost: self.intensity * 0.42,
                extra:           self.intensity * 0.55,
            },
            WhooshMode::Wide => WhooshState {
                cutoff_boost:    self.intensity * 0.64 + horizontal * 0.10,
                timbre_boost:    self.intensity * 0.28 + horizontal * 0.12,
                fx_boost:        self.intensity * 0.55,
                resonance_boost: self.intensity * 0.12,
                extra:           horizontal * 0.35 + self.intensity * 0.25,
            },
        }
    }

    pub fn tick(&mut self) {
        let decay = match self.mode {
            WhooshMode::AiryRise => 0.945,
            WhooshMode::DarkDive => 0.952,
            WhooshMode::Shimmer  => 0.960,
            WhooshMode::Punch    => 0.915,
            WhooshMode::Wide     => 0.950,
        };
        self.intensity = (self.intensity * decay).clamp(0.0, 1.0);
    }

    pub fn current_idle_cutoff_hint(&self) -> f32 {
        0.08 + self.intensity * 0.20
    }
}

// ── WhooshSculpt mode state ───────────────────────────────────────────────────

pub struct WhooshSculptState {
    smooth_x:     SmoothValue,
    smooth_y:     SmoothValue,
    energy:       MotionEnergy,
    shake:        ShakeDetector,
    pub engine:   WhooshEngine,
    active_notes: Vec<ActiveNote>,
    midi_cache:   HashMap<u8, u8>,
}

struct ActiveNote {
    channel:     u8,
    note:        u8,
    note_off_at: Instant,
}

impl WhooshSculptState {
    pub fn new() -> Self {
        Self {
            smooth_x:     SmoothValue::new(SMOOTHING_ALPHA),
            smooth_y:     SmoothValue::new(SMOOTHING_ALPHA),
            energy:       MotionEnergy::new(ENERGY_ALPHA),
            shake:        ShakeDetector::new(SHAKE_THRESHOLD, Duration::from_millis(SHAKE_COOLDOWN_MS)),
            engine:       WhooshEngine::new(),
            active_notes: Vec::new(),
            midi_cache:   HashMap::new(),
        }
    }

    pub fn handle_accel(
        &mut self,
        raw_x: f32,
        raw_y: f32,
        raw_z: f32,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        let x = self.smooth_x.update(apply_deadzone(raw_x, DEADZONE));
        let y = self.smooth_y.update(apply_deadzone(raw_y, DEADZONE));
        let motion_energy = self.energy.update(raw_x, raw_y, raw_z);

        let ws = self.engine.update(raw_x, raw_y, raw_z, motion_energy);

        let base_cutoff = ((x + 1.0) * 0.5 * 0.50 + 0.15).clamp(0.0, 1.0);
        let base_timbre = ((y + 1.0) * 0.5).clamp(0.0, 1.0);

        let cutoff    = (base_cutoff + ws.cutoff_boost).clamp(0.0, 1.0);
        let timbre    = (base_timbre + ws.timbre_boost).clamp(0.0, 1.0);
        let fx        = (0.10 + ws.fx_boost).clamp(0.0, 1.0);
        let resonance = (0.10 + ws.resonance_boost).clamp(0.0, 1.0);

        self.send_cached_cc(midi, CC_CUTOFF,    unit_float_to_cc(cutoff))?;
        self.send_cached_cc(midi, CC_TIMBRE,    unit_float_to_cc(timbre))?;
        self.send_cached_cc(midi, CC_FX,        unit_float_to_cc(fx))?;
        self.send_cached_cc(midi, CC_RESONANCE, unit_float_to_cc(resonance))?;

        Ok(())
    }

    pub fn trigger_note(
        &mut self,
        midi: &mut MidiOutputConnection,
        channel: u8,
        note: u8,
        velocity: u8,
        duration: Duration,
    ) -> Result<(), AppError> {
        send_note_on(midi, channel, note, velocity)?;
        self.active_notes.push(ActiveNote {
            channel,
            note,
            note_off_at: Instant::now() + duration,
        });
        Ok(())
    }

    pub fn tick(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        self.engine.tick();

        let cutoff = unit_float_to_cc(self.engine.current_idle_cutoff_hint());
        self.send_cached_cc(midi, CC_EXTRA, cutoff)?;

        let now = Instant::now();
        let mut remaining = Vec::with_capacity(self.active_notes.len());
        for active in self.active_notes.drain(..) {
            if now >= active.note_off_at {
                send_note_off(midi, active.channel, active.note)?;
            } else {
                remaining.push(active);
            }
        }
        self.active_notes = remaining;

        Ok(())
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
