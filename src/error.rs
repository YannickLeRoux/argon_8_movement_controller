use midir::{MidiInput, MidiOutput};
use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Debug)]
pub enum AppError {
    Io(std::io::Error),
    MidiInit(midir::InitError),
    MidiConnect(midir::ConnectError<MidiOutput>),
    MidiInputConnect(midir::ConnectError<MidiInput>),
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
            AppError::MidiConnect(err) => write!(f, "MIDI output connection error: {err}"),
            AppError::MidiInputConnect(err) => write!(f, "MIDI input connection error: {err}"),
            AppError::MidiSend(err) => write!(f, "MIDI send error: {err}"),
            AppError::Osc(err) => write!(f, "OSC decode error: {err}"),
            AppError::NoMidiPorts => write!(f, "No MIDI ports found"),
            AppError::MidiPortNotFound { hint } => {
                write!(f, "Could not find a MIDI port matching \"{hint}\"")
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
            AppError::MidiInputConnect(err) => Some(err),
            AppError::MidiSend(err) => Some(err),
            AppError::Osc(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(v: std::io::Error) -> Self {
        AppError::Io(v)
    }
}
impl From<midir::InitError> for AppError {
    fn from(v: midir::InitError) -> Self {
        AppError::MidiInit(v)
    }
}
impl From<midir::ConnectError<MidiOutput>> for AppError {
    fn from(v: midir::ConnectError<MidiOutput>) -> Self {
        AppError::MidiConnect(v)
    }
}
impl From<midir::ConnectError<MidiInput>> for AppError {
    fn from(v: midir::ConnectError<MidiInput>) -> Self {
        AppError::MidiInputConnect(v)
    }
}
impl From<midir::SendError> for AppError {
    fn from(v: midir::SendError) -> Self {
        AppError::MidiSend(v)
    }
}
impl From<rosc::OscError> for AppError {
    fn from(v: rosc::OscError) -> Self {
        AppError::Osc(v)
    }
}
