mod argon8;
mod controller;
mod dsp;
mod error;
mod midi;
mod midi_input;
mod modes;
mod osc;

use rosc::decoder;
use std::error::Error;

use controller::MovementController;
use error::AppError;
use midi::open_midi_output;
use midi_input::open_midi_input;
use osc::bind_udp_socket;

const OSC_BIND_ADDR: &str = "0.0.0.0:8000";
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
    let mut midi_out = open_midi_output("ARGON")?;

    // Open MIDI input to track which note is being played on the keyboard.
    // The connection must stay alive for the duration of the program.
    let (_midi_in_conn, shared_note) = open_midi_input("ARGON")?;

    let socket = bind_udp_socket(OSC_BIND_ADDR, MAIN_LOOP_POLL_TIMEOUT_MS)?;

    println!("Listening for OSC on {OSC_BIND_ADDR}");
    println!("Cycle performance mode : /button1");
    println!("Manual note trigger    : /button2  (WhooshSculpt only)");
    println!("Panic                  : /button3");

    let mut controller = MovementController::new(shared_note);
    let mut buf = [0u8; 2048];

    loop {
        controller.tick(&mut midi_out)?;

        match socket.recv_from(&mut buf) {
            Ok((size, from)) => {
                let packet = match decoder::decode_udp(&buf[..size]) {
                    Ok((_, packet)) => packet,
                    Err(err) => {
                        eprintln!("Ignoring invalid OSC packet from {from}: {err}");
                        continue;
                    }
                };

                if let Err(err) = controller.handle_packet(packet, &mut midi_out) {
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
