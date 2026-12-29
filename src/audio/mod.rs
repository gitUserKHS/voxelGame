use crate::world::block::{block_id::*, is_fluid};
use crate::world::dimension::DimensionId;
use crate::world::types::{BlockId, DVec3};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use crossbeam_channel::{bounded, Receiver, Sender};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FootSurface {
    Grass,
    Gravel,
    Wood,
    Stone,
    Snow,
    Water,
}

impl FootSurface {
    pub fn of(id: BlockId) -> Self {
        if is_fluid(id) {
            return Self::Water;
        }
        match id {
            GRASS | SAVANNA_GRASS | FOREST_FLOOR | DIRT | GARDEN_SOIL | MOSS_BLOCK | MUD | LEAVES => Self::Grass,
            SAND | RED_SAND | GRAVEL | DREAM_SAND => Self::Gravel,
            LOG | PINE_LOG | BIRCH_LOG | CHERRY_LOG | ACACIA_LOG | PALM_LOG | OAK_PLANKS | FENCE | WORKBENCH
            | STORAGE_BOX | BOOKSHELF | DOOR_CLOSED | DOOR_OPEN | LADDER => {
                Self::Wood
            }
            SNOW | SNOWY_GRASS | ICE | GLACIER_ICE => Self::Snow,
            _ => Self::Stone,
        }
    }

    fn impact(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Grass => (98.0, 0.14, 0.76, 0.26),
            Self::Gravel => (152.0, 0.17, 0.90, 0.57),
            Self::Wood => (215.0, 0.13, 0.30, 0.32),
            Self::Stone => (490.0, 0.11, 0.44, 0.69),
            Self::Snow => (81.0, 0.21, 0.93, 0.47),
            Self::Water => (108.0, 0.22, 0.79, 0.65),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AudioCue {
    Step(FootSurface),
    Place(FootSurface),
    Break(FootSurface),
    /// Tool striking a block that has not broken yet.
    Dig(FootSurface),
    Click,
    Hit,
    Crit,
    Swing,
    Fall,
    Splash,
    Till,
    Harvest,
    Feed,
    Eat,
    Trade,
    Gate,
    Transit,
    Hurt,
    Parry,
    Pickup,
    LevelUp,
    Achievement,
    Explosion,
    Fuse,
    BowShot,
    ArrowHit,
    Door,
    Chest,
    Launch,
    Burst,
    Horn,
    Train,
    /// Cart wheels crossing a joint; the value grows with speed.
    Joint(f32),
    Growl,
    Screech,
    Hiss,
    Roar,
    Moon,
    Victory,
    Death,
    Thunder,
    Build,
}

/// Which piece of music the generator plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    #[default]
    Day,
    Night,
    City,
    Ember,
    Sky,
    Battle,
}

#[derive(Clone, Copy)]
struct Event {
    cue: AudioCue,
    gain: f32,
    pan: f32,
}

/// One layer of a sound: a decaying FM tone, or noise through a resonant band.
#[derive(Clone, Copy)]
struct Voice {
    /// Seconds since the layer began; negative while it waits its turn.
    time: f32,
    attack: f32,
    decay: f32,
    phase: f32,
    mod_phase: f32,
    frequency: f32,
    /// Frequency change over the layer's life, as a ratio.
    sweep: f32,
    ratio: f32,
    index: f32,
    noise: bool,
    band: f32,
    low: f32,
    resonance: f32,
    level: f32,
    pan: f32,
    reverb: f32,
}

const SILENT_VOICE: Voice = Voice {
    time: 1.0, attack: 0.0, decay: 0.0, phase: 0.0, mod_phase: 0.0, frequency: 0.0, sweep: 1.0, ratio: 1.0,
    index: 0.0, noise: false, band: 0.0, low: 0.0, resonance: 1.0, level: 0.0, pan: 0.0, reverb: 0.0,
};

fn tone(delay: f32, frequency: f32, sweep: f32, decay: f32, level: f32) -> Voice {
    Voice { time: -delay, attack: 0.004, decay, frequency, sweep, level, reverb: 0.25, ..SILENT_VOICE }
}

fn bell(delay: f32, frequency: f32, decay: f32, level: f32) -> Voice {
    Voice { ratio: 2.76, index: 1.4, reverb: 0.55, ..tone(delay, frequency, 1.0, decay, level) }
}

fn hiss(delay: f32, frequency: f32, sweep: f32, decay: f32, level: f32) -> Voice {
    Voice { noise: true, resonance: 0.8, reverb: 0.2, ..tone(delay, frequency, sweep, decay, level) }
}

impl Voice {
    fn tick(&mut self, dt: f32, noise: f32) -> f32 {
        self.time += dt;
        if self.time < 0.0 || self.time >= self.decay {
            return 0.0;
        }
        let t = self.time / self.decay;
        let f = self.frequency * (1.0 + (self.sweep - 1.0) * t);
        let raw = if self.noise {
            let k = (f * TAU * dt).min(0.9);
            let high = noise - self.low - self.band * self.resonance;
            self.band += k * high;
            self.low += k * self.band;
            self.band
        } else {
            self.phase = (self.phase + dt * f).fract();
            self.mod_phase = (self.mod_phase + dt * f * self.ratio).fract();
            (self.phase * TAU + (self.mod_phase * TAU).sin() * self.index * (1.0 - t)).sin()
        };
        let envelope = (self.time / self.attack).min(1.0) * (1.0 - t) * (-3.2 * t).exp();
        raw * envelope * self.level
    }

