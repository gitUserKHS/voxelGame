use crate::world::block::{block_id::*, is_fluid};
use crate::world::dimension::DimensionId;
use crate::world::types::BlockId;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use crossbeam_channel::{bounded, Receiver, Sender};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Copy)]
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
            GRASS | SAVANNA_GRASS | DIRT | GARDEN_SOIL | MOSS_BLOCK | MUD => Self::Grass,
            SAND | GRAVEL | DREAM_SAND => Self::Gravel,
            LOG | PINE_LOG | BIRCH_LOG | CHERRY_LOG | ACACIA_LOG | PALM_LOG | OAK_PLANKS => {
                Self::Wood
            }
            SNOW | ICE => Self::Snow,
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

#[derive(Clone, Copy)]
pub enum AudioCue {
    Step(FootSurface),
    Place(FootSurface),
    Break(FootSurface),
    Click,
    Hit,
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
}

#[derive(Clone, Copy)]
struct Voice {
    time: f32,
    duration: f32,
    phase: f32,
    frequency: f32,
    sweep: f32,
    noise: f32,
    brightness: f32,
    level: f32,
    pan: f32,
    arpeggio: bool,
}

impl Voice {
    const SILENT: Self = Self {
        time: 0.0,
        duration: 0.0,
        phase: 0.0,
        frequency: 0.0,
        sweep: 0.0,
        noise: 0.0,
        brightness: 0.0,
        level: 0.0,
        pan: 0.0,
        arpeggio: false,
    };

    fn new(cue: AudioCue, variation: f32) -> Self {
        let (frequency, duration, noise, brightness, sweep, level, arpeggio) = match cue {
            AudioCue::Step(surface) | AudioCue::Place(surface) | AudioCue::Break(surface) => {
                let (f, d, n, b) = surface.impact();
                match cue {
                    AudioCue::Step(_) => (f, d, n, b, -0.25, 0.19, false),
                    AudioCue::Place(_) => (f * 0.92, d * 0.8, n, b, -0.30, 0.28, false),
                    _ => (f * 1.3, d * 1.6, n * 0.85 + 0.1, b, -0.50, 0.32, false),
                }
            }
            AudioCue::Click => (530.0, 0.075, 0.14, 0.66, 0.1, 0.13, false),
            AudioCue::Hit => (112.0, 0.18, 0.52, 0.33, -0.56, 0.38, false),
            AudioCue::Fall => (132.0, 0.31, 0.51, 0.24, -0.70, 0.34, false),
            AudioCue::Splash => (230.0, 0.27, 0.80, 0.77, 0.35, 0.28, false),
            AudioCue::Till => (110.0, 0.26, 0.90, 0.45, -0.30, 0.27, false),
            AudioCue::Harvest => (620.0, 0.31, 0.28, 0.58, 0.03, 0.22, true),
            AudioCue::Feed => (278.0, 0.29, 0.49, 0.52, 0.18, 0.19, true),
            AudioCue::Eat => (177.0, 0.28, 0.74, 0.38, -0.12, 0.22, false),
            AudioCue::Trade => (523.25, 0.62, 0.07, 0.68, 0.0, 0.26, true),
            AudioCue::Gate => (146.83, 1.05, 0.19, 0.43, 0.74, 0.31, true),
            AudioCue::Transit => (196.0, 1.23, 0.40, 0.54, -0.49, 0.29, true),
            AudioCue::Hurt => (132.0, 0.23, 0.36, 0.26, -0.60, 0.32, false),
            AudioCue::Parry => (940.0, 0.24, 0.23, 0.83, -0.18, 0.27, false),
        };
        Self {
            time: 0.0,
            duration,
            phase: 0.0,
            frequency: frequency * (0.94 + variation * 0.12),
            sweep,
            noise,
            brightness,
            level,
            pan: (variation - 0.5) * 0.55,
            arpeggio,
        }
    }

