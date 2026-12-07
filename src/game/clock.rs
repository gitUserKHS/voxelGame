use crate::world::types::DVec3;
use std::f64::consts::TAU;

pub const TICKS_PER_DAY: f64 = 24000.0;
pub const DEFAULT_TICKS_PER_SECOND: f64 = 20.0;

#[derive(Clone, Debug)]
pub struct WorldClock {
    ticks: f64,
    ticks_per_second: f64,
    pub paused: bool,
}

impl Default for WorldClock {
    fn default() -> Self {
        Self::new(1800.0, DEFAULT_TICKS_PER_SECOND)
    }
}

impl WorldClock {
    pub fn new(ticks: f64, ticks_per_second: f64) -> Self {
        Self {
            ticks: normalize_ticks(ticks),
            ticks_per_second: if ticks_per_second.is_finite() {
                ticks_per_second.max(0.0)
            } else {
                DEFAULT_TICKS_PER_SECOND
            },
            paused: false,
        }
    }

    #[inline]
    pub fn ticks(&self) -> f64 {
        self.ticks
    }

    pub fn set_ticks(&mut self, ticks: f64) {
        self.ticks = normalize_ticks(ticks);
    }

    pub fn step_ticks(&mut self, delta: f64) {
        if delta.is_finite() {
            self.ticks = normalize_ticks(self.ticks + delta);
        }
    }

    pub fn update(&mut self, dt_secs: f64) {
        if self.paused || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        self.step_ticks(dt_secs * self.ticks_per_second);
    }

    pub fn cycle_preset(&mut self) {
        // Sunrise (600), Morning (1800), Noon (6000), Sunset (11700), Midnight (18000)
        const PRESETS: [f64; 5] = [600.0, 1800.0, 6000.0, 11700.0, 18000.0];
        let next = PRESETS
            .iter()
            .copied()
            .find(|&p| p > self.ticks + 150.0)
            .unwrap_or(PRESETS[0]);
        self.ticks = next;
    }

    pub fn formatted_time(&self) -> String {
        // 0 ticks = 06:00, 6000 = 12:00, 12000 = 18:00, 18000 = 00:00
        let hours_f = ((self.ticks / TICKS_PER_DAY) * 24.0 + 6.0).rem_euclid(24.0);
        let h = hours_f.floor() as u32;
        let m = ((hours_f - h as f64) * 60.0).floor() as u32;
        format!("{h:02}:{m:02}")
    }
}

#[inline]
pub fn normalize_ticks(ticks: f64) -> f64 {
    if !ticks.is_finite() {
        return 0.0;
    }
    ticks.rem_euclid(TICKS_PER_DAY)
}

#[inline]
fn smooth01(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-9)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pure world-space sun direction derived solely from astronomical ticks.
/// Never depends on camera orientation.
pub fn world_sun_direction_from_ticks(ticks: f64) -> DVec3 {
    let t = normalize_ticks(ticks);
    let solar = (t / TICKS_PER_DAY) * TAU;
    // Slight +0.18 Z tilt gives noon shadows rich 3D depth instead of pure vertical projection
    DVec3::new(solar.cos(), solar.sin(), 0.18).normalized()
}

pub fn world_daylight_from_ticks(ticks: f64) -> f32 {
    let t = normalize_ticks(ticks);
    if t < 900.0 {
        (0.20 + 0.80 * smooth01(0.0, 900.0, t)) as f32
    } else if t < 11000.0 {
        1.0
    } else if t < 13000.0 {
        (1.0 - 0.98 * smooth01(11000.0, 13000.0, t)) as f32
    } else if t < 23000.0 {
        0.02
    } else {
        (0.02 + 0.18 * smooth01(23000.0, 24000.0, t)) as f32
    }
}