    fn live(&self) -> bool {
        self.time < self.decay
    }
}

/// Layers of a cue. `v` is a random 0..1 that varies pitch a little.
fn layers(cue: AudioCue, v: f32, mut add: impl FnMut(Voice)) {
    let p = 0.93 + v * 0.14;
    match cue {
        AudioCue::Step(s) | AudioCue::Place(s) | AudioCue::Break(s) | AudioCue::Dig(s) => {
            let (f, d, n, b) = s.impact();
            let (gain, long, pitch) = match cue {
                AudioCue::Step(_) => (0.16, 0.9, 1.0),
                AudioCue::Dig(_) => (0.20, 0.8, 1.15),
                AudioCue::Place(_) => (0.32, 1.1, 0.9),
                _ => (0.40, 1.9, 1.2),
            };
            add(tone(0.0, f * p * pitch, 0.6, d * long, gain * (1.05 - n)));
            add(hiss(0.0, (400.0 + b * 3600.0) * p, 0.55, d * long, gain * n * 1.5));
            add(hiss(0.0, 160.0 * p, 0.7, d * 0.7, gain * 0.8));
            if matches!(cue, AudioCue::Break(_)) {
                for i in 1..4 {
                    let i = i as f32;
                    add(hiss(0.035 * i + v * 0.02, (700.0 + b * 3000.0) * (0.7 + 0.25 * i), 0.7, 0.10, gain * 0.55 / i));
                }
            }
        }
        AudioCue::Click => {
            add(tone(0.0, 880.0 * p, 1.2, 0.05, 0.14));
            add(tone(0.02, 1320.0 * p, 1.0, 0.06, 0.08));
        }
        AudioCue::Hit => {
            add(tone(0.0, 150.0 * p, 0.45, 0.16, 0.5));
            add(hiss(0.0, 1500.0 * p, 0.4, 0.10, 0.42));
        }
        AudioCue::Crit => {
            add(tone(0.0, 170.0 * p, 0.4, 0.2, 0.55));
            add(hiss(0.0, 3200.0 * p, 0.4, 0.14, 0.45));
            add(bell(0.0, 1480.0 * p, 0.35, 0.16));
            add(bell(0.03, 2217.0 * p, 0.3, 0.10));
        }
        AudioCue::Swing => add(Voice { attack: 0.05, ..hiss(0.0, 900.0 * p, 2.2, 0.17, 0.14) }),
        AudioCue::Fall => {
            add(tone(0.0, 110.0 * p, 0.4, 0.34, 0.5));
            add(hiss(0.0, 500.0, 0.4, 0.26, 0.4));
        }
        AudioCue::Splash => {
            add(hiss(0.0, 1800.0 * p, 0.4, 0.45, 0.42));
            for i in 0..4 { add(tone(0.06 + 0.05 * i as f32, 420.0 * p * (1.0 + 0.3 * i as f32), 1.9, 0.09, 0.10)); }
        }
        AudioCue::Till => {
            add(hiss(0.0, 900.0 * p, 0.5, 0.22, 0.4));
            add(hiss(0.10, 600.0 * p, 0.6, 0.2, 0.3));
        }
        AudioCue::Harvest => {
            add(hiss(0.0, 2600.0 * p, 0.6, 0.16, 0.3));
            for (i, f) in [659.0, 830.0, 988.0].into_iter().enumerate() { add(bell(0.05 * i as f32, f, 0.35, 0.10)); }
        }
        AudioCue::Feed => {
            for (i, f) in [392.0, 494.0].into_iter().enumerate() { add(tone(0.09 * i as f32, f * p, 1.05, 0.22, 0.16)); }
        }
        AudioCue::Eat => for i in 0..3 {
            add(hiss(0.11 * i as f32, 1300.0 * p, 0.5, 0.09, 0.42));
            add(tone(0.11 * i as f32, 190.0 * p, 0.7, 0.08, 0.2));
        },
        AudioCue::Trade => for (i, f) in [1046.5, 1318.5, 1568.0].into_iter().enumerate() {
            add(bell(0.055 * i as f32, f, 0.5, 0.13));
        },
        AudioCue::Gate => {
            add(Voice { attack: 0.3, index: 2.6, ratio: 1.5, reverb: 0.8, ..tone(0.0, 110.0, 1.6, 1.5, 0.32) });
            for (i, f) in [293.7, 440.0, 587.3].into_iter().enumerate() { add(bell(0.12 * i as f32, f, 1.2, 0.11)); }
        }
        AudioCue::Transit => {
            add(Voice { attack: 0.4, index: 3.0, ratio: 0.5, reverb: 0.9, ..tone(0.0, 90.0, 4.0, 1.7, 0.34) });
            add(Voice { attack: 0.5, ..hiss(0.0, 300.0, 9.0, 1.6, 0.3) });
        }
        AudioCue::Hurt => {
            add(tone(0.0, 240.0 * p, 0.55, 0.22, 0.34));
            add(hiss(0.0, 800.0, 0.5, 0.14, 0.32));
        }
        AudioCue::Parry => {
            add(bell(0.0, 1760.0 * p, 0.5, 0.22));
            add(Voice { ratio: 3.51, index: 3.0, ..tone(0.0, 1180.0 * p, 0.98, 0.4, 0.2) });
            add(hiss(0.0, 5200.0, 0.6, 0.06, 0.4));
        }
        AudioCue::Pickup => add(tone(0.0, 620.0 * (0.85 + v * 0.5), 1.9, 0.09, 0.16)),
        AudioCue::LevelUp => for (i, f) in [523.3, 659.3, 784.0, 1046.5].into_iter().enumerate() {
            add(bell(0.08 * i as f32, f, 0.8, 0.15));
        },
        AudioCue::Achievement => for (i, f) in [392.0, 523.3, 659.3, 784.0, 1046.5, 1318.5].into_iter().enumerate() {
            add(bell(0.09 * i as f32, f, 1.2, 0.13));
            add(tone(0.09 * i as f32, f * 0.5, 1.0, 0.7, 0.07));
        },
        AudioCue::Explosion => {
            add(Voice { reverb: 0.7, ..tone(0.0, 82.0 * p, 0.32, 0.95, 0.95) });
            add(Voice { reverb: 0.7, resonance: 0.6, ..hiss(0.0, 1500.0, 0.06, 1.25, 1.0) });
            add(Voice { reverb: 0.6, ..hiss(0.05, 300.0, 0.3, 1.5, 0.8) });
            for i in 0..5 { add(hiss(0.25 + 0.11 * i as f32, 1200.0 + 500.0 * v, 0.6, 0.08, 0.2)); }
        }
        AudioCue::Fuse => add(Voice { attack: 0.02, ..hiss(0.0, 5200.0 * p, 1.2, 0.5, 0.18) }),
        AudioCue::BowShot => {
            add(Voice { index: 1.2, ..tone(0.0, 330.0 * p, 0.5, 0.18, 0.26) });
            add(Voice { attack: 0.01, ..hiss(0.0, 2400.0, 0.4, 0.2, 0.24) });
        }
        AudioCue::ArrowHit => {
            add(tone(0.0, 260.0 * p, 0.6, 0.12, 0.34));
            add(hiss(0.0, 2300.0 * p, 0.6, 0.07, 0.34));
        }
        AudioCue::Door => {
            add(Voice { attack: 0.03, index: 2.2, ratio: 1.41, ..tone(0.0, 210.0 * p, 1.5, 0.16, 0.12) });
            add(tone(0.12, 130.0 * p, 0.7, 0.12, 0.42));
            add(hiss(0.12, 900.0, 0.6, 0.08, 0.3));
        }
        AudioCue::Chest => {
            add(Voice { attack: 0.06, index: 2.6, ratio: 1.33, ..tone(0.0, 150.0 * p, 1.9, 0.3, 0.13) });
            add(tone(0.24, 170.0 * p, 0.7, 0.14, 0.3));
            for (i, f) in [784.0, 1175.0].into_iter().enumerate() { add(bell(0.3 + 0.08 * i as f32, f, 0.7, 0.09)); }
        }
        AudioCue::Launch => add(Voice { attack: 0.05, reverb: 0.5, ..hiss(0.0, 700.0 * p, 5.5, 0.8, 0.28) }),
        AudioCue::Burst => {
            add(Voice { reverb: 0.8, ..tone(0.0, 105.0 * p, 0.4, 0.45, 0.6) });
            add(Voice { reverb: 0.8, ..hiss(0.0, 2100.0 * p, 0.3, 0.6, 0.5) });
            for i in 0..7 { add(Voice { reverb: 0.6, ..hiss(0.18 + 0.07 * i as f32 * (0.7 + v), 4200.0 + 400.0 * i as f32, 0.7, 0.05, 0.2) }); }
        }
        AudioCue::Horn => for f in [349.2, 440.0] {
            add(Voice { attack: 0.02, index: 1.8, ratio: 1.0, ..tone(0.0, f * p, 1.0, 0.55, 0.15) });
        },
        AudioCue::Train => {
            add(Voice { attack: 0.5, ..hiss(0.0, 420.0, 1.6, 2.2, 0.34) });
            add(Voice { attack: 0.5, index: 0.8, ..tone(0.0, 190.0, 1.5, 2.0, 0.09) });
            for (i, f) in [784.0, 988.0].into_iter().enumerate() { add(bell(0.2 * i as f32, f, 0.8, 0.07)); }
        }
        AudioCue::Joint(speed) => {
            // Two axles: a double knock with a short ring of steel.
            let gap = 0.03 + 0.05 * (1.0 - speed);
            for (at, k) in [(0.0, 1.0), (gap, 0.8)] {
                add(hiss(at, (900.0 + 900.0 * speed) * p, 0.6, 0.05, 0.16 * k));
                add(tone(at, 152.0 * p, 0.7, 0.07, 0.13 * k));
                add(bell(at, 1240.0 * p, 0.9, 0.018 * k));
            }
            add(Voice { attack: 0.05, ..hiss(0.0, 260.0 + 380.0 * speed, 1.0, 0.24, 0.06 + 0.12 * speed) });
        }
        AudioCue::Growl => {
            add(Voice { attack: 0.07, ratio: 0.27, index: 5.0, reverb: 0.5, ..tone(0.0, 96.0 * p, 0.7, 0.75, 0.34) });
            add(Voice { attack: 0.05, ..hiss(0.0, 380.0 * p, 0.7, 0.6, 0.3) });
        }
        AudioCue::Screech => {
            add(Voice { attack: 0.03, ratio: 1.37, index: 4.0, reverb: 0.5, ..tone(0.0, 720.0 * p, 0.55, 0.42, 0.17) });
            add(hiss(0.0, 2600.0 * p, 0.6, 0.3, 0.22));
        }
        AudioCue::Hiss => add(Voice { attack: 0.12, ..hiss(0.0, 3600.0 * p, 1.4, 0.75, 0.34) }),
        AudioCue::Roar => {
            add(Voice { attack: 0.16, ratio: 0.23, index: 7.0, reverb: 0.9, ..tone(0.0, 64.0, 0.6, 2.3, 0.6) });
            add(Voice { attack: 0.12, ratio: 0.51, index: 4.0, reverb: 0.9, ..tone(0.0, 131.0, 0.55, 1.9, 0.3) });
            add(Voice { attack: 0.2, reverb: 0.9, ..hiss(0.0, 520.0, 0.4, 2.0, 0.55) });
        }
        AudioCue::Moon => for (i, f) in [146.8, 155.6, 110.0].into_iter().enumerate() {
            add(Voice { attack: 0.5, index: 2.4, ratio: 1.01, reverb: 0.9, ..tone(0.35 * i as f32, f, 0.94, 2.6, 0.2) });
        },
        AudioCue::Victory => for (i, f) in [523.3, 659.3, 784.0, 1046.5, 784.0, 1046.5, 1318.5].into_iter().enumerate() {
            add(Voice { index: 1.0, ratio: 1.0, reverb: 0.6, ..tone(0.13 * i as f32, f * 0.5, 1.0, 0.7, 0.18) });
            add(bell(0.13 * i as f32, f, 1.1, 0.13));
        },
        AudioCue::Death => for (i, f) in [392.0, 311.1, 261.6, 196.0].into_iter().enumerate() {
            add(Voice { attack: 0.03, index: 1.2, ratio: 1.0, reverb: 0.8, ..tone(0.24 * i as f32, f, 0.98, 1.1, 0.2) });
        },
        AudioCue::Thunder => {
            add(Voice { reverb: 0.9, ..hiss(0.0, 2200.0, 0.04, 0.9, 0.7) });
            for i in 0..4 { add(Voice { attack: 0.15, reverb: 0.9, ..hiss(0.25 * i as f32 * (0.6 + v), 170.0, 0.5, 2.0, 0.75) }); }
        }
        AudioCue::Build => {
            for (i, f) in [440.0, 554.4, 659.3].into_iter().enumerate() { add(tone(0.045 * i as f32, f, 1.0, 0.16, 0.12)); }
            add(tone(0.0, 170.0 * p, 0.7, 0.14, 0.35));
        }
    }
}

const PARAMS: usize = 15;

#[derive(Clone, Copy)]
struct Scene {
    volume: [f32; 4],
    rain: f32,
    day: f32,
    ember: f32,
    sky: f32,
    submerged: f32,
    shelter: f32,
    gate: f32,
    city: f32,
    cave: f32,
    danger: f32,
    water: f32,
}

impl Scene {
    #[cfg(test)]
    const SILENT: Self = Self {
        volume: [0.0; 4], rain: 0.0, day: 1.0, ember: 0.0, sky: 0.0, submerged: 0.0, shelter: 0.0, gate: 0.0,
        city: 0.0, cave: 0.0, danger: 0.0, water: 0.0,
    };

