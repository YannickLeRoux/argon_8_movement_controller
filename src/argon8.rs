// Argon8 MIDI CC implementation chart (manual p.48–49).
// All values are for MIDI channel 0 (0-indexed).
#![allow(dead_code)]

// ── Oscillators ───────────────────────────────────────────────────────────────
pub const CC_OSC1_TUNE: u8      = 14;
pub const CC_OSC1_FINE: u8      = 15;
pub const CC_OSC1_SHAPE: u8     = 16;
pub const CC_OSC1_BANK: u8      = 62;
pub const CC_OSC2_TUNE: u8      = 30;
pub const CC_OSC2_FINE: u8      = 31;
pub const CC_OSC2_SHAPE: u8     = 17;
pub const CC_OSC2_BANK: u8      = 63;
pub const CC_OSC_MIX: u8        = 18;
pub const CC_OSC_MOD: u8        = 19;
pub const CC_OSC_MOD_MODE: u8   = 21;
pub const CC_WAV_MOD_1: u8      = 3;
pub const CC_WAV_MOD_2: u8      = 13;
pub const CC_OCTAVE: u8         = 40;
pub const CC_SPREAD: u8         = 20;

// ── Filter ────────────────────────────────────────────────────────────────────
pub const CC_CUTOFF: u8         = 34;
pub const CC_RESONANCE: u8      = 35;
pub const CC_MORPH: u8          = 33;
pub const CC_FILTER_TYPE: u8    = 42;

// ── Envelopes ─────────────────────────────────────────────────────────────────
pub const CC_AEG_ATTACK: u8     = 26;
pub const CC_AEG_DECAY: u8      = 27;
pub const CC_AEG_SUSTAIN: u8    = 28;
pub const CC_AEG_RELEASE: u8    = 29;
pub const CC_AEG_DEPTH: u8      = 51;

pub const CC_FEG_ATTACK: u8     = 22;
pub const CC_FEG_DECAY: u8      = 23;
pub const CC_FEG_SUSTAIN: u8    = 24;
pub const CC_FEG_RELEASE: u8    = 25;
pub const CC_FEG_AMOUNT: u8     = 32;

pub const CC_MEG_ATTACK: u8     = 43;
pub const CC_MEG_DECAY: u8      = 44;
pub const CC_MEG_SUSTAIN: u8    = 45;
pub const CC_MEG_RELEASE: u8    = 46;
pub const CC_MEG_DEPTH: u8      = 49;

pub const CC_ALL_EG_ATTACK: u8  = 84;
pub const CC_ALL_EG_DECAY: u8   = 85;
pub const CC_ALL_EG_SUSTAIN: u8 = 86;
pub const CC_ALL_EG_RELEASE: u8 = 87;

// ── LFOs ──────────────────────────────────────────────────────────────────────
pub const CC_LFO1_RATE: u8      = 36;
pub const CC_LFO1_DEPTH: u8     = 37;
pub const CC_LFO1_SHAPE: u8     = 39;
pub const CC_LFO1_MODE: u8      = 56;
pub const CC_LFO1_MIDI_SYNC: u8 = 52;

pub const CC_LFO2_RATE: u8      = 47;
pub const CC_LFO2_DEPTH: u8     = 48;
pub const CC_LFO2_SHAPE: u8     = 50;
pub const CC_LFO2_MODE: u8      = 57;
pub const CC_LFO2_MIDI_SYNC: u8 = 54;

// ── FX ────────────────────────────────────────────────────────────────────────
pub const CC_FX_AMOUNT: u8      = 73;
pub const CC_DISTORTION: u8     = 12;
pub const CC_AUDIO_IN: u8       = 83;

// ── Modulation slots (depth) ──────────────────────────────────────────────────
pub const CC_MOD1_DEPTH: u8     = 88;
pub const CC_MOD2_DEPTH: u8     = 89;
pub const CC_MOD3_DEPTH: u8     = 90;
pub const CC_MOD4_DEPTH: u8     = 91;
pub const CC_MOD5_DEPTH: u8     = 92;
pub const CC_MOD6_DEPTH: u8     = 93;
pub const CC_MOD7_DEPTH: u8     = 94;
pub const CC_MOD8_DEPTH: u8     = 95;

// ── Modulation slots (source / dest) ─────────────────────────────────────────
pub const CC_MOD1_SOURCE: u8    = 100;
pub const CC_MOD2_SOURCE: u8    = 101;
pub const CC_MOD3_SOURCE: u8    = 102;
pub const CC_MOD4_SOURCE: u8    = 103;
pub const CC_MOD5_SOURCE: u8    = 104;
pub const CC_MOD6_SOURCE: u8    = 105;
pub const CC_MOD7_SOURCE: u8    = 106;
pub const CC_MOD8_SOURCE: u8    = 107;

pub const CC_MOD1_DEST: u8      = 108;
pub const CC_MOD2_DEST: u8      = 109;
pub const CC_MOD3_DEST: u8      = 110;
pub const CC_MOD4_DEST: u8      = 111;
pub const CC_MOD5_DEST: u8      = 112;
pub const CC_MOD6_DEST: u8      = 113;
pub const CC_MOD7_DEST: u8      = 114;
pub const CC_MOD8_DEST: u8      = 115;

// ── Performance / global ──────────────────────────────────────────────────────
pub const CC_MOD_WHEEL: u8      = 1;
pub const CC_GLIDE: u8          = 5;
pub const CC_MAIN_VOLUME: u8    = 7;
pub const CC_VOICE_MODE: u8     = 9;
pub const CC_EXPRESSION_PEDAL: u8 = 11;
pub const CC_PATCH_GAIN: u8     = 119;
pub const CC_TRANSPOSE: u8      = 75;
pub const CC_CHORD_MODE: u8     = 96;
pub const CC_SUSTAIN_PEDAL: u8  = 64;
pub const CC_RANDOMISE_PATCH: u8 = 121;

// ── Joystick ──────────────────────────────────────────────────────────────────
// X axis = pitch bend by default (can be disabled in settings).
// Y+ = Mod Wheel (CC1); Y- = CC118.
pub const CC_JOYSTICK_X_PLUS: u8  = 116;
pub const CC_JOYSTICK_X_MINUS: u8 = 117;
pub const CC_JOYSTICK_Y_MINUS: u8 = 118;

// ── MIDI system ───────────────────────────────────────────────────────────────
pub const CC_ALL_SOUND_OFF: u8  = 120;
pub const CC_ALL_NOTES_OFF: u8  = 123;
pub const CC_OMNI_OFF: u8       = 124;
pub const CC_OMNI_ON: u8        = 125;
