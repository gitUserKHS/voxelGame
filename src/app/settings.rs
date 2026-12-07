use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum GraphicsPreset {
    Fast = 0,
    Balanced = 1,
    CinematicUltra = 2,
}

impl GraphicsPreset {
    pub fn label_ko(self) -> &'static str {
        match self {
            GraphicsPreset::Fast => "빠름 (75+ FPS)",
            GraphicsPreset::Balanced => "밸런스 (추천)",
            GraphicsPreset::CinematicUltra => "시네마틱 울트라",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ColorMood {
    WarmCinematic = 0,
    NaturalPhotoreal = 1,
    DreamySolas = 2,
}

impl ColorMood {
    pub fn label_ko(self) -> &'static str {
        match self {
            ColorMood::WarmCinematic => "따뜻한 지브리 감성",
            ColorMood::NaturalPhotoreal => "차분한 포토리얼 자연광",
            ColorMood::DreamySolas => "몽환 판타지 솔라스",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CloudStyle {
    Volumetric3D = 0,
    VoxelWorld = 1,
    Off = 2,
}

impl CloudStyle {
    pub fn label_ko(self) -> &'static str {
        match self {
            CloudStyle::Volumetric3D => "3D 볼류메트릭 구름",
            CloudStyle::VoxelWorld => "복셀 구름",
            CloudStyle::Off => "끄기",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub fullscreen: bool,
    pub preset: GraphicsPreset,
    pub color_mood: ColorMood,
    pub view_radius: i32,
    pub fov_degrees: f32,
    pub mouse_sensitivity: f32,
    pub shadow_quality: i32,    // 0=Off, 1=Medium, 2=High CSM
    pub cloud_style: CloudStyle,
    pub water_quality: i32,     // 0=Low, 1=Medium, 2=High SSR+Caustics
    pub godrays_quality: i32,   // 0=Off, 1=Medium, 2=High
    pub gtao_enabled: bool,
    pub bloom_strength: f32,
    pub exposure_ev: f32,
    pub fog_density: f32,
    pub reduce_glare: bool,
    pub vsync: bool,
    pub invert_y: bool,
    pub show_crosshair: bool,
    pub show_debug_f3: bool,
    pub master_volume: f32,
    pub music_volume: f32,
    pub ambient_volume: f32,
    pub sfx_volume: f32,
    pub ui_scale: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fullscreen: true,
            preset: GraphicsPreset::Balanced,
            color_mood: ColorMood::WarmCinematic,
            view_radius: 10,
            fov_degrees: 72.0,
            mouse_sensitivity: 0.0014,
            shadow_quality: 2,
            cloud_style: CloudStyle::Volumetric3D,
            water_quality: 2,
            godrays_quality: 2,
            gtao_enabled: true,
            bloom_strength: 0.90,
            exposure_ev: 0.0,
            fog_density: 1.0,
            reduce_glare: false,
            vsync: true,
            invert_y: false,
            show_crosshair: true,
            show_debug_f3: false,
            master_volume: 0.75,
            music_volume: 0.45,
            ambient_volume: 0.65,
            sfx_volume: 0.80,
            ui_scale: 1.0,
        }
    }
}

impl Settings {
    pub fn apply_preset(&mut self, preset: GraphicsPreset) {
        self.preset = preset;
        match preset {
            GraphicsPreset::Fast => {
                self.view_radius = 5;
                self.shadow_quality = 1;
                self.cloud_style = CloudStyle::Volumetric3D;
                self.water_quality = 1;
                self.godrays_quality = 1;
                self.gtao_enabled = false;
                self.bloom_strength = 0.65;
            }
            GraphicsPreset::Balanced => {
                self.view_radius = 10;
                self.shadow_quality = 2;
                self.cloud_style = CloudStyle::Volumetric3D;
                self.water_quality = 2;
                self.godrays_quality = 2;
                self.gtao_enabled = true;
                self.bloom_strength = 0.90;
            }
            GraphicsPreset::CinematicUltra => {
                self.view_radius = 14;
                self.shadow_quality = 2;
                self.cloud_style = CloudStyle::Volumetric3D;
                self.water_quality = 2;
                self.godrays_quality = 2;
                self.gtao_enabled = true;
                self.bloom_strength = 1.05;
            }
        }
        self.sanitize();
    }

    pub fn sanitize(&mut self) {
        self.view_radius = self.view_radius.clamp(3, 16);
        self.fov_degrees = if self.fov_degrees.is_finite() {
            self.fov_degrees.clamp(55.0, 100.0)
        } else {
            72.0
        };
        self.mouse_sensitivity = if self.mouse_sensitivity.is_finite() {
            self.mouse_sensitivity.clamp(0.0002, 0.006)
        } else {
            0.0014
        };
        self.shadow_quality = self.shadow_quality.clamp(0, 2);
        self.water_quality = self.water_quality.clamp(0, 2);
        self.godrays_quality = self.godrays_quality.clamp(0, 2);
        self.bloom_strength = if self.bloom_strength.is_finite() {
            self.bloom_strength.clamp(0.0, 2.0)
        } else {
            0.9
        };
        self.exposure_ev = if self.exposure_ev.is_finite() {
            self.exposure_ev.clamp(-2.0, 2.0)
        } else {
            0.0
        };
        self.fog_density = if self.fog_density.is_finite() {
            self.fog_density.clamp(0.0, 2.0)
        } else {
            1.0
        };
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.music_volume = self.music_volume.clamp(0.0, 1.0);
        self.ambient_volume = self.ambient_volume.clamp(0.0, 1.0);
        self.sfx_volume = self.sfx_volume.clamp(0.0, 1.0);
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.8, 1.5)
        } else {
            1.0
        };
    }

    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut s: Self = toml::from_str(&raw).unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut clean = self.clone();
        clean.sanitize();
        let text = toml::to_string_pretty(&clean).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(tmp, path)?;
        Ok(())
    }
}

pub fn app_data_root() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("KoaVoxel")
    } else {
        std::env::temp_dir().join("KoaVoxel")
    }
}