    fn from_params(params: &[AtomicU32; PARAMS]) -> Self {
        let read = |i: usize| f32::from_bits(params[i].load(Relaxed));
        Self {
            volume: [read(0), read(1), read(2), read(3)],
            rain: read(4),
            day: read(5),
            ember: read(6),
            sky: read(7),
            submerged: read(8),
            shelter: read(9),
            gate: read(10),
            city: read(11),
            cave: read(12),
            danger: read(13),
            water: read(14),
        }
    }

    fn mood(&self) -> Mood {
        if self.danger > 0.55 { Mood::Battle }
        else if self.ember > 0.5 { Mood::Ember }
        else if self.sky > 0.5 { Mood::Sky }
        else if self.city > 0.5 { Mood::City }
        else if self.day < 0.3 || self.cave > 0.6 { Mood::Night }
        else { Mood::Day }
    }
}

/// A chord progression with a scale for the melody, in semitones from the root.
struct Song {
    root: f32,
    beat: f32,
    chords: [[i32; 3]; 4],
    scale: [i32; 5],
    /// Beats of music, then beats of rest.
    length: (u32, u32),
    drums: bool,
}

fn song(mood: Mood) -> Song {
    match mood {
        Mood::Day => Song { root: 261.63, beat: 0.50, chords: [[0, 4, 7], [-3, 0, 4], [-7, -3, 0], [-5, -1, 2]], scale: [0, 2, 4, 7, 9], length: (128, 96), drums: false },
        Mood::Night => Song { root: 220.0, beat: 0.68, chords: [[0, 3, 7], [-4, 0, 3], [-7, -4, 0], [-5, -2, 2]], scale: [0, 3, 5, 7, 10], length: (96, 96), drums: false },
        Mood::City => Song { root: 233.08, beat: 0.34, chords: [[0, 4, 11], [-3, 0, 7], [2, 5, 9], [-5, 2, 5]], scale: [0, 2, 4, 7, 11], length: (192, 64), drums: true },
        Mood::Ember => Song { root: 146.83, beat: 0.62, chords: [[0, 3, 7], [1, 5, 8], [0, 3, 7], [-2, 1, 5]], scale: [0, 1, 3, 7, 8], length: (96, 48), drums: false },
        Mood::Sky => Song { root: 329.63, beat: 0.58, chords: [[0, 4, 7], [2, 6, 9], [-3, 0, 4], [-1, 2, 6]], scale: [0, 2, 4, 6, 9], length: (128, 48), drums: false },
        Mood::Battle => Song { root: 164.81, beat: 0.21, chords: [[0, 3, 7], [-4, 0, 3], [1, 5, 8], [-2, 1, 5]], scale: [0, 1, 3, 7, 10], length: (u32::MAX, 0), drums: true },
    }
}

fn semitones(n: i32) -> f32 {
    2f32.powf(n as f32 / 12.0)
}

/// Feedback-delay reverb shared by effects and music.
struct Reverb {
    combs: [(Vec<f32>, usize, f32); 8],
    allpass: [(Vec<f32>, usize); 4],
}

impl Reverb {
    fn new(rate: f32) -> Self {
        let line = |ms: f32| vec![0.0; (rate * ms / 1000.0) as usize + 1];
        Self {
            combs: [29.7, 37.1, 41.1, 43.7, 30.9, 36.3, 42.3, 45.1].map(|ms| (line(ms), 0, 0.0)),
            allpass: [5.0, 1.7, 5.3, 1.9].map(|ms| (line(ms), 0)),
        }
    }

