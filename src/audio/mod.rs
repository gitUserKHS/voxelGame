use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

struct AudioParams {
    master: AtomicU32,
    music: AtomicU32,
    ambient: AtomicU32,
    sfx: AtomicU32,
    rain: AtomicU32,
    daylight: AtomicU32,
    sfx_trigger: AtomicU32,
    sfx_freq: AtomicU32,
    step_trigger: AtomicU32,
    step_soft: AtomicU32,
}

impl AudioParams {
    fn store_f32(atom: &AtomicU32, val: f32) {
        atom.store(val.to_bits(), Ordering::Relaxed);
    }
    fn load_f32(atom: &AtomicU32) -> f32 {
        f32::from_bits(atom.load(Ordering::Relaxed))
    }
}

pub struct AudioEngine {
    params: Arc<AudioParams>,
    _stream: Option<cpal::Stream>,
}

impl AudioEngine {
    pub fn try_new() -> Self {
        let params = Arc::new(AudioParams {
            master: AtomicU32::new(0.75_f32.to_bits()),
            music: AtomicU32::new(0.45_f32.to_bits()),
            ambient: AtomicU32::new(0.65_f32.to_bits()),
            sfx: AtomicU32::new(0.80_f32.to_bits()),
            rain: AtomicU32::new(0.0_f32.to_bits()),
            daylight: AtomicU32::new(1.0_f32.to_bits()),
            sfx_trigger: AtomicU32::new(0),
            sfx_freq: AtomicU32::new(440.0_f32.to_bits()),
            step_trigger: AtomicU32::new(0),
            step_soft: AtomicU32::new(1),
        });

        let stream = Self::init_stream(Arc::clone(&params));
        if stream.is_some() {
            log::info!("Procedural cpal audio engine initialized");
        } else {
            log::warn!("Audio output unavailable; running silently");
        }
        Self {
            params,
            _stream: stream,
        }
    }

