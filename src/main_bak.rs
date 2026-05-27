use midir::{MidiOutput, MidiOutputConnection};
use rosc::{OscMessage, OscPacket, OscType, decoder};
use std::collections::HashMap;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::net::UdpSocket;
use std::thread;
use std::time::{Duration, Instant};

const OSC_BIND_ADDR: &str = "0.0.0.0:8000";
const OSC_ADDRESS_ACCEL: &str = "/accxyz";
const OSC_BUTTON_NEXT_MODE: &str = "/button1";
const OSC_BUTTON_TRIGGER_NOTE: &str = "/button2";

const MIDI_CHANNEL: u8 = 0; // channel 1
const CC_CUTOFF: u8 = 34;
const CC_TIMBRE: u8 = 17;
const CC_FX: u8 = 91;
const CC_RESONANCE: u8 = 35;
const CC_EXTRA: u8 = 12;

const SHAKE_NOTE: u8 = 62;
const SHAKE_VELOCITY: u8 = 105;
const NOTE_DURATION_MS: u64 = 180;

const SMOOTHING_ALPHA: f32 = 0.18;
const DEADZONE: f32 = 0.08;
const ENERGY_ALPHA: f32 = 0.22;
const SHAKE_THRESHOLD: f32 = 1.45;
const SHAKE_COOLDOWN_MS: u64 = 320;

const MIDI_CHANGE_THRESHOLD: u8 = 1;
const MAIN_LOOP_POLL_TIMEOUT_MS: u64 = 20;

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        let mut source = err.source();
        while let Some(s) = source {
            eprintln!("  caused by: {s}");
            source = s.source();
        }
        std::process::exit(1);
    }
}