    fn tick(&mut self, input: f32, feedback: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        for (i, (buf, at, damp)) in self.combs.iter_mut().enumerate() {
            let y = buf[*at];
            *damp += (y - *damp) * 0.42;
            buf[*at] = input + *damp * feedback;
            *at = (*at + 1) % buf.len();
            out[i / 4] += y * 0.25;
        }
        for (i, (buf, at)) in self.allpass.iter_mut().enumerate() {
            let y = buf[*at];
            let x = out[i / 2];
            buf[*at] = x + y * 0.5;
            out[i / 2] = y - x * 0.5;
            *at = (*at + 1) % buf.len();
        }
        out
    }
}

struct Mixer {
    dt: f32,
    rng: u32,
    phase: f32,
    time: f32,
    slow: [f32; 2],
    mid: [f32; 2],
    output: [f32; 2],
    voices: [Voice; 56],
    next_voice: usize,
    music: [Voice; 28],
    next_music: usize,
    reverb: Reverb,
    mood: Mood,
    /// Seconds to the next beat, and beats since the piece began.
    beat_left: f32,
    beat: u32,
    melody: i32,
    field: [f32; 10],
}

impl Mixer {
    fn new(rate: f32) -> Self {
        Self {
            dt: 1.0 / rate,
            rng: 0xf712_83a7,
            phase: 0.0,
            time: 0.0,
            slow: [0.0; 2],
            mid: [0.0; 2],
            output: [0.0; 2],
            voices: [SILENT_VOICE; 56],
            next_voice: 0,
            music: [SILENT_VOICE; 28],
            next_music: 0,
            reverb: Reverb::new(rate),
            mood: Mood::Day,
            beat_left: 1.5,
            beat: 0,
            melody: 2,
            field: [0.0; 10],
        }
    }

    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn trigger(&mut self, event: Event) {
        let variation = self.noise() * 0.5 + 0.5;
        let pan = (event.pan + (variation - 0.5) * 0.24).clamp(-1.0, 1.0);
        let (voices, next) = (&mut self.voices, &mut self.next_voice);
        layers(event.cue, variation, |v| {
            // Prefer a finished slot so long tails are not cut by rapid footsteps.
            let slot = (0..voices.len()).map(|i| (*next + i) % voices.len()).find(|&i| !voices[i].live()).unwrap_or(*next);
            voices[slot] = Voice { level: v.level * event.gain, pan, ..v };
            *next = (slot + 1) % voices.len();
        });
    }

