use rosc::OscType;
use std::net::UdpSocket;
use std::time::Duration;
use crate::error::AppError;

pub fn bind_udp_socket(addr: &str, timeout_ms: u64) -> Result<UdpSocket, AppError> {
    let socket = UdpSocket::bind(addr)?;
    socket.set_read_timeout(Some(Duration::from_millis(timeout_ms)))?;
    Ok(socket)
}

pub fn parse_accel_xyz(args: &[OscType]) -> Result<(f32, f32, f32), AppError> {
    if args.len() < 3 {
        return Err(AppError::InvalidAccelMessage("expected at least 3 numeric arguments"));
    }
    let x = osc_arg_to_f32(&args[0])
        .ok_or(AppError::InvalidAccelMessage("first argument is not numeric"))?;
    let y = osc_arg_to_f32(&args[1])
        .ok_or(AppError::InvalidAccelMessage("second argument is not numeric"))?;
    let z = osc_arg_to_f32(&args[2])
        .ok_or(AppError::InvalidAccelMessage("third argument is not numeric"))?;
    Ok((x, y, z))
}

pub fn osc_arg_to_f32(arg: &OscType) -> Option<f32> {
    match arg {
        OscType::Float(v)  => Some(*v),
        OscType::Double(v) => Some(*v as f32),
        OscType::Int(v)    => Some(*v as f32),
        OscType::Long(v)   => Some(*v as f32),
        _ => None,
    }
}

pub fn osc_button_pressed(args: &[OscType]) -> bool {
    match args.first() {
        Some(OscType::Float(v))  => *v > 0.5,
        Some(OscType::Double(v)) => *v > 0.5,
        Some(OscType::Int(v))    => *v != 0,
        Some(OscType::Long(v))   => *v != 0,
        Some(OscType::Bool(v))   => *v,
        _ => false,
    }
}
