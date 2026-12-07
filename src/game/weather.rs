use crate::world::terrain::hash64;
use serde::{Deserialize, Serialize};

const CLEAR_MIN: f64 = 360.0;
const CLEAR_MAX: f64 = 600.0;
const CLOUDY_MIN: f64 = 240.0;
const CLOUDY_MAX: f64 = 420.0;
const RAIN_MIN: f64 = 120.0;
const RAIN_MAX: f64 = 240.0;
const CLEARING_MIN: f64 = 180.0;
const CLEARING_MAX: f64 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherPhase {
    Clear,
    Cloudy,
    GentleRain,
    Clearing,
}

impl WeatherPhase {
    pub fn label_ko(self) -> &'static str {
        match self {
            WeatherPhase::Clear => "맑음",
            WeatherPhase::Cloudy => "구름 많음",
            WeatherPhase::GentleRain => "보슬비",
            WeatherPhase::Clearing => "개는 중",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct WeatherSample {
    pub phase: WeatherPhase,
    pub cloud_coverage: f32,
    pub precipitation: f32,
    pub wetness: f32,
    pub rainbow_strength: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeatherState {
    pub phase: WeatherPhase,
    pub cycle: u64,
    pub phase_seconds: f64,
    pub phase_duration_seconds: f64,
    pub wetness: f32,
    pub rainbow_eligible: bool,
}

pub struct WeatherController {
    seed: u64,
    state: WeatherState,
}

#[inline]
fn unit(x: u64) -> f64 {
    ((hash64(x) >> 11) as f64) * (1.0 / 9007199254740992.0)
}

#[inline]
fn smooth01(v: f32) -> f32 {
    let t = v.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl WeatherController {
    pub fn new(seed: u64) -> Self {
        let mut s = Self {
            seed,
            state: WeatherState {
                phase: WeatherPhase::Clear,
                cycle: 0,
                phase_seconds: 0.0,
                phase_duration_seconds: 420.0,
                wetness: 0.0,
                rainbow_eligible: false,
            },
        };
        s.state.phase_duration_seconds = s.duration_for(WeatherPhase::Clear, 0);
        s
    }

    pub fn restore(&mut self, mut state: WeatherState) {
        if !state.wetness.is_finite() {
            state.wetness = 0.0;
        }
        state.wetness = state.wetness.clamp(0.0, 1.0);
        if !state.phase_duration_seconds.is_finite() || state.phase_duration_seconds <= 0.0 {
            state.phase_duration_seconds = self.duration_for(state.phase, state.cycle);
        }
        if !state.phase_seconds.is_finite() {
            state.phase_seconds = 0.0;
        }
        state.phase_seconds = state.phase_seconds.clamp(0.0, state.phase_duration_seconds);
        if state.phase != WeatherPhase::Clearing {
            state.rainbow_eligible = false;
        }
        self.state = state;
    }

    pub fn state(&self) -> &WeatherState {
        &self.state
    }

    pub fn set_phase(&mut self, phase: WeatherPhase) {
        self.state.phase = phase;
        self.state.phase_seconds = 30.0;
        self.state.phase_duration_seconds = self.duration_for(phase, self.state.cycle);
        self.state.rainbow_eligible = phase == WeatherPhase::Clearing;
        if phase == WeatherPhase::GentleRain {
            self.state.wetness = self.state.wetness.max(0.75);
        } else if phase == WeatherPhase::Clear {
            self.state.wetness = 0.0;
        }
    }

    pub fn cycle_phase(&mut self) {
        let next = match self.state.phase {
            WeatherPhase::Clear => WeatherPhase::Cloudy,
            WeatherPhase::Cloudy => WeatherPhase::GentleRain,
            WeatherPhase::GentleRain => WeatherPhase::Clearing,
            WeatherPhase::Clearing => WeatherPhase::Clear,
        };
        self.set_phase(next);
    }

    fn duration_for(&self, phase: WeatherPhase, cycle: u64) -> f64 {
        let (min, max) = match phase {
            WeatherPhase::Clear => (CLEAR_MIN, CLEAR_MAX),
            WeatherPhase::Cloudy => (CLOUDY_MIN, CLOUDY_MAX),
            WeatherPhase::GentleRain => (RAIN_MIN, RAIN_MAX),
            WeatherPhase::Clearing => (CLEARING_MIN, CLEARING_MAX),
        };
        let key = (phase as u64) + 1;
        let r = unit(
            self.seed
                ^ cycle.wrapping_mul(0xd6e8feb86659fd93)
                ^ key.wrapping_mul(0xa0761d6478bd642f),
        );
        min + (max - min) * r
    }

    fn rainbow_for(&self, cycle: u64) -> bool {
        let chance = unit(
            self.seed
                ^ cycle.wrapping_mul(0xe7037ed1a0b428db)
                ^ 0x7261696e626f77,
        );
        chance < 0.35
    }

    fn advance_phase(&mut self) {
        match self.state.phase {
            WeatherPhase::Clear => {
                self.state.phase = WeatherPhase::Cloudy;
                self.state.rainbow_eligible = false;
            }
            WeatherPhase::Cloudy => {
                self.state.phase = WeatherPhase::GentleRain;
            }
            WeatherPhase::GentleRain => {
                self.state.phase = WeatherPhase::Clearing;
                self.state.rainbow_eligible = self.rainbow_for(self.state.cycle);
            }
            WeatherPhase::Clearing => {
                self.state.phase = WeatherPhase::Clear;
                self.state.rainbow_eligible = false;
                self.state.cycle += 1;
            }
        }
        self.state.phase_seconds = 0.0;
        self.state.phase_duration_seconds = self.duration_for(self.state.phase, self.state.cycle);
    }

    pub fn update(&mut self, dt_secs: f64, paused: bool) {
        if paused || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let mut remaining = dt_secs.min(3600.0);
        while remaining > 0.0 {
            let phase_rem = (self.state.phase_duration_seconds - self.state.phase_seconds).max(0.0);
            if phase_rem <= 1e-9 {
                self.advance_phase();
                continue;
            }
            let step = remaining.min(phase_rem);
            if self.state.phase == WeatherPhase::GentleRain {
                self.state.wetness = (self.state.wetness + (step as f32) / 25.0).clamp(0.0, 1.0);
            } else {
                self.state.wetness = (self.state.wetness - (step as f32) / 150.0).clamp(0.0, 1.0);
            }
            self.state.phase_seconds += step;
            remaining -= step;
            if self.state.phase_seconds + 1e-9 >= self.state.phase_duration_seconds {
                self.advance_phase();
            }
        }
    }

    pub fn sample(&self) -> WeatherSample {
        let elapsed = self.state.phase_seconds as f32;
        let duration = (self.state.phase_duration_seconds as f32).max(1.0);
        let remaining = (duration - elapsed).max(0.0);
        let cloud_coverage;
        let mut precipitation = 0.0_f32;
        let mut rainbow_strength = 0.0_f32;

        match self.state.phase {
            WeatherPhase::Clear => {
                cloud_coverage = 0.34; // Scenic scattered cumulus clouds
            }
            WeatherPhase::Cloudy => {
                let blend = smooth01(elapsed / 45.0);
                cloud_coverage = 0.34 + (0.74 - 0.34) * blend;
            }
            WeatherPhase::GentleRain => {
                cloud_coverage = 0.74 + (0.92 - 0.74) * smooth01(elapsed / 20.0);
                precipitation = smooth01(elapsed / 12.0) * smooth01(remaining / 20.0);
            }
            WeatherPhase::Clearing => {
                cloud_coverage = 0.74 + (0.34 - 0.74) * smooth01(elapsed / 45.0);
                if self.state.rainbow_eligible {
                    rainbow_strength =
                        smooth01(elapsed / 18.0) * smooth01(remaining / 50.0) * self.state.wetness;
                }
            }
        }

        WeatherSample {
            phase: self.state.phase,
            cloud_coverage,
            precipitation,
            wetness: self.state.wetness,
            rainbow_strength,
        }
    }
}