    fn note(&mut self, v: Voice, pan: f32) {
        self.music[self.next_music] = Voice { pan, ..v };
        self.next_music = (self.next_music + 1) % self.music.len();
    }

    /// Schedules the notes of one beat.
    fn compose(&mut self, scene: &Scene) {
        let mood = scene.mood();
        if mood != self.mood {
            self.mood = mood;
            self.beat = 0;
        }
        let song = song(mood);
        self.beat_left += song.beat;
        let beat = self.beat;
        self.beat = if song.length.1 > 0 { (beat + 1) % (song.length.0 + song.length.1) } else { beat.wrapping_add(1) };
        if beat >= song.length.0 { return; }
        let chord = song.chords[(beat / 8 % 4) as usize];
        let battle = mood == Mood::Battle;
        if beat % 8 == 0 {
            // Slow pad on the chord, with a bass note under it.
            for (i, n) in chord.into_iter().enumerate() {
                let f = song.root * semitones(n) * 0.5;
                self.note(Voice { attack: song.beat * 2.5, index: 0.7, ratio: 1.002, ..tone(0.0, f, 1.0, song.beat * 14.0, if battle { 0.09 } else { 0.12 }) }, (i as f32 - 1.0) * 0.6);
            }
            self.note(Voice { attack: 0.05, index: 0.5, ratio: 1.0, ..tone(0.0, song.root * semitones(chord[0]) * 0.25, 1.0, song.beat * 7.0, 0.2) }, 0.0);
        }
        if song.drums {
            if beat % 4 == 0 { self.note(tone(0.0, 92.0, 0.42, 0.2, if battle { 0.42 } else { 0.18 }), 0.0); }
            if beat % 8 == 4 || battle && beat % 8 == 7 { self.note(hiss(0.0, 1700.0, 0.7, 0.13, if battle { 0.2 } else { 0.07 }), 0.1); }
            if beat % 2 == 1 { self.note(hiss(0.0, 7200.0, 0.9, 0.05, 0.05), -0.25); }
            if battle {
                let n = if beat % 8 < 6 { chord[0] } else { chord[1] };
                self.note(Voice { index: 2.4, ratio: 1.0, ..tone(0.0, song.root * semitones(n) * 0.5, 1.0, 0.2, 0.17) }, 0.0);
            } else if beat % 4 == 2 {
                self.note(Voice { index: 1.1, ratio: 1.0, ..tone(0.0, song.root * semitones(chord[2]) * 0.5, 1.0, 0.4, 0.10) }, 0.3);
            }
        }
        // Melody walks the scale, resting often.
        let roll = self.noise() * 0.5 + 0.5;
        let play = if beat % 4 == 0 { 0.78 } else if beat % 2 == 0 { 0.5 } else { 0.2 };
        if roll < play {
            let step = (self.noise() * 2.4) as i32;
            self.melody = (self.melody + step).clamp(-2, 9);
            let n = song.scale[self.melody.rem_euclid(5) as usize] + 12 * self.melody.div_euclid(5);
            let f = song.root * semitones(n);
            let pan = self.noise() * 0.5;
            if mood == Mood::Sky || mood == Mood::Night {
                self.note(bell(0.0, f, 2.2, 0.10), pan);
            } else {
                self.note(Voice { attack: 0.006, index: 1.1, ratio: 2.0, reverb: 0.5, ..tone(0.0, f, 1.0, 1.5, 0.13) }, pan);
            }
            self.note(tone(song.beat * 1.5, f, 1.0, 0.8, 0.035), -pan);
        }
    }