    fn tick(&mut self, dt: f32, noise: f32, low_noise: f32) -> f32 {
        if self.time >= self.duration {
            return 0.0;
        }
        self.time += dt;
        let t = (self.time / self.duration).min(1.0);
        let note = if self.arpeggio {
            [1.0, 1.25, 1.50][((t * 3.0) as usize).min(2)]
        } else {
            1.0
        };
        self.phase = (self.phase + dt * self.frequency * note * (1.0 + self.sweep * t)).fract();
        let phase = self.phase * TAU;
        let tone = phase.sin() * 0.70
            + (phase * 2.0).sin() * 0.20
            + (phase * 3.0).sin() * self.brightness * 0.10;
        let texture = low_noise * (1.0 - self.brightness) + noise * self.brightness;
        let envelope = (self.time / 0.008).min(1.0) * (1.0 - t).powi(3);
        (tone * (1.0 - self.noise) + texture * self.noise) * envelope * self.level
    }
}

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
}

impl Scene {
    #[cfg(test)]
    const SILENT: Self = Self {
        volume: [0.0; 4],
        rain: 0.0,
        day: 1.0,
        ember: 0.0,
        sky: 0.0,
        submerged: 0.0,
        shelter: 0.0,
        gate: 0.0,
    };

    fn from_params(params: &[AtomicU32; 11]) -> Self {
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
        }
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
    voices: [Voice; 16],
    next_voice: usize,
    next_note: f32,
    note: usize,
    music_phase: f32,
    music_env: f32,
    field: [f32; 6],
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
            voices: [Voice::SILENT; 16],
            next_voice: 0,
            next_note: 2.0,
            note: 0,
            music_phase: 0.0,
            music_env: 0.0,
            field: [0.0; 6],
        }
    }

    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn trigger(&mut self, cue: AudioCue) {
        let variation = self.noise() * 0.5 + 0.5;
        self.voices[self.next_voice] = Voice::new(cue, variation);
        self.next_voice = (self.next_voice + 1) % self.voices.len();
    }

    fn tick(&mut self, scene: Scene) -> [f32; 2] {
        let dt = self.dt;
        let white = [self.noise(), self.noise()];
        self.time = (self.time + dt) % 240.0;
        self.phase = (self.phase + 48.0 * dt).fract();
        for (current, wanted) in self.field.iter_mut().zip([
            scene.rain,
            scene.ember,
            scene.sky,
            scene.submerged,
            scene.shelter,
            scene.gate,
        ]) {
            *current += (wanted - *current) * (dt * 3.8);
        }
        let [rain, ember, sky, submerged, shelter, gate] = self.field;
        let low = (self.phase * TAU).sin();
        let breath = 0.57 + (self.time * 1.9).sin() * 0.28 + (self.time * 0.57).sin() * 0.15;
        let overworld = (1.0 - ember - sky).max(0.0);
        let dusk = (1.0 - scene.day * 2.4).clamp(0.0, 1.0);
        let open_air = 1.0 - shelter * 0.78;
        let day_calls = (self.time * 1.56).sin().max(0.0).powi(12);
        let insect = (self.phase * TAU * 67.0).sin() * (self.time * 46.0).sin().max(0.0).powi(5);
        let birds = (self.phase * TAU * 32.0 + (self.time * 55.0).sin()).sin() * day_calls;
        let fauna = ((1.0 - dusk) * birds * 0.015 + dusk * insect * 0.008)
            * overworld
            * open_air
            * (1.0 - rain);
        self.next_note -= dt;
        if self.next_note <= 0.0 {
            self.next_note = 1.1 + (white[0] + 1.0) * 0.72;
            self.note = (self.note + 1) % 8;
            self.music_env = 1.0;
        }
        let notes = [261.63, 329.63, 392.0, 293.66, 440.0, 392.0, 329.63, 293.66];
        let pitch = notes[self.note] * (1.0 - ember * 0.5 + sky * 0.5);
        self.music_phase = (self.music_phase + dt * pitch).fract();
        self.music_env *= 1.0 - dt * 2.2;
        let note_phase = self.music_phase * TAU;
        let bell = (note_phase.sin() * 0.56
            + (note_phase * 2.0).sin() * 0.28
            + (note_phase * 3.0).sin() * 0.16)
            * self.music_env
            * scene.volume[1]
            * 0.10;
        let mut events = [0.0; 2];
        for voice in &mut self.voices {
            let sound = voice.tick(dt, white[0], self.mid[0]) * scene.volume[3];
            events[0] += sound * (0.82 - voice.pan * 0.40);
            events[1] += sound * (0.82 + voice.pan * 0.40);
        }
        for channel in 0..2 {
            let n = white[channel];
            self.slow[channel] += (n - self.slow[channel]) * (dt * 38.0);
            self.mid[channel] += (n - self.mid[channel]) * (dt * 1250.0).min(1.0);
            let wind = self.slow[channel] * breath * (0.36 + sky * 0.45) * (0.25 + 0.75 * open_air);
            let rain_sound = (self.mid[channel] * 0.19 + n * 0.023) * rain * open_air;
            let lava = ember
                * (low * 0.034 * breath + self.slow[channel] * 0.58 + self.mid[channel] * 0.10);
            let gate_hum = gate * (low * 0.045 + (self.phase * TAU * 3.0).sin() * 0.014);
            let ambient = (wind + rain_sound + fauna + lava + gate_hum) * scene.volume[2];
            let full = (ambient + bell + events[channel]) * scene.volume[0];
            self.output[channel] += (full - self.output[channel]) * (dt * 950.0).min(1.0);
            let damped = full * (1.0 - submerged) + self.output[channel] * 0.76 * submerged;
            events[channel] = damped.tanh();
        }
        events
    }
}

