// ── Signal processing primitives ──────────────────────────────────────────────

pub struct SmoothValue {
    current: f32,
    alpha: f32,
}

impl SmoothValue {
    pub fn new(alpha: f32) -> Self {
        Self { current: 0.0, alpha: alpha.clamp(0.0, 1.0) }
    }

    pub fn update(&mut self, target: f32) -> f32 {
        self.current = self.alpha * target + (1.0 - self.alpha) * self.current;
        self.current
    }
}

// ─────────────────────────────────────────────────────────────────────────────

pub struct MotionEnergy {
    prev_x: f32,
    prev_y: f32,
    prev_z: f32,
    energy: f32,
    alpha: f32,
}

impl MotionEnergy {
    pub fn new(alpha: f32) -> Self {
        Self { prev_x: 0.0, prev_y: 0.0, prev_z: 0.0, energy: 0.0, alpha: alpha.clamp(0.0, 1.0) }
    }

    pub fn update(&mut self, x: f32, y: f32, z: f32) -> f32 {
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

// ─────────────────────────────────────────────────────────────────────────────

use std::time::{Duration, Instant};

pub struct ShakeDetector {
    threshold: f32,
    cooldown: Duration,
    last_fire: Instant,
}

impl ShakeDetector {
    pub fn new(threshold: f32, cooldown: Duration) -> Self {
        Self {
            threshold,
            cooldown,
            last_fire: Instant::now() - cooldown,
        }
    }

    pub fn detect(&mut self, x: f32, y: f32, z: f32) -> bool {
        let magnitude = (x * x + y * y + z * z).sqrt();
        if magnitude > self.threshold && self.last_fire.elapsed() >= self.cooldown {
            self.last_fire = Instant::now();
            true
        } else {
            false
        }
    }
}

// ── Math helpers ──────────────────────────────────────────────────────────────

pub fn apply_deadzone(x: f32, deadzone: f32) -> f32 {
    if x.abs() < deadzone { 0.0 } else { x }
}

pub fn unit_float_to_cc(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 127.0).round() as u8
}

pub fn positive_unit(v: f32) -> f32 {
    v.max(0.0).clamp(0.0, 1.0)
}

/// Map [-1.0, +1.0] to a 14-bit pitch bend word (0–16383, centre = 8192).
pub fn float_to_pitch_bend_14bit(v: f32) -> u16 {
    let clamped = v.clamp(-1.0, 1.0);
    ((clamped * 8191.0 + 8192.0).round() as i32).clamp(0, 16383) as u16
}
