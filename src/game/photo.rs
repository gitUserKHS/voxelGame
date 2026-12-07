use crate::game::weather::WeatherPhase;
use crate::world::types::DVec3;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PhotoModeState {
    pub active: bool,
    pub anchor_position: DVec3,
    pub camera_position: DVec3,
    pub yaw: f64,
    pub pitch: f64,
    pub fov_override: f32,
    pub exposure_override: f32,
    pub time_override: Option<f64>,
    pub weather_override: Option<WeatherPhase>,
    pub hide_hud: bool,
}

impl Default for PhotoModeState {
    fn default() -> Self {
        Self {
            active: false,
            anchor_position: DVec3::default(),
            camera_position: DVec3::default(),
            yaw: 0.0,
            pitch: 0.0,
            fov_override: 62.0,
            exposure_override: 0.0,
            time_override: None,
            weather_override: None,
            hide_hud: false,
        }
    }
}

impl PhotoModeState {
    pub const MAX_RADIUS: f64 = 64.0;

    pub fn enter(&mut self, pos: DVec3, yaw: f64, pitch: f64, current_fov: f32, current_exp: f32) {
        self.active = true;
        self.anchor_position = pos;
        self.camera_position = pos;
        self.yaw = yaw;
        self.pitch = pitch;
        self.fov_override = current_fov;
        self.exposure_override = current_exp;
        self.time_override = None;
        self.weather_override = None;
    }

    pub fn exit(&mut self) {
        self.active = false;
        self.time_override = None;
        self.weather_override = None;
        self.hide_hud = false;
    }

    pub fn clamp_camera(&mut self) {
        let delta = self.camera_position - self.anchor_position;
        let dist = delta.length();
        if dist > Self::MAX_RADIUS {
            self.camera_position = self.anchor_position + delta.normalized() * Self::MAX_RADIUS;
        }
    }
}

pub fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("png.tmp");
    {
        let file = File::create(&tmp)?;
        let w = BufWriter::new(file);
        let mut encoder = png::Encoder::new(w, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(rgba)
            .map_err(std::io::Error::other)?;
    }
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub fn next_photo_path(photos_dir: &Path) -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for idx in 0..1000 {
        let candidate = photos_dir.join(format!("koa_{ts}_{idx:03}.png"));
        if !candidate.exists() {
            return candidate;
        }
    }
    photos_dir.join(format!("koa_{ts}.png"))
}