    fn tick(&mut self, scene: Scene) -> [f32; 2] {
        let dt = self.dt;
        let white = [self.noise(), self.noise()];
        self.time = (self.time + dt) % 240.0;
        self.phase = (self.phase + 48.0 * dt).fract();
        for (current, wanted) in self.field.iter_mut().zip([
            scene.rain, scene.ember, scene.sky, scene.submerged, scene.shelter, scene.gate, scene.city, scene.cave,
            scene.danger, scene.water,
        ]) {
            *current += (wanted - *current) * (dt * 3.0);
        }
        let [rain, ember, sky, submerged, shelter, gate, city, cave, danger, water] = self.field;
        let low = (self.phase * TAU).sin();
        let breath = 0.57 + (self.time * 1.9).sin() * 0.28 + (self.time * 0.57).sin() * 0.15;
        let overworld = (1.0 - ember - sky).max(0.0);
        let dusk = (1.0 - scene.day * 2.4).clamp(0.0, 1.0);
        let open_air = (1.0 - shelter * 0.78) * (1.0 - cave * 0.95);
        let day_calls = (self.time * 1.56).sin().max(0.0).powi(12);
        let insect = (self.phase * TAU * 67.0).sin() * (self.time * 46.0).sin().max(0.0).powi(5);
        let birds = (self.phase * TAU * 32.0 + (self.time * 55.0).sin()).sin() * day_calls;
        let fauna = ((1.0 - dusk) * birds * 0.015 + dusk * insect * 0.008) * overworld * open_air * (1.0 - rain) * (1.0 - city * 0.7);

        self.beat_left -= dt;
        if self.beat_left <= 0.0 { self.compose(&scene); }

        let mut dry = [0.0; 2];
        let mut send = 0.0;
        for (voices, volume) in [(&mut self.voices[..], scene.volume[3]), (&mut self.music[..], scene.volume[1] * 0.62)] {
            for voice in voices.iter_mut().filter(|v| v.live()) {
                let sound = voice.tick(dt, white[0]) * volume;
                dry[0] += sound * (0.82 - voice.pan * 0.42);
                dry[1] += sound * (0.82 + voice.pan * 0.42);
                send += sound * voice.reverb;
            }
        }
        // Caves and interiors ring longer than open fields.
        let room = 0.70 + 0.16 * cave.max(shelter * 0.45).max(sky * 0.8).max(ember * 0.7);
        let wet = self.reverb.tick(send * (0.55 + cave * 0.65 + shelter * 0.25), room);
        let mut out = [0.0; 2];
        for channel in 0..2 {
            let n = white[channel];
            self.slow[channel] += (n - self.slow[channel]) * (dt * 38.0);
            self.mid[channel] += (n - self.mid[channel]) * (dt * 1250.0).min(1.0);
            let wind = self.slow[channel] * breath * (0.36 + sky * 0.45) * (0.25 + 0.75 * open_air);
            let rain_sound = (self.mid[channel] * 0.19 + n * 0.023) * rain * open_air;
            let lava = ember * (low * 0.034 * breath + self.slow[channel] * 0.58 + self.mid[channel] * 0.10);
            let gate_hum = gate * (low * 0.045 + (self.phase * TAU * 3.0).sin() * 0.014);
            // Traffic rumble that swells and fades, a cave drone and running water.
            let swell = 0.6 + 0.4 * (self.time * 0.43 + channel as f32 * 1.7).sin();
            let traffic = city * open_air * (self.slow[channel] * 0.62 * swell + self.mid[channel] * 0.032 * swell + low * 0.010);
            let drone = cave * (low * 0.022 + (self.phase * TAU * 1.5 + self.time).sin() * 0.012 * breath + self.slow[channel] * 0.26);
            let stream = water * (self.mid[channel] * 0.075 + n * 0.010) * (0.75 + 0.25 * (self.time * 3.1).sin());
            let heart = danger * low * (self.time * 7.4).sin().max(0.0).powi(8) * 0.05;
            let ambient = (wind + rain_sound + fauna + lava + gate_hum + traffic + drone + stream + heart) * scene.volume[2];
            let full = (ambient + dry[channel] + wet[channel]) * scene.volume[0];
            self.output[channel] += (full - self.output[channel]) * (dt * 950.0).min(1.0);
            let damped = full * (1.0 - submerged) + self.output[channel] * 0.76 * submerged;
            out[channel] = damped.tanh();
        }
        out
    }
}

/// What the listener's surroundings sound like.
#[derive(Clone, Copy, Debug, Default)]
pub struct Soundscape {
    pub rain: f32,
    pub daylight: f32,
    pub submerged: bool,
    pub sheltered: bool,
    pub gate: f32,
    /// Closeness of a living city, a deep cave, a fight and open water (0..1).
    pub city: f32,
    pub cave: f32,
    pub danger: f32,
    pub water: f32,
}

pub struct AudioEngine {
    params: Arc<[AtomicU32; PARAMS]>,
    events: Sender<Event>,
    _stream: Option<cpal::Stream>,
}

impl AudioEngine {
    pub fn try_new() -> Self {
        let mut start = [0.0_f32; PARAMS];
        start[..6].copy_from_slice(&[0.75, 0.45, 0.65, 0.80, 0.0, 1.0]);
        let params = Arc::new(start.map(|value| AtomicU32::new(value.to_bits())));
        let (events, receiver) = bounded(64);
        let stream = Self::init_stream(params.clone(), receiver);
        if stream.is_some() {
            log::info!("Procedural stereo audio initialized");
        } else {
            log::warn!("Audio output unavailable; running silently");
        }
        Self { params, events, _stream: stream }
    }