pub struct AudioEngine {
    params: Arc<[AtomicU32; 11]>,
    events: Sender<AudioCue>,
    _stream: Option<cpal::Stream>,
}

impl AudioEngine {
    pub fn try_new() -> Self {
        let params = Arc::new(
            [
                0.75_f32, 0.45, 0.65, 0.80, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]
            .map(|value| AtomicU32::new(value.to_bits())),
        );
        let (events, receiver) = bounded(48);
        let stream = Self::init_stream(params.clone(), receiver);
        if stream.is_some() {
            log::info!("Procedural stereo audio initialized");
        } else {
            log::warn!("Audio output unavailable; running silently");
        }
        Self {
            params,
            events,
            _stream: stream,
        }
    }

    fn init_stream(
        params: Arc<[AtomicU32; 11]>,
        events: Receiver<AudioCue>,
    ) -> Option<cpal::Stream> {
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

    pub fn update(
        &self,
        volume: [f32; 4],
        rain: f32,
        daylight: f32,
        dim: DimensionId,
        submerged: bool,
        sheltered: bool,
        gate: f32,
    ) {
        let env = [
            rain,
            daylight,
            (dim == DimensionId::EmberDepths) as u8 as f32,
            (dim == DimensionId::AetherIsles) as u8 as f32,
            submerged as u8 as f32,
            sheltered as u8 as f32,
            gate,
        ];
        for (param, value) in self.params.iter().zip(volume.into_iter().chain(env)) {
            param.store(value.clamp(0.0, 1.0).to_bits(), Relaxed);
        }
    }

    pub fn play(&self, cue: AudioCue) {
        let _ = self.events.try_send(cue);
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
        self.play(if killed {
            AudioCue::Fall
        } else {
            AudioCue::Hit
        });
    }
}

fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    params: Arc<[AtomicU32; 11]>,
    events: Receiver<AudioCue>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = config.channels as usize;
    let mut mixer = Mixer::new(config.sample_rate.0 as f32);
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            let scene = Scene::from_params(&params);
            while let Ok(cue) = events.try_recv() {
                mixer.trigger(cue);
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
            mix.trigger(AudioCue::Step(surface));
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
}