fn run() -> Result<(), AppError> {
    let mut midi = open_midi_output("ARGON")?;
    let socket = bind_udp_socket(OSC_BIND_ADDR)?;

    println!("Listening for OSC on {OSC_BIND_ADDR}");
    println!("Expecting accelerometer on {OSC_ADDRESS_ACCEL}");
    println!("Mode button: {OSC_BUTTON_NEXT_MODE}");
    println!("Manual note trigger: {OSC_BUTTON_TRIGGER_NOTE}");

    let mut controller = MovementController::new();
    let mut buf = [0u8; 2048];

    loop {
        controller.tick(&mut midi)?;

        match socket.recv_from(&mut buf) {
            Ok((size, from)) => {
                let packet = match decoder::decode_udp(&buf[..size]) {
                    Ok((_, packet)) => packet,
                    Err(err) => {
                        eprintln!("Ignoring invalid OSC packet from {from}: {err}");
                        continue;
                    }
                };

                if let Err(err) = controller.handle_packet(packet, &mut midi) {
                    eprintln!("Packet handling error from {from}: {err}");
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => return Err(AppError::Io(err)),
        }
    }
}

fn bind_udp_socket(addr: &str) -> Result<UdpSocket, AppError> {
    let socket = UdpSocket::bind(addr)?;
    socket.set_read_timeout(Some(Duration::from_millis(MAIN_LOOP_POLL_TIMEOUT_MS)))?;
    Ok(socket)
}

fn open_midi_output(port_name_hint: &str) -> Result<MidiOutputConnection, AppError> {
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

#[derive(Debug)]
enum AppError {
    Io(std::io::Error),
    MidiInit(midir::InitError),
    MidiConnect(midir::ConnectError<MidiOutput>),
    MidiSend(midir::SendError),
    Osc(rosc::OscError),
    NoMidiPorts,
    MidiPortNotFound { hint: String },
    InvalidAccelMessage(&'static str),
}

impl Display for AppError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::Io(err) => write!(f, "I/O error: {err}"),
            AppError::MidiInit(err) => write!(f, "MIDI init error: {err}"),
            AppError::MidiConnect(err) => write!(f, "MIDI connection error: {err}"),
            AppError::MidiSend(err) => write!(f, "MIDI send error: {err}"),
            AppError::Osc(err) => write!(f, "OSC decode error: {err}"),
            AppError::NoMidiPorts => write!(f, "No MIDI output ports found"),
            AppError::MidiPortNotFound { hint } => {
                write!(f, "Could not find a MIDI output port matching \"{hint}\"")
            }
            AppError::InvalidAccelMessage(msg) => {
                write!(f, "Invalid accelerometer message: {msg}")
            }
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            AppError::Io(err) => Some(err),
            AppError::MidiInit(err) => Some(err),
            AppError::MidiConnect(err) => Some(err),
            AppError::MidiSend(err) => Some(err),
            AppError::Osc(err) => Some(err),
            AppError::NoMidiPorts => None,
            AppError::MidiPortNotFound { .. } => None,
            AppError::InvalidAccelMessage(_) => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        AppError::Io(value)
    }
}

impl From<midir::InitError> for AppError {
    fn from(value: midir::InitError) -> Self {
        AppError::MidiInit(value)
    }
}

impl From<midir::ConnectError<MidiOutput>> for AppError {
    fn from(value: midir::ConnectError<MidiOutput>) -> Self {
        AppError::MidiConnect(value)
    }
}

impl From<midir::SendError> for AppError {
    fn from(value: midir::SendError) -> Self {
        AppError::MidiSend(value)
    }
}

impl From<rosc::OscError> for AppError {
    fn from(value: rosc::OscError) -> Self {
        AppError::Osc(value)
    }
}

struct MovementController {
    smooth_x: SmoothValue,
    smooth_y: SmoothValue,
    energy: MotionEnergy,
    shake: ShakeDetector,
    whoosh: WhooshEngine,
    active_notes: Vec<ActiveNote>,
    midi_cache: HashMap<u8, u8>,
}

impl MovementController {
    fn new() -> Self {
        Self {
            smooth_x: SmoothValue::new(SMOOTHING_ALPHA),
            smooth_y: SmoothValue::new(SMOOTHING_ALPHA),
            energy: MotionEnergy::new(ENERGY_ALPHA),
            shake: ShakeDetector::new(SHAKE_THRESHOLD, Duration::from_millis(SHAKE_COOLDOWN_MS)),
            whoosh: WhooshEngine::new(),
            active_notes: Vec::new(),
            midi_cache: HashMap::new(),
        }
    }

    fn handle_packet(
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
            OSC_ADDRESS_ACCEL => self.handle_accel_message(msg, midi),
            OSC_BUTTON_NEXT_MODE => {
                if osc_button_pressed(&msg.args) {
                    self.whoosh.next_mode();
                    println!("Whoosh mode: {}", self.whoosh.mode_name());
                }
                Ok(())
            }
            OSC_BUTTON_TRIGGER_NOTE => {
                if osc_button_pressed(&msg.args) {
                    self.note_on_for_duration(
                        midi,
                        MIDI_CHANNEL,
                        SHAKE_NOTE,
                        SHAKE_VELOCITY,
                        Duration::from_millis(NOTE_DURATION_MS),
                    )?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn handle_accel_message(
        &mut self,
        msg: OscMessage,
        midi: &mut MidiOutputConnection,
    ) -> Result<(), AppError> {
        let (raw_x, raw_y, raw_z) = parse_accel_xyz(&msg.args)?;

        let x = self.smooth_x.update(apply_deadzone(raw_x, DEADZONE));
        let y = self.smooth_y.update(apply_deadzone(raw_y, DEADZONE));
        let motion_energy = self.energy.update(raw_x, raw_y, raw_z);

        let whoosh_state = self.whoosh.update(raw_x, raw_y, raw_z, motion_energy);

        let base_cutoff = ((x + 1.0) * 0.5 * 0.50 + 0.15).clamp(0.0, 1.0);
        let base_timbre = ((y + 1.0) * 0.5).clamp(0.0, 1.0);

        let cutoff = (base_cutoff + whoosh_state.cutoff_boost).clamp(0.0, 1.0);
        let timbre = (base_timbre + whoosh_state.timbre_boost).clamp(0.0, 1.0);
        let fx = (0.10 + whoosh_state.fx_boost).clamp(0.0, 1.0);
        let resonance = (0.10 + whoosh_state.resonance_boost).clamp(0.0, 1.0);
        let extra = whoosh_state.extra.clamp(0.0, 1.0);

        self.send_cached_cc(midi, CC_CUTOFF, unit_float_to_cc(cutoff))?;
        self.send_cached_cc(midi, CC_TIMBRE, unit_float_to_cc(timbre))?;
        self.send_cached_cc(midi, CC_FX, unit_float_to_cc(fx))?;
        self.send_cached_cc(midi, CC_RESONANCE, unit_float_to_cc(resonance))?;
        // self.send_cached_cc(midi, CC_EXTRA, unit_float_to_cc(extra))?;

        // if self.shake.detect(raw_x, raw_y, raw_z) {
        //     let velocity = unit_float_to_cc((0.55 + motion_energy * 0.45).clamp(0.0, 1.0));
        //     self.note_on_for_duration(
        //         midi,
        //         MIDI_CHANNEL,
        //         SHAKE_NOTE,
        //         velocity.max(40),
        //         Duration::from_millis(NOTE_DURATION_MS),
        //     )?;
        // }

        Ok(())
    }

    fn tick(&mut self, midi: &mut MidiOutputConnection) -> Result<(), AppError> {
        self.whoosh.tick();

        let cutoff = unit_float_to_cc(self.whoosh.current_idle_cutoff_hint());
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

    fn note_on_for_duration(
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

struct ActiveNote {
    channel: u8,
    note: u8,
    note_off_at: Instant,
}

#[derive(Clone, Copy, Debug)]
enum WhooshMode {
    AiryRise,
    DarkDive,
    Shimmer,
    Punch,
    Wide,
}

impl WhooshMode {
    fn next(self) -> Self {
        match self {
            WhooshMode::AiryRise => WhooshMode::DarkDive,
            WhooshMode::DarkDive => WhooshMode::Shimmer,
            WhooshMode::Shimmer => WhooshMode::Punch,
            WhooshMode::Punch => WhooshMode::Wide,
            WhooshMode::Wide => WhooshMode::AiryRise,
        }
    }

    fn name(self) -> &'static str {
        match self {
            WhooshMode::AiryRise => "AiryRise",
            WhooshMode::DarkDive => "DarkDive",
            WhooshMode::Shimmer => "Shimmer",
            WhooshMode::Punch => "Punch",
            WhooshMode::Wide => "Wide",
        }
    }
}

struct WhooshEngine {
    mode: WhooshMode,
    intensity: f32,
    direction_y: f32,
    shimmer_phase: f32,
}

impl WhooshEngine {
    fn new() -> Self {
        Self {
            mode: WhooshMode::AiryRise,
            intensity: 0.0,
            direction_y: 0.0,
            shimmer_phase: 0.0,
        }
    }

    fn next_mode(&mut self) {
        self.mode = self.mode.next();
    }

    fn mode_name(&self) -> &'static str {
        self.mode.name()
    }

    fn update(&mut self, x: f32, y: f32, _z: f32, energy: f32) -> WhooshState {
        self.direction_y = y.clamp(-1.0, 1.0);
        self.shimmer_phase += 0.18;

        let rise_scale = match self.mode {
            WhooshMode::AiryRise => 1.8,
            WhooshMode::DarkDive => 1.4,
            WhooshMode::Shimmer => 1.7,
            WhooshMode::Punch => 2.2,
            WhooshMode::Wide => 1.9,
        };

        let target = (energy * rise_scale).clamp(0.0, 1.0);
        if target > self.intensity {
            self.intensity = target;
        }

        let shimmer = ((self.shimmer_phase.sin() + 1.0) * 0.5) * self.intensity * 0.25;
        let horizontal = x.abs().clamp(0.0, 1.0) * self.intensity;

        match self.mode {
            WhooshMode::AiryRise => {
                let upward = positive_unit(self.direction_y);
                WhooshState {
                    cutoff_boost: self.intensity * 0.70 + upward * 0.12,
                    timbre_boost: self.intensity * 0.35,
                    fx_boost: self.intensity * 0.60,
                    resonance_boost: self.intensity * 0.15,
                    extra: shimmer + horizontal * 0.20,
                }
            }
            WhooshMode::DarkDive => {
                let downward = positive_unit(-self.direction_y);
                WhooshState {
                    cutoff_boost: self.intensity * 0.20,
                    timbre_boost: 0.05,
                    fx_boost: self.intensity * 0.38,
                    resonance_boost: self.intensity * 0.30 + downward * 0.18,
                    extra: downward * self.intensity * 0.65,
                }
            }
            WhooshMode::Shimmer => WhooshState {
                cutoff_boost: self.intensity * 0.55,
                timbre_boost: self.intensity * 0.40 + shimmer,
                fx_boost: self.intensity * 0.78,
                resonance_boost: self.intensity * 0.10,
                extra: shimmer + self.intensity * 0.30,
            },
            WhooshMode::Punch => WhooshState {
                cutoff_boost: self.intensity * 0.82,
                timbre_boost: self.intensity * 0.18,
                fx_boost: self.intensity * 0.22,
                resonance_boost: self.intensity * 0.42,
                extra: self.intensity * 0.55,
            },
            WhooshMode::Wide => WhooshState {
                cutoff_boost: self.intensity * 0.64 + horizontal * 0.10,
                timbre_boost: self.intensity * 0.28 + horizontal * 0.12,
                fx_boost: self.intensity * 0.55,
                resonance_boost: self.intensity * 0.12,
                extra: horizontal * 0.35 + self.intensity * 0.25,
            },
        }
    }

    fn tick(&mut self) {
        let decay = match self.mode {
            WhooshMode::AiryRise => 0.945,
            WhooshMode::DarkDive => 0.952,
            WhooshMode::Shimmer => 0.960,
            WhooshMode::Punch => 0.915,
            WhooshMode::Wide => 0.950,
        };

        self.intensity = (self.intensity * decay).clamp(0.0, 1.0);
    }

    fn current_idle_cutoff_hint(&self) -> f32 {
        0.08 + self.intensity * 0.20
    }
}

struct WhooshState {
    cutoff_boost: f32,
    timbre_boost: f32,
    fx_boost: f32,
    resonance_boost: f32,
    extra: f32,
}

struct SmoothValue {
    current: f32,
    alpha: f32,
}

impl SmoothValue {
    fn new(alpha: f32) -> Self {
        Self {
            current: 0.0,
            alpha: alpha.clamp(0.0, 1.0),
        }
    }

    fn update(&mut self, target: f32) -> f32 {
        self.current = self.alpha * target + (1.0 - self.alpha) * self.current;
        self.current
    }
}

struct MotionEnergy {
    prev_x: f32,
    prev_y: f32,
    prev_z: f32,
    energy: f32,
    alpha: f32,
}

impl MotionEnergy {
    fn new(alpha: f32) -> Self {
        Self {
            prev_x: 0.0,
            prev_y: 0.0,
            prev_z: 0.0,
            energy: 0.0,
            alpha: alpha.clamp(0.0, 1.0),
        }
    }

    fn update(&mut self, x: f32, y: f32, z: f32) -> f32 {
        let dx = x - self.prev_x;
        let dy = y - self.prev_y;
        let dz = z - self.prev_z;

        let instant = (dx * dx + dy * dy + dz * dz).sqrt();
        self.energy = self.alpha * instant + (1.0 - self.alpha) * self.energy;

        self.prev_x = x;
        self.prev_y = y;
        self.prev_z = z;

        self.energy.clamp(0.0, 1.0)
    }
}

struct ShakeDetector {
    threshold: f32,
    cooldown: Duration,
    last_fire: Instant,
}

impl ShakeDetector {
    fn new(threshold: f32, cooldown: Duration) -> Self {
        Self {
            threshold,
            cooldown,
            last_fire: Instant::now() - cooldown,
        }
    }

    fn detect(&mut self, x: f32, y: f32, z: f32) -> bool {
        let magnitude = (x * x + y * y + z * z).sqrt();
        if magnitude > self.threshold && self.last_fire.elapsed() >= self.cooldown {
            self.last_fire = Instant::now();
            true
        } else {
            false
        }
    }
}

fn parse_accel_xyz(args: &[OscType]) -> Result<(f32, f32, f32), AppError> {
    if args.len() < 3 {
        return Err(AppError::InvalidAccelMessage(
            "expected at least 3 numeric arguments",
        ));
    }

    let x = osc_arg_to_f32(&args[0]).ok_or(AppError::InvalidAccelMessage(
        "first argument is not numeric",
    ))?;
    let y = osc_arg_to_f32(&args[1]).ok_or(AppError::InvalidAccelMessage(
        "second argument is not numeric",
    ))?;
    let z = osc_arg_to_f32(&args[2]).ok_or(AppError::InvalidAccelMessage(
        "third argument is not numeric",
    ))?;

    Ok((x, y, z))
}

fn osc_arg_to_f32(arg: &OscType) -> Option<f32> {
    match arg {
        OscType::Float(v) => Some(*v),
        OscType::Double(v) => Some(*v as f32),
        OscType::Int(v) => Some(*v as f32),
        OscType::Long(v) => Some(*v as f32),
        _ => None,
    }
}

fn osc_button_pressed(args: &[OscType]) -> bool {
    match args.first() {
        Some(OscType::Float(v)) => *v > 0.5,
        Some(OscType::Double(v)) => *v > 0.5,
        Some(OscType::Int(v)) => *v != 0,
        Some(OscType::Long(v)) => *v != 0,
        Some(OscType::Bool(v)) => *v,
        _ => false,
    }
}

fn apply_deadzone(x: f32, deadzone: f32) -> f32 {
    if x.abs() < deadzone { 0.0 } else { x }
}

fn unit_float_to_cc(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 127.0).round() as u8
}

fn positive_unit(v: f32) -> f32 {
    v.max(0.0).clamp(0.0, 1.0)
}

fn send_cc(
    midi: &mut MidiOutputConnection,
    channel: u8,
    control: u8,
    value: u8,
) -> Result<(), AppError> {
    let status = 0xB0 | (channel & 0x0F);
    midi.send(&[status, control, value])?;
    Ok(())
}

fn send_note_on(
    midi: &mut MidiOutputConnection,
    channel: u8,
    note: u8,
    velocity: u8,
) -> Result<(), AppError> {
    let status = 0x90 | (channel & 0x0F);
    midi.send(&[status, note, velocity])?;
    Ok(())
}

fn send_note_off(midi: &mut MidiOutputConnection, channel: u8, note: u8) -> Result<(), AppError> {
    let status = 0x80 | (channel & 0x0F);
    midi.send(&[status, note, 0])?;
    Ok(())
}