    fn init_stream(params: Arc<[AtomicU32; PARAMS]>, events: Receiver<Event>) -> Option<cpal::Stream> {
        let device = cpal::default_host().default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, params, events),
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, params, events),
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, params, events),
            cpal::SampleFormat::I32 => build_stream::<i32>(&device, &config, params, events),
            _ => return None,
        }
        .ok()?;
        stream.play().ok()?;
        Some(stream)
    }

    pub fn update(&self, volume: [f32; 4], dim: DimensionId, s: Soundscape) {
        let env = [
            s.rain,
            s.daylight,
            (dim == DimensionId::EmberDepths) as u8 as f32,
            (dim == DimensionId::AetherIsles) as u8 as f32,
            s.submerged as u8 as f32,
            s.sheltered as u8 as f32,
            s.gate,
            s.city,
            s.cave,
            s.danger,
            s.water,
        ];
        for (param, value) in self.params.iter().zip(volume.into_iter().chain(env)) {
            param.store(value.clamp(0.0, 1.0).to_bits(), Relaxed);
        }
    }

    pub fn play(&self, cue: AudioCue) {
        let _ = self.events.try_send(Event { cue, gain: 1.0, pan: 0.0 });
    }

    /// Plays a sound at a world offset from the listener who looks along `yaw`.
    pub fn play_at(&self, cue: AudioCue, offset: DVec3, yaw: f64, reach: f64) {
        let d = (offset.x * offset.x + offset.y * offset.y + offset.z * offset.z).sqrt();
        if d >= reach { return; }
        let side = (offset.z * yaw.cos() - offset.x * yaw.sin()) / d.max(1.0);
        let gain = (1.0 - d / reach).powi(2) as f32;
        let _ = self.events.try_send(Event { cue, gain, pan: (side * 0.85) as f32 });
    }

    pub fn play_ui_click(&self) {
        self.play(AudioCue::Click);
    }
    pub fn play_footstep(&self, surface: FootSurface) {
        self.play(AudioCue::Step(surface));
    }
    pub fn play_block_place(&self, surface: FootSurface) {
        self.play(AudioCue::Place(surface));
    }
    pub fn play_block_break(&self, surface: FootSurface) {
        self.play(AudioCue::Break(surface));
    }
    pub fn play_entity_hit(&self, killed: bool) {
        self.play(if killed { AudioCue::Fall } else { AudioCue::Hit });
    }
}

fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    params: Arc<[AtomicU32; PARAMS]>,
    events: Receiver<Event>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = config.channels as usize;
    let mut mixer = Mixer::new(config.sample_rate.0 as f32);
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            let scene = Scene::from_params(&params);
            while let Ok(event) = events.try_recv() {
                mixer.trigger(event);
            }
            for frame in data.chunks_mut(channels) {
                let [left, right] = mixer.tick(scene);
                let center = (left + right) * 0.5;
                for (index, value) in frame.iter_mut().enumerate() {
                    *value = T::from_sample(match (channels, index) {
                        (1, _) => center,
                        (_, 0) => left,
                        (_, 1) => right,
                        _ => center * 0.45,
                    });
                }
            }
        },
        |err| log::warn!("Audio stream error: {err}"),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_surfaces_are_audible_finite_and_stereo() {
        fn samples(surface: FootSurface) -> Vec<[f32; 2]> {
            let mut mix = Mixer::new(48000.0);
            mix.trigger(Event { cue: AudioCue::Step(surface), gain: 1.0, pan: 0.0 });
            let scene = Scene {
                volume: [1.0, 0.0, 0.0, 1.0],
                ..Scene::SILENT
            };
            (0..6000).map(|_| mix.tick(scene)).collect()
        }
        let wood = samples(FootSurface::Wood);
        assert_ne!(wood, samples(FootSurface::Snow));
        assert!(wood.iter().any(|[l, r]| (l - r).abs() > 0.001));
        assert!(wood
            .iter()
            .flatten()
            .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
    }

    #[test]
    fn every_mood_and_cue_stays_finite_and_audible() {
        let volume = [1.0, 1.0, 1.0, 1.0];
        let scenes = [
            Scene { volume, ..Scene::SILENT },
            Scene { volume, day: 0.0, cave: 1.0, water: 1.0, ..Scene::SILENT },
            Scene { volume, city: 1.0, ..Scene::SILENT },
            Scene { volume, ember: 1.0, ..Scene::SILENT },
            Scene { volume, sky: 1.0, ..Scene::SILENT },
            Scene { volume, danger: 1.0, ..Scene::SILENT },
        ];
        let moods: Vec<Mood> = scenes.iter().map(Scene::mood).collect();
        assert_eq!(moods, [Mood::Day, Mood::Night, Mood::City, Mood::Ember, Mood::Sky, Mood::Battle]);
        let cues = [AudioCue::Explosion, AudioCue::Roar, AudioCue::Burst, AudioCue::Thunder, AudioCue::Victory, AudioCue::Achievement];
        for (scene, cue) in scenes.into_iter().zip(cues) {
            let mut mix = Mixer::new(24000.0);
            for _ in 0..3 { mix.trigger(Event { cue, gain: 1.0, pan: 0.4 }); }
            let mut energy = 0.0;
            for _ in 0..24000 * 4 {
                let [l, r] = mix.tick(scene);
                assert!(l.is_finite() && r.is_finite() && l.abs() <= 1.0 && r.abs() <= 1.0);
                energy += l * l + r * r;
            }
            assert!(energy / 96000.0 > 1e-5, "{cue:?} is silent");
        }
    }
}
