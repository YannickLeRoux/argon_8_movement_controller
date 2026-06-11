# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Communication style

Be terse and direct. Use the fewest words needed to be understood — answer first, skip preamble and filler.

## What this project is

A Rust CLI tool that translates phone motion into MIDI. It receives accelerometer data from a phone running **TouchOSC** over UDP/OSC on port 8000, then sends MIDI CC and note messages to an **ASM Argon8** synthesizer. A MIDI input thread also reads which note is being played on the Argon8 keyboard (used by ChordRise mode).

The hardware target is hardcoded: MIDI ports are matched by the substring `"ARGON"` (case-insensitive).

## Commands

```bash
cargo build           # compile
cargo run             # build and run (requires Argon8 connected via USB-MIDI)
cargo clippy          # lint
```

There are no tests. The main loop runs at ~20 ms ticks (`MAIN_LOOP_POLL_TIMEOUT_MS = 20`).

## Architecture

The main loop in `main.rs` does two things each iteration:
1. `controller.tick()` — advances time-based state (LFOs, note-off timers, intensity decay)
2. `socket.recv_from()` — processes one incoming OSC packet (non-blocking, times out after 20 ms)

All OSC dispatch and MIDI output flow through `MovementController` in `controller.rs`.

### Performance modes (`src/modes/`)

`PerformanceMode` is a top-level enum cycled with `/button1`. Each variant has its own state struct in `src/modes/`:

| Mode | File | What it does |
|---|---|---|
| `WhooshSculpt` | `whoosh.rs` | Motion energy drives filter/FX CCs. Shake triggers a note. Has 5 sub-modes (AiryRise, DarkDive, Shimmer, Punch, Wide) cycled with the same button (the controller cycles the outer mode; the WhooshEngine cycles its own inner mode — currently these are wired separately via the `/button2` path which only triggers a note; see `WhooshEngine::next_mode`). |
| `PitchRide` | `pitch_ride.rs` | Y tilt = pitch bend (±1 oct); X tilt = vibrato depth. No notes from phone. Requires Argon8 pitch bend range set to 12 semitones. |
| `ChordRise` | `chord_rise.rs` | Y height builds a 5-note quartal chord one note at a time. Root follows the last Note On from the keyboard via `SharedNote`. |
| `AuraDrift` | `aura_drift.rs` | Pad mode for a dancer. X tilt picks a pentatonic chord centre; motion energy blooms chord density (1 drone → 4 voices); Y height sets brightness/FX. Re-voices one note per packet for smooth glides; breath LFO keeps the filter alive when still. Fixed root, no keyboard needed. |

### Signal processing (`src/dsp.rs`)

Three reusable primitives used by all modes:
- `SmoothValue` — exponential moving average (alpha parameter controls lag)
- `MotionEnergy` — frame-delta magnitude with EMA smoothing
- `ShakeDetector` — threshold + cooldown detector

Utility functions: `apply_deadzone`, `unit_float_to_cc`, `positive_unit`, `float_to_pitch_bend_14bit`.

### OSC protocol

Incoming messages from TouchOSC:
- `/accxyz` — three floats: x, y, z accelerometer values (range approximately −1.0 to +1.0)
- `/button1` — press: cycle `PerformanceMode`
- `/button2` — press: trigger note in WhooshSculpt
- `/button3` — press: MIDI panic (all notes off + 2 s mute window)

### MIDI

`midi.rs` provides raw send helpers: `send_cc`, `send_note_on`, `send_note_off`, `send_pitch_bend_raw`, `send_panic`.

`midi_input.rs` runs a background callback thread that writes the last Note On number into a `SharedNote` (`Arc<Mutex<u8>>`). The connection object must stay alive for the duration of the program — it is kept in `main()` as `_midi_in_conn`.

### Argon8 CC reference

Full chart is in `argon8.pdf` (MIDI CC Implementation Chart, page 48–49). Key CCs for synthesis / motion control:

| CC | Argon8 parameter | Used as in code |
|---|---|---|
| 1  | Mod Wheel | — |
| 3  | WavMod 1 | — |
| 12 | Distortion | `CC_EXTRA` (idle cutoff hint) |
| 13 | WavMod 2 | — |
| 16 | Osc1 Shape | — |
| 17 | Osc2 Shape | `CC_TIMBRE` |
| 18 | Osc Mix | — |
| 19 | OscMod | — |
| 20 | Spread | — |
| 33 | Morph | — |
| 34 | Cutoff | `CC_CUTOFF` |
| 35 | Resonance | `CC_RESONANCE` |
| 73 | FX Amount | — |
| 91 | ModSlot 4 Depth | `CC_FX` |
| 116 | Joystick X+ | — |
| 117 | Joystick X- | — |
| 118 | Joystick Y- | — |
| 120 | All Sound Off | used in `send_panic` |
| 123 | All Notes Off | used in `send_panic` |

Note: CC 91 (ModSlot 4 Depth) only acts as an FX send if that mod slot is configured to route to an FX parameter on the synth.

## Adding a new mode

1. Create `src/modes/<name>.rs` with a `<Name>State` struct implementing `handle_accel(...)` and `tick(...)`
2. Add `pub mod <name>;` to `src/modes/mod.rs`
3. Add a variant to `PerformanceMode` in `controller.rs` and wire it into `next()`, `name()`, `handle_packet` (for cleanup on exit), `handle_accel`, and `tick`
4. If the mode holds notes, implement an `all_notes_off` method and call it from `OSC_BUTTON_NEXT_MODE` and `OSC_BUTTON_PANIC` handlers