    fn init_stream(params: Arc<AudioParams>) -> Option<cpal::Stream> {
        let host = cpal::default_host();
        let device = host.default_output_device()?;
        let config = device.default_output_config().ok()?;
        let sample_rate = config.sample_rate().0 as f32;
        let channels = config.channels() as usize;

        let mut phase_chime = 0.0_f32;
        let mut chime_env = 0.0_f32;
        let mut chime_freq = 523.25_f32;
        let mut chime_timer = 0.0_f32;
        let mut bird_timer = 0.0_f32;
        let mut bird_env = 0.0_f32;
        let mut bird_phase = 0.0_f32;
        let mut bird_base_f = 2200.0_f32;
        let mut cricket_phase = 0.0_f32;
        let mut cricket_lfo = 0.0_f32;
        let mut rng = 0x9e3779b9_u32;
        let mut lp_wind = 0.0_f32;
        let mut lp_rain = 0.0_f32;
        let mut last_trigger = 0_u32;
        let mut sfx_env = 0.0_f32;
        let mut sfx_phase = 0.0_f32;
        let mut sfx_f = 440.0_f32;
        let mut last_step = 0_u32;
        let mut step_env = 0.0_f32;
        let mut step_phase = 0.0_f32;
        let mut step_freq = 110.0_f32;
        let mut note_idx = 0usize;

        // Warm pentatonic Ghibli-like chord palette (C5, D5, E5, G5, A5, C6)
        const NOTES: [f32; 6] = [523.25, 587.33, 659.25, 783.99, 880.0, 1046.5];

        let err_fn = |err| log::warn!("cpal stream error: {err}");

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _| {
                        let master = AudioParams::load_f32(&params.master);
                        let music_vol = AudioParams::load_f32(&params.music);
                        let ambient_vol = AudioParams::load_f32(&params.ambient);
                        let sfx_vol = AudioParams::load_f32(&params.sfx);
                        let rain_amt = AudioParams::load_f32(&params.rain);
                        let day = AudioParams::load_f32(&params.daylight);

                        let trig = params.sfx_trigger.load(Ordering::Relaxed);
                        if trig != last_trigger {
                            last_trigger = trig;
                            sfx_env = 1.0;
                            sfx_phase = 0.0;
                            sfx_f = AudioParams::load_f32(&params.sfx_freq);
                        }

                        let step_t = params.step_trigger.load(Ordering::Relaxed);
                        if step_t != last_step {
                            last_step = step_t;
                            step_env = 1.0;
                            step_phase = 0.0;
                            let soft = params.step_soft.load(Ordering::Relaxed) != 0;
                            step_freq = if soft { 95.0 } else { 145.0 };
                        }

                        for frame in data.chunks_mut(channels) {
                            rng ^= rng << 13;
                            rng ^= rng >> 17;
                            rng ^= rng << 5;
                            let white = ((rng as f32) / (u32::MAX as f32)) * 2.0 - 1.0;

                            // Gentle wind & rain filtered noise
                            lp_wind += (white - lp_wind) * 0.008;
                            lp_rain += (white - lp_rain) * 0.065;
                            let mut ambient = (lp_wind * 0.10 + lp_rain * rain_amt * 0.22) * ambient_vol;

                            // Soft daytime woodland birdsong harmonics (clear weather)
                            bird_timer += 1.0 / sample_rate;
                            if day > 0.45 && rain_amt < 0.25 && bird_timer > 6.5 {
                                bird_timer = 0.0;
                                bird_base_f = 1850.0 + ((rng & 0xFF) as f32 / 255.0) * 650.0;
                                bird_env = 0.08;
                            }
                            if bird_env > 0.0005 {
                                let chirp_mod = (bird_timer * 28.0).sin() * 190.0;
                                bird_phase += (bird_base_f + chirp_mod) / sample_rate;
                                if bird_phase > 1.0 {
                                    bird_phase -= 1.0;
                                }
                                bird_env *= 1.0 - (6.5 / sample_rate);
                                ambient += (bird_phase * std::f32::consts::TAU).sin() * bird_env * ambient_vol * 0.45;
                            }

                            // Soft nighttime evening cricket shimmer
                            if day < 0.30 && rain_amt < 0.25 {
                                cricket_lfo += 11.0 / sample_rate;
                                if cricket_lfo > 1.0 {
                                    cricket_lfo -= 1.0;
                                }
                                let gate = ((cricket_lfo * std::f32::consts::TAU).sin().max(0.0)).powf(2.0);
                                cricket_phase += 3650.0 / sample_rate;
                                if cricket_phase > 1.0 {
                                    cricket_phase -= 1.0;
                                }
                                let night_w = (1.0 - day / 0.30).clamp(0.0, 1.0);
                                ambient += (cricket_phase * std::f32::consts::TAU).sin()
                                    * gate
                                    * night_w
                                    * ambient_vol
                                    * 0.012;
                            }

                            // Soft intermittent chime bed
                            chime_timer += 1.0 / sample_rate;
                            if chime_timer > 4.2 {
                                chime_timer = 0.0;
                                note_idx = (note_idx + (rng as usize % 3) + 1) % NOTES.len();
                                chime_freq = NOTES[note_idx];
                                chime_env = 0.22;
                            }
                            phase_chime += chime_freq / sample_rate;
                            if phase_chime > 1.0 {
                                phase_chime -= 1.0;
                            }
                            chime_env *= 1.0 - (1.4 / sample_rate);
                            let chime = (phase_chime * std::f32::consts::TAU).sin() * chime_env * music_vol * 0.25;

                            // Short tactile foley pulse + subtle walking footstep
                            sfx_phase += sfx_f / sample_rate;
                            sfx_env *= 1.0 - (18.0 / sample_rate);
                            let sfx_sig =
                                (sfx_phase * std::f32::consts::TAU).sin() * sfx_env * sfx_vol * 0.22;

                            step_phase += step_freq / sample_rate;
                            step_env *= 1.0 - (26.0 / sample_rate);
                            let step_sig = ((step_phase * std::f32::consts::TAU).sin() * 0.65 + white * 0.15)
                                * step_env
                                * sfx_vol
                                * 0.11;

                            let sample = ((ambient + chime + sfx_sig + step_sig) * master).clamp(-0.85, 0.85);
                            for ch in frame.iter_mut() {
                                *ch = sample;
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .ok()?,
            _ => return None,
        };
        stream.play().ok()?;
        Some(stream)
    }

    pub fn update(&self, master: f32, music: f32, ambient: f32, sfx: f32, rain: f32, daylight: f32) {
        AudioParams::store_f32(&self.params.master, master);
        AudioParams::store_f32(&self.params.music, music);
        AudioParams::store_f32(&self.params.ambient, ambient);
        AudioParams::store_f32(&self.params.sfx, sfx);
        AudioParams::store_f32(&self.params.rain, rain);
        AudioParams::store_f32(&self.params.daylight, daylight);
    }

    pub fn play_block_place(&self) {
        AudioParams::store_f32(&self.params.sfx_freq, 320.0);
        self.params.sfx_trigger.fetch_add(1, Ordering::Relaxed);
    }

    pub fn play_block_break(&self) {
        AudioParams::store_f32(&self.params.sfx_freq, 210.0);
        self.params.sfx_trigger.fetch_add(1, Ordering::Relaxed);
    }

    pub fn play_ui_click(&self) {
        AudioParams::store_f32(&self.params.sfx_freq, 660.0);
        self.params.sfx_trigger.fetch_add(1, Ordering::Relaxed);
    }

    pub fn play_footstep(&self, soft_ground: bool) {
        self.params
            .step_soft
            .store(if soft_ground { 1 } else { 0 }, Ordering::Relaxed);
        self.params.step_trigger.fetch_add(1, Ordering::Relaxed);
    }

    pub fn play_entity_hit(&self, killed: bool) {
        AudioParams::store_f32(&self.params.sfx_freq, if killed { 125.0 } else { 165.0 });
        self.params.sfx_trigger.fetch_add(1, Ordering::Relaxed);
    }
}
