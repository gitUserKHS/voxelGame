use crate::world::block::block_id;
use crate::world::dimension::DimensionId;
use crate::world::landform::{Pool, Volcano};
use crate::world::trees::{populate_aether_features, populate_section_features, populate_section_flora};
use crate::world::types::{
    block_index, BlockId, DVec3, Section, SectionCoord, SectionState, SEA_LEVEL,
    SECTION_SIZE, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Biome {
    Ocean = 0,
    TropicalLagoon = 1,
    Beach = 2,
    Meadow = 3,
    OakBirchForest = 4,
    AutumnGrove = 5,
    CherryHills = 6,
    AlpineTaiga = 7,
    SnowyPeaks = 8,
    Badlands = 9,
    Desert = 10,
    Savanna = 11,
    Swamp = 12,
    VolcanicCoast = 13,
}

impl Biome {
    pub const COUNT: usize = 14;

    pub fn name_ko(self) -> &'static str {
        match self {
            Biome::Ocean => "깊은 바다",
            Biome::TropicalLagoon => "에메랄드 산호초",
            Biome::Beach => "고운 모래 해변",
            Biome::Meadow => "야생화 초원",
            Biome::OakBirchForest => "참나무·자작나무 숲",
            Biome::AutumnGrove => "가을 단풍 숲",
            Biome::CherryHills => "벚꽃 언덕",
            Biome::AlpineTaiga => "고산 침엽수림",
            Biome::SnowyPeaks => "만년설 돌로미티 봉우리",
            Biome::Badlands => "붉은 협곡 배드랜드",
            Biome::Desert => "황금 사구와 오아시스",
            Biome::Savanna => "아카시아 사바나",
            Biome::Swamp => "안개 버드나무 늪",
            Biome::VolcanicCoast => "현무암 화산 해안",
        }
    }

    pub fn name_en(self) -> &'static str {
        match self {
            Biome::Ocean => "Deep Ocean",
            Biome::TropicalLagoon => "Coral Lagoon",
            Biome::Beach => "Sandy Beach",
            Biome::Meadow => "Wildflower Meadow",
            Biome::OakBirchForest => "Oak & Birch Forest",
            Biome::AutumnGrove => "Autumn Maple Grove",
            Biome::CherryHills => "Cherry Blossom Hills",
            Biome::AlpineTaiga => "Alpine Taiga",
            Biome::SnowyPeaks => "Snowy Dolomite Peaks",
            Biome::Badlands => "Terraced Badlands",
            Biome::Desert => "Golden Dunes",
            Biome::Savanna => "Acacia Savanna",
            Biome::Swamp => "Misty Willow Swamp",
            Biome::VolcanicCoast => "Volcanic Basalt Coast",
        }
    }

    pub fn from_name(query: &str) -> Option<Self> {
        let q = query.trim().to_lowercase();
        let clean = q.strip_prefix("minecraft:").unwrap_or(&q);
        match clean {
            "ocean" | "deep_ocean" | "바다" => Some(Biome::Ocean),
            "lagoon" | "tropical_lagoon" | "coral" | "산호초" => Some(Biome::TropicalLagoon),
            "beach" | "해변" => Some(Biome::Beach),
            "meadow" | "plains" | "초원" => Some(Biome::Meadow),
            "forest" | "oak_birch_forest" | "birch_forest" | "숲" => Some(Biome::OakBirchForest),
            "autumn" | "autumn_grove" | "단풍" => Some(Biome::AutumnGrove),
            "cherry" | "cherry_hills" | "cherry_grove" | "벚꽃" => Some(Biome::CherryHills),
            "taiga" | "alpine_taiga" | "침엽수" => Some(Biome::AlpineTaiga),
            "snowy_peaks" | "peaks" | "snow" | "설산" => Some(Biome::SnowyPeaks),
            "badlands" | "배드랜드" => Some(Biome::Badlands),
            "desert" | "사막" => Some(Biome::Desert),
            "savanna" | "사바나" => Some(Biome::Savanna),
            "swamp" | "늪" => Some(Biome::Swamp),
            "volcanic" | "volcanic_coast" | "화산" => Some(Biome::VolcanicCoast),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TerrainPreset {
    /// Classic editions: worlds saved before the grand landforms keep generating with them.
    Balanced,
    Highlands,
    Archipelago,
    /// Grand editions, used by every new world.
    Grand,
    Alps,
    Islands,
}

impl TerrainPreset {
    /// The editions a new world can choose from.
    pub const CHOICES: [Self; 3] = [Self::Grand, Self::Alps, Self::Islands];

    /// Whether the grand landforms shape this world.
    pub const fn grand(self) -> bool {
        matches!(self, Self::Grand | Self::Alps | Self::Islands)
    }

    pub fn id(self) -> &'static str {
        match self {
            TerrainPreset::Balanced => "balanced",
            TerrainPreset::Highlands => "highlands",
            TerrainPreset::Archipelago => "archipelago",
            TerrainPreset::Grand => "grand",
            TerrainPreset::Alps => "alps",
            TerrainPreset::Islands => "islands",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "highlands" => TerrainPreset::Highlands,
            "archipelago" => TerrainPreset::Archipelago,
            "grand" => TerrainPreset::Grand,
            "alps" => TerrainPreset::Alps,
            "islands" => TerrainPreset::Islands,
            _ => TerrainPreset::Balanced,
        }
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            TerrainPreset::Balanced => "클래식 밸런스",
            TerrainPreset::Highlands => "클래식 고원",
            TerrainPreset::Archipelago => "클래식 군도",
            TerrainPreset::Grand => "대자연 (추천)",
            TerrainPreset::Alps => "설산과 협곡",
            TerrainPreset::Islands => "산호 바다와 기암섬",
        }
    }
}

#[inline]
pub fn hash64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

#[inline]
pub(crate) fn unit(x: u64) -> f64 {
    ((hash64(x) >> 11) as f64) * (1.0 / 9007199254740992.0)
}

#[inline]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
pub(crate) fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

#[inline]
pub(crate) fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = clamp01((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn trilerp(
    c000: f64,
    c100: f64,
    c010: f64,
    c110: f64,
    c001: f64,
    c101: f64,
    c011: f64,
    c111: f64,
    tx: f64,
    ty: f64,
    tz: f64,
) -> f64 {
    let c00 = lerp(c000, c100, tx);
    let c10 = lerp(c010, c110, tx);
    let c01 = lerp(c001, c101, tx);
    let c11 = lerp(c011, c111, tx);
    let c0 = lerp(c00, c10, ty);
    let c1 = lerp(c01, c11, ty);
    lerp(c0, c1, tz)
}

#[derive(Clone, Copy, Debug)]
pub struct ClimateSample {
    pub continental: f64,
    pub temperature: f64,
    pub humidity: f64,
    pub uplift: f64,
    pub erosion: f64,
    pub variant: f64,
    pub river_distance: f64,
    pub river_mask: f64,
    pub warp_x: f64,
    pub warp_z: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct ColumnSample {
    pub surface: i32,
    pub biome: Biome,
    pub river_distance: f64,
    pub ravine_distance: f64,
    pub overhang_strength: f64,
    /// Still liquid fills the column up to here: the sea, or a highland lake or crater.
    pub water_level: i32,
    /// The liquid above sea level is lava.
    pub molten: bool,
    /// Caves stay below this height so nothing drains a lake.
    pub cave_ceiling: i32,
    /// Above one half, the bedrock here is banded badlands clay (grand editions).
    pub red_rock: f64,
    /// Height of a floating iceberg above the waterline.
    pub ice: f64,
    /// 0 on temperate coasts to 1 where the sea carries ice (grand editions).
    pub chill: f64,
}

impl Default for ColumnSample {
    fn default() -> Self {
        Self {
            surface: SEA_LEVEL,
            biome: Biome::Meadow,
            river_distance: 1.0,
            ravine_distance: 1.0,
            overhang_strength: 0.0,
            water_level: SEA_LEVEL,
            molten: false,
            cave_ceiling: WORLD_MAX_Y,
            red_rock: 0.0,
            ice: 0.0,
            chill: 0.0,
        }
    }
}

/// Cached 34x34 column metadata for a single `(sx, sz)` chunk column so all 10 vertical sections
/// share height, biome, slope, and overhang values (Noisium/C2ME column reuse optimization).
pub struct ColumnChunkData {
    pub cols: Vec<ColumnSample>, // 34x34 = 1156 elements covering (-1..=32)
    pub max_surf: i32,
    pub skyline_top: i32,
    pub min_surf: i32,
}

impl ColumnChunkData {
    #[inline]
    pub fn get(&self, px: usize, pz: usize) -> ColumnSample {
        self.cols[pz * (SECTION_SIZE + 2) + px]
    }
}

fn interpolate_column(
    a: ColumnSample,
    b: ColumnSample,
    c: ColumnSample,
    d: ColumnSample,
    tx: f64,
    tz: f64,
) -> ColumnSample {
    let blend = |a, b, c, d| lerp(lerp(a, b, tx), lerp(c, d, tx), tz);
    let biome = match (tx >= 0.5, tz >= 0.5) {
        (false, false) => a.biome,
        (true, false) => b.biome,
        (false, true) => c.biome,
        (true, true) => d.biome,
    };
    ColumnSample {
        surface: blend(a.surface as f64, b.surface as f64, c.surface as f64, d.surface as f64)
            .round() as i32,
        biome,
        river_distance: blend(a.river_distance, b.river_distance, c.river_distance, d.river_distance),
        ravine_distance: blend(a.ravine_distance, b.ravine_distance, c.ravine_distance, d.ravine_distance),
        overhang_strength: blend(a.overhang_strength, b.overhang_strength, c.overhang_strength, d.overhang_strength),
        red_rock: blend(a.red_rock, b.red_rock, c.red_rock, d.red_rock),
        ice: blend(a.ice, b.ice, c.ice, d.ice),
        chill: blend(a.chill, b.chill, c.chill, d.chill),
        ..a
    }
}

/// Which cities terrain generation builds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CityRule {
    /// No cities: new Survival and Creative worlds.
    None,
    /// The 9×9 district cities of worlds created before City mode, kept as scenery.
    #[default]
    Scattered,
    /// One metropolis at the world's origin: City worlds.
    Metropolis,
}

#[derive(Clone)]
pub struct TerrainGenerator {
    seed: u64,
    preset: TerrainPreset,
    dimension: DimensionId,
    cities: CityRule,
    col_cache: Arc<RwLock<FxHashMap<(i32, i32), Arc<ColumnChunkData>>>>,
    pub(crate) caves: Arc<super::caves::CaveMap>,
    pub(crate) lakes: Arc<RwLock<FxHashMap<(i32, i32), Option<Pool>>>>,
    pub(crate) volcanoes: Arc<RwLock<FxHashMap<(i32, i32), Option<Volcano>>>>,
}

impl TerrainGenerator {
    pub fn new(seed: u64, preset: TerrainPreset) -> Self {
        Self::new_with_dimension(seed, preset, DimensionId::Overworld)
    }

    pub fn new_with_dimension(seed: u64, preset: TerrainPreset, dimension: DimensionId) -> Self {
        Self {
            seed,
            preset,
            dimension,
            cities: CityRule::default(),
            col_cache: Arc::new(RwLock::new(FxHashMap::default())),
            caves: Arc::default(),
            lakes: Arc::default(),
            volcanoes: Arc::default(),
        }
    }

    /// Sets which cities this world has. Call before any column is sampled.
    pub fn with_cities(mut self, cities: CityRule) -> Self {
        self.cities = cities;
        self
    }

    /// The city rule, if this dimension can hold cities at all.
    pub fn cities(&self) -> CityRule {
        if self.dimension == DimensionId::Overworld { self.cities } else { CityRule::None }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn preset(&self) -> TerrainPreset {
        self.preset
    }

    pub fn dimension(&self) -> DimensionId {
        self.dimension
    }

    #[inline]
    pub fn noise2(&self, x: f64, z: f64, salt: u64) -> f64 {
        let xi = x.floor() as i32;
        let zi = z.floor() as i32;
        let tx = fade(x - xi as f64);
        let tz = fade(z - zi as f64);
        let sample = |px: i32, pz: i32| -> f64 {
            unit(
                self.seed
                    ^ salt
                    ^ hash64(px as u32 as u64)
                    ^ (hash64(pz as u32 as u64) << 1),
            ) * 2.0
                - 1.0
        };
        lerp(
            lerp(sample(xi, zi), sample(xi + 1, zi), tx),
            lerp(sample(xi, zi + 1), sample(xi + 1, zi + 1), tx),
            tz,
        )
    }

    #[inline]
    pub fn noise3(&self, x: f64, y: f64, z: f64, salt: u64) -> f64 {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let zi = z.floor() as i32;
        let tx = fade(x - xi as f64);
        let ty = fade(y - yi as f64);
        let tz = fade(z - zi as f64);
        let sample = |px: i32, py: i32, pz: i32| -> f64 {
            unit(
                self.seed
                    ^ salt
                    ^ hash64(px as u32 as u64)
                    ^ (hash64(py as u32 as u64) << 1)
                    ^ (hash64(pz as u32 as u64) << 2),
            ) * 2.0
                - 1.0
        };
        let z0 = lerp(
            lerp(sample(xi, yi, zi), sample(xi + 1, yi, zi), tx),
            lerp(sample(xi, yi + 1, zi), sample(xi + 1, yi + 1, zi), tx),
            ty,
        );
        let z1 = lerp(
            lerp(sample(xi, yi, zi + 1), sample(xi + 1, yi, zi + 1), tx),
            lerp(sample(xi, yi + 1, zi + 1), sample(xi + 1, yi + 1, zi + 1), tx),
            ty,
        );
        lerp(z0, z1, tz)
    }

    #[inline]
    pub fn fbm2(&self, x: f64, z: f64, salt: u64, octaves: i32) -> f64 {
        let mut sum = 0.0;
        let mut amplitude = 0.5;
        let mut frequency = 1.0;
        let mut norm = 0.0;
        for i in 0..octaves {
            sum += self.noise2(
                x * frequency,
                z * frequency,
                salt.wrapping_add((i as u64).wrapping_mul(0x10001)),
            ) * amplitude;
            norm += amplitude;
            amplitude *= 0.5;
            frequency *= 2.03;
        }
        sum / norm
    }

    pub fn sample_climate(&self, x: i32, z: i32) -> ClimateSample {
        let xf = x as f64;
        let zf = z as f64;
        let warp_x = self.noise2(xf / 620.0, zf / 620.0, 3) * 78.0
            + self.noise2(xf / 230.0, zf / 230.0, 5) * 18.0;
        let warp_z = self.noise2(xf / 620.0, zf / 620.0, 7) * 78.0
            + self.noise2(xf / 230.0, zf / 230.0, 9) * 18.0;
        let wx = xf + warp_x;
        let wz = zf + warp_z;

        let mut continental = self.fbm2(wx / 780.0, wz / 780.0, 11, 5);
        let temperature = self.fbm2(wx / 560.0, wz / 560.0, 29, 3) - (zf.abs() / 16500.0);
        let humidity = self.fbm2(wx / 500.0, wz / 500.0, 47, 3);
        let mut uplift = self.fbm2(wx / 460.0, wz / 460.0, 71, 4);
        let mut erosion = clamp01(0.5 + self.fbm2(wx / 360.0, wz / 360.0, 83, 4) * 0.5);
        let variant = self.fbm2(wx / 420.0, wz / 420.0, 97, 3);

        match self.preset {
            TerrainPreset::Highlands | TerrainPreset::Alps => {
                continental = (continental + 0.08).clamp(-1.0, 1.0);
                uplift = (uplift * 1.18 + 0.12).clamp(-1.0, 1.0);
                erosion = clamp01(erosion * 0.88);
            }
            TerrainPreset::Archipelago | TerrainPreset::Islands => {
                continental = (continental * 0.86 - 0.14).clamp(-1.0, 1.0);
                uplift = (uplift * 0.78 - 0.02).clamp(-1.0, 1.0);
                erosion = clamp01(0.14 + erosion * 0.86);
            }
            TerrainPreset::Balanced | TerrainPreset::Grand => {}
        }

        let river_field = self.fbm2(
            (xf + warp_x * 1.45) / 410.0,
            (zf + warp_z * 1.45) / 410.0,
            303,
            4,
        );
        let river_meander = self.noise2(
            (xf - warp_z * 0.35) / 145.0,
            (zf + warp_x * 0.35) / 145.0,
            317,
        ) * 0.095;
        let river_distance = (river_field + river_meander).abs();
        let river_mask = 1.0 - smoothstep(0.012, 0.092, river_distance);

        ClimateSample {
            continental,
            temperature,
            humidity,
            uplift,
            erosion,
            variant,
            river_distance,
            river_mask,
            warp_x,
            warp_z,
        }
    }

    pub fn classify_biome(&self, c: &ClimateSample) -> Biome {
        let mountain_potential =
            0.5 + c.uplift * 0.5 + c.continental * 0.28 - (c.erosion - 0.5) * 0.32;

        if c.continental < -0.255 {
            if c.temperature > 0.18 && c.continental > -0.34 {
                return Biome::TropicalLagoon;
            }
            return Biome::Ocean;
        }
        if c.continental < -0.115 {
            if c.temperature < -0.10 && c.variant > 0.22 {
                return Biome::VolcanicCoast;
            }
            if c.temperature > 0.22 && c.humidity > 0.02 {
                return Biome::TropicalLagoon;
            }
            return Biome::Beach;
        }
        if c.river_mask > 0.62 && c.continental < 0.24 && mountain_potential < 0.58 {
            return Biome::Beach;
        }

        if mountain_potential > 0.67 {
            if c.temperature < -0.06 {
                return Biome::SnowyPeaks;
            }
            if c.temperature > 0.24 && c.humidity < -0.02 {
                return Biome::Badlands;
            }
            return Biome::AlpineTaiga;
        }
        if c.temperature < -0.24 && (mountain_potential > 0.54 || c.continental > 0.36) {
            return Biome::SnowyPeaks;
        }
        if c.temperature < -0.14 {
            return Biome::AlpineTaiga;
        }

        if c.temperature > 0.24 {
            if c.humidity < -0.14 {
                if c.variant > 0.18 || c.uplift > 0.18 {
                    return Biome::Badlands;
                }
                return Biome::Desert;
            }
            if c.humidity < 0.14 {
                return Biome::Savanna;
            }
        }

        if c.humidity > 0.36 && c.continental < 0.18 && mountain_potential < 0.56 {
            return Biome::Swamp;
        }

        if c.humidity > 0.02 {
            if c.variant > 0.32 && c.temperature > -0.05 && c.temperature < 0.28 {
                return Biome::CherryHills;
            }
            if c.variant < -0.24 && c.temperature < 0.18 {
                return Biome::AutumnGrove;
            }
            return Biome::OakBirchForest;
        }

        if c.variant > 0.42 && c.temperature > -0.04 {
            return Biome::CherryHills;
        }

        Biome::Meadow
    }

    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
        self.generated_column(x, z).biome
    }

    fn column_from_climate(&self, x: i32, z: i32, c: &ClimateSample) -> ColumnSample {
        let biome = self.classify_biome(c);
        let xf = x as f64;
        let zf = z as f64;
        let wx = xf + c.warp_x;
        let wz = zf + c.warp_z;

        let detail = self.fbm2(wx / 96.0, wz / 96.0, 131, 3);
        let rolling = self.fbm2(wx / 225.0, wz / 225.0, 137, 4);
        let ridge_raw = self.fbm2(wx / 460.0, wz / 460.0, 101, 5);
        let ridge = 1.0 - ridge_raw.abs();
        let ridge_shape = smoothstep(0.35, 0.88, ridge).powf(1.42);

        let land_blend = smoothstep(-0.275, -0.105, c.continental);
        let inland = smoothstep(-0.13, 0.44, c.continental);
        let mountain_potential =
            0.5 + c.uplift * 0.5 + c.continental * 0.28 - (c.erosion - 0.5) * 0.32;
        let hill_mask = smoothstep(0.38, 0.62, mountain_potential) * land_blend;
        let mountain_mask = smoothstep(0.58, 0.77, mountain_potential)
            * smoothstep(-0.10, 0.14, c.continental);
        let erosion_factor = lerp(1.0, 0.42, smoothstep(0.46, 0.84, c.erosion));

        let ocean_shelf = smoothstep(-0.46, -0.25, c.continental);
        let mut ocean_floor = 40.0 + ocean_shelf * 14.0 + detail * 3.0;
        let lagoon_mask = smoothstep(0.10, 0.30, c.temperature)
            * (1.0 - smoothstep(-0.26, -0.12, c.continental));
        ocean_floor = lerp(ocean_floor, SEA_LEVEL as f64 - 5.5 + detail * 2.2, lagoon_mask * 0.8);

        let land_base = 65.0 + inland * 13.0 + rolling * (4.5 + hill_mask * 5.0);
        let hill_relief = hill_mask * (5.5 + ridge_shape * 18.0) * erosion_factor;
        let mountain_relief = mountain_mask * (22.0 + ridge_shape * 96.0) * erosion_factor;

        let mut height = lerp(
            ocean_floor,
            land_base + hill_relief + mountain_relief + detail * (2.6 + mountain_mask * 4.5),
            land_blend,
        );

        let coast_band = 1.0 - smoothstep(0.02, 0.12, (c.continental + 0.185).abs());
        let cliff_coast = if c.temperature < -0.10 && c.variant > 0.22 { 1.0 } else { 0.0 };
        height = lerp(
            height,
            SEA_LEVEL as f64 - 0.8 + detail * 1.4,
            coast_band * 0.82 * (1.0 - cliff_coast * 0.65),
        );
        if cliff_coast > 0.5 {
            height += smoothstep(-0.20, -0.10, c.continental) * (8.0 + ridge_shape * 12.0);
        }

        let desert_mask = smoothstep(0.20, 0.38, c.temperature)
            * (1.0 - smoothstep(-0.22, -0.05, c.humidity))
            * land_blend;
        if desert_mask > 0.0 {
            let dune = ((wx * 0.045 + wz * 0.025 + detail * 1.8).sin() * 0.5 + 0.5) * 7.5;
            height += (dune + self.fbm2(wx / 64.0, wz / 64.0, 331, 3) * 4.0) * desert_mask;
        }

        let badlands_mask = if biome == Biome::Badlands { 1.0 } else { 0.0 };
        if badlands_mask > 0.5 {
            let plateau = height + 16.0;
            let step_h = 6.0;
            let quantized = (plateau / step_h).floor() * step_h;
            let frac = (plateau / step_h).fract();
            height = lerp(height, quantized + smoothstep(0.75, 0.95, frac) * step_h, 0.72);
        }

        let swamp_mask = smoothstep(0.28, 0.50, c.humidity)
            * (1.0 - smoothstep(0.08, 0.26, c.continental))
            * (1.0 - smoothstep(0.50, 0.64, mountain_potential))
            * land_blend;
        height = lerp(
            height,
            SEA_LEVEL as f64 + 0.8 + detail * 1.3,
            swamp_mask * 0.78,
        );

        let river_carve = c.river_mask * land_blend * (1.0 - mountain_mask * 0.70);
        let river_bed = SEA_LEVEL as f64 - 3.2 + smoothstep(0.0, 0.092, c.river_distance) * 2.0;
        height = lerp(height, river_bed, river_carve * 0.94);

        let ravine_field = self.noise2(
            (xf + c.warp_x * 0.55) / 86.0,
            (zf + c.warp_z * 0.55) / 340.0,
            401,
        ) + self.noise2(
            (xf - c.warp_z) / 230.0,
            (zf + c.warp_x) / 230.0,
            409,
        ) * 0.14;

        let overhang_strength = (mountain_mask * 0.85
            + badlands_mask * 0.70
            + cliff_coast * 0.55
            + hill_mask * ridge_shape * 0.35)
            .clamp(0.0, 1.0);

        ColumnSample {
            surface: (height.round() as i32).clamp(WORLD_MIN_Y + 2, WORLD_MAX_Y - 12),
            biome,
            river_distance: c.river_distance,
            ravine_distance: ravine_field.abs(),
            overhang_strength,
            ..ColumnSample::default()
        }
    }

    pub fn sample_column(&self, x: i32, z: i32) -> ColumnSample {
        let c = self.sample_climate(x, z);
        let mut col = if self.preset.grand() { self.grand_column(x, z, &c) } else { self.column_from_climate(x, z, &c) };
        if self.cities() == CityRule::Metropolis {
            // Level the ground for the metropolis and let its river run through the land.
            let (surface, wild) = crate::world::metro::shape_terrain(self.seed, x, z, col.surface);
            col.surface = surface.clamp(WORLD_MIN_Y + 2, WORLD_MAX_Y - 12);
            col.overhang_strength *= wild;
            if wild < 0.999 {
                col.ice = 0.0;
                col.ravine_distance = 1.0;
            }
            if wild < 0.45 {
                col.biome = Biome::Meadow;
            }
        }
        col
    }

    pub fn generated_column(&self, x: i32, z: i32) -> ColumnSample {
        let sx = x.div_euclid(SECTION_SIZE_I32);
        let sz = z.div_euclid(SECTION_SIZE_I32);
        if let Some(data) = self.col_cache.read().get(&(sx, sz)) {
            return data.get(
                x.rem_euclid(SECTION_SIZE_I32) as usize + 1,
                z.rem_euclid(SECTION_SIZE_I32) as usize + 1,
            );
        }
        let x0 = x.div_euclid(4) * 4;
        let z0 = z.div_euclid(4) * 4;
        let tx = x.rem_euclid(4) as f64 * 0.25;
        let tz = z.rem_euclid(4) as f64 * 0.25;
        let a = self.sample_column(x0, z0);
        let mut col = if tx == 0.0 && tz == 0.0 {
            a
        } else {
            let b = self.sample_column(x0 + 4, z0);
            let c = self.sample_column(x0, z0 + 4);
            let d = self.sample_column(x0 + 4, z0 + 4);
            interpolate_column(a, b, c, d, tx, tz)
        };
        self.apply_pools(&mut col, x, z, &self.pools_in(x, z, x, z));
        col
    }

    pub fn surface_height(&self, x: i32, z: i32) -> i32 {
        match self.dimension {
            DimensionId::Overworld => {
                let col = self.generated_column(x, z);
                self.overworld_surface(x, z, col)
            }
            DimensionId::EmberDepths => {
                // Solid volcanic cavern floor height estimate
                let f = self.fbm2(x as f64 / 90.0, z as f64 / 90.0, 733, 3);
                (46.0 + f * 14.0).round() as i32
            }
            DimensionId::AetherIsles => {
                self.aether_surface(x, z).unwrap_or(WORLD_MIN_Y)
            }
        }
    }

    /// Block that covers level ground at a column.
    pub(crate) fn surface_top(&self, x: i32, z: i32) -> BlockId {
        let col = self.generated_column(x, z);
        if self.preset.grand() {
            // Judged by the land's own slope, so graded ground matches what lies beside it.
            let h = |dx: i32, dz: i32| self.generated_column(x + dx, z + dz).surface;
            let slope = f64::from((h(1, 0) - h(-1, 0)).abs().max((h(0, 1) - h(0, -1)).abs())) * 0.5;
            return self.ground_block(&col, slope.min(1.0), true, x, col.surface, z);
        }
        match col.biome {
            Biome::SnowyPeaks => block_id::SNOW,
            _ if col.surface > 158 => block_id::SNOW,
            Biome::AlpineTaiga if col.surface > 134 => block_id::SNOW,
            Biome::Badlands => pick_terracotta_band(self, x, col.surface, z),
            Biome::Desert | Biome::Beach | Biome::TropicalLagoon => block_id::SAND,
            Biome::Savanna => block_id::SAVANNA_GRASS,
            Biome::VolcanicCoast => block_id::BASALT,
            _ => block_id::GRASS,
        }
    }

    /// Height to stand on: the ground, or the surface of the liquid above it.
    pub fn dry_height(&self, x: i32, z: i32) -> i32 {
        let water = if self.dimension == DimensionId::Overworld { self.generated_column(x, z).water_level } else { WORLD_MIN_Y };
        self.surface_height(x, z).max(water + 1)
    }

    fn overhang_noise(&self, x: f64, y: f64, z: f64) -> f64 {
        self.noise3(x / 36.0, y / 22.0, z / 36.0, 521) * 14.0
            + self.noise3(x / 17.0, y / 15.0, z / 17.0, 541) * 5.0
    }

    pub(crate) fn overworld_surface(&self, x: i32, z: i32, col: ColumnSample) -> i32 {
        if col.overhang_strength <= 0.06 {
            return col.surface;
        }
        let x0 = (x.div_euclid(4) * 4) as f64;
        let z0 = (z.div_euclid(4) * 4) as f64;
        let tx = x.rem_euclid(4) as f64 * 0.25;
        let tz = z.rem_euclid(4) as f64 * 0.25;
        let plane = |y: i32| {
            let y = y as f64;
            [
                self.overhang_noise(x0, y, z0),
                self.overhang_noise(x0 + 4.0, y, z0),
                self.overhang_noise(x0, y, z0 + 4.0),
                self.overhang_noise(x0 + 4.0, y, z0 + 4.0),
            ]
        };
        let reach = (col.overhang_strength * 19.0).ceil() as i32;
        let highest = (col.surface + reach.min(18)).min(WORLD_MAX_Y);
        let lowest = (col.surface - reach.min(15)).max(WORLD_MIN_Y);
        let mut y_grid = highest.div_euclid(4) * 4;
        let mut upper = plane(y_grid + 4);
        let mut lower = plane(y_grid);
        for y in (lowest..=highest).rev() {
            if y < y_grid {
                y_grid -= 4;
                upper = lower;
                lower = plane(y_grid);
            }
            if y < col.surface - 14 {
                return y;
            }
            let ov = trilerp(
                lower[0], lower[1], upper[0], upper[1],
                lower[2], lower[3], upper[2], upper[3],
                tx, (y - y_grid) as f64 * 0.25, tz,
            );
            if (col.surface - y) as f64 + col.overhang_strength * ov >= 0.0 {
                return y;
            }
        }
        lowest
    }

    /// Cached 34x34 column height & biome grid with 11x11 coarse world-locked bilinear climate interpolation.
    pub fn column_chunk(&self, sx: i32, sz: i32) -> Arc<ColumnChunkData> {
        {
            let map = self.col_cache.read();
            if let Some(c) = map.get(&(sx, sz)) {
                return Arc::clone(c);
            }
        }

        const PAD: usize = SECTION_SIZE + 2; // 34 (-1..=32)
        const CG: usize = 11; // world-locked step-4 grid from ox-4 to ox+36 inclusive
        let ox = sx * SECTION_SIZE_I32;
        let oz = sz * SECTION_SIZE_I32;
        let base_wx = ox - 4;
        let base_wz = oz - 4;

        let mut coarse = Vec::with_capacity(CG * CG);
        let pools = self.pools_in(ox - 1, oz - 1, ox + SECTION_SIZE_I32, oz + SECTION_SIZE_I32);

        for gz in 0..CG {
            let wz = base_wz + (gz as i32) * 4;
            for gx in 0..CG {
                let wx = base_wx + (gx as i32) * 4;
                coarse.push(self.sample_column(wx, wz));
            }
        }

        let mut cols = Vec::with_capacity(PAD * PAD);
        let mut max_surf = SEA_LEVEL;
        let mut min_surf = WORLD_MAX_Y;

        for pz in 0..PAD {
            let wz = oz + pz as i32 - 1;
            let dz = (wz - base_wz) as usize;
            let gz = (dz >> 2).min(CG - 2);
            let tz = (dz & 3) as f64 * 0.25;

            for px in 0..PAD {
                let wx = ox + px as i32 - 1;
                let dx = (wx - base_wx) as usize;
                let gx = (dx >> 2).min(CG - 2);
                let tx = (dx & 3) as f64 * 0.25;

                let i00 = gz * CG + gx;
                let i10 = i00 + 1;
                let i01 = i00 + CG;
                let i11 = i01 + 1;

                let mut col = interpolate_column(coarse[i00], coarse[i10], coarse[i01], coarse[i11], tx, tz);
                self.apply_pools(&mut col, wx, wz, &pools);
                max_surf = max_surf.max(col.water_level + col.ice.ceil() as i32);
                max_surf = max_surf.max(col.surface + (col.overhang_strength * 19.0).ceil() as i32);
                min_surf = min_surf.min(col.surface);
                cols.push(col);
            }
        }

        let data = Arc::new(ColumnChunkData {
            cols,
            skyline_top: if self.dimension == DimensionId::Overworld { crate::world::structures::skyline_top(self, ox, oz) } else { 0 },
            max_surf,
            min_surf,
        });
        let mut map = self.col_cache.write();
        if map.len() > 1024 {
            map.clear();
        }
        Arc::clone(map.entry((sx, sz)).or_insert(data))
    }

    /// Fast cached vertical band estimate for outer-ring streaming pruning.
    pub fn estimate_column_y_range(&self, sx: i32, sz: i32) -> (i32, i32) {
        match self.dimension {
            DimensionId::Overworld => {
                let col_data = self.column_chunk(sx, sz);
                (
                    (col_data.min_surf - 64).min(0).clamp(WORLD_MIN_Y, WORLD_MAX_Y),
                    (col_data.max_surf.max(SEA_LEVEL) + 36).max(col_data.skyline_top).clamp(WORLD_MIN_Y, WORLD_MAX_Y),
                )
            }
            DimensionId::EmberDepths => (0, 160),
            DimensionId::AetherIsles => (40, 188),
        }
    }

    pub(crate) fn cached_column_y_range(&self, sx: i32, sz: i32) -> Option<(i32, i32)> {
        match self.dimension {
            DimensionId::Overworld => self.col_cache.read().get(&(sx, sz)).map(|col| (
                (col.min_surf - 64).min(0).max(WORLD_MIN_Y),
                (col.max_surf + 36).max(col.skyline_top).min(WORLD_MAX_Y),
            )),
            DimensionId::EmberDepths => Some((0, 160)),
            DimensionId::AetherIsles => Some((40, 188)),
        }
    }

    pub fn generate_section(&self, coord: SectionCoord) -> Arc<Section> {
        self.generate_section_with_clearance(coord, |_, _, _| false)
    }

    pub(crate) fn generate_section_with_clearance(
        &self, coord: SectionCoord, reserved: impl Fn(i32, i32, i32) -> bool,
    ) -> Arc<Section> {
        match self.dimension {
            DimensionId::Overworld => self.generate_overworld_section(coord, &reserved),
            DimensionId::EmberDepths => self.generate_ember_section(coord),
            DimensionId::AetherIsles => self.generate_aether_section(coord, &reserved),
        }
    }

    fn generate_overworld_section(&self, coord: SectionCoord, reserved: &impl Fn(i32, i32, i32) -> bool) -> Arc<Section> {
        let mut out = Section::new(coord);
        out.state = SectionState::Generating;
        let ox = coord.x * SECTION_SIZE_I32;
        let oy = coord.y * SECTION_SIZE_I32;
        let oz = coord.z * SECTION_SIZE_I32;

        let col_data = self.column_chunk(coord.x, coord.z);
        let cave = self.cave_cell(ox, oz);
        let reserved = &|x, y, z| reserved(x, y, z)
            || self.cave_cell(x, z).is_some_and(|c| c.clears_tree(x, z));
        if oy > col_data.max_surf + 48 {
            populate_section_features(self, &mut out, ox, oy, oz, reserved);
            out.state = SectionState::CpuReady;
            out.revision = 1;
            return Arc::new(out);
        }

        // Noisium/C2ME-style 9x9x9 world-locked coarse 3D noise grid (step=4, 0..=32 inclusive)
        const G: usize = 9;
        let mut cave_grid = [0.0_f64; G * G * G];
        let mut cavern_grid = [0.0_f64; G * G * G];
        let mut overhang_grid = [0.0_f64; G * G * G];
        let mut patch_grid = [0.0_f64; G * G * G];

        let grand = self.preset.grand();
        let need_underground = oy <= col_data.max_surf - 5;
        let has_overhangs = col_data.cols.iter().any(|c| c.overhang_strength > 0.06)
            && oy <= col_data.max_surf + 18
            && oy + SECTION_SIZE_I32 >= col_data.min_surf - 14;

        if need_underground || has_overhangs {
            for gy in 0..G {
                let wy = oy + (gy as i32) * 4;
                let wyf = wy as f64;
                for gz in 0..G {
                    let wz = oz + (gz as i32) * 4;
                    let wzf = wz as f64;
                    for gx in 0..G {
                        let wx = ox + (gx as i32) * 4;
                        let wxf = wx as f64;
                        let gi = gx + G * (gz + G * gy);

                        if need_underground {
                            let cheese = self.noise3(wxf / 70.0, wyf / 50.0, wzf / 70.0, 151)
                                + self.noise3(wxf / 30.0, wyf / 27.0, wzf / 30.0, 157) * 0.31;
                            let ta = self.noise3(wxf / 43.0, wyf / 31.0, wzf / 43.0, 181);
                            let tb = self.noise3(
                                wxf / 71.0 + 13.0,
                                wyf / 38.0,
                                wzf / 39.0 - 5.0,
                                191,
                            );
                            let tunnel_bonus =
                                (0.095 - (ta * ta + tb * tb).sqrt()).max(0.0) * 6.5;
                            cave_grid[gi] = cheese.max(0.45 + tunnel_bonus);
                            cavern_grid[gi] = self.noise3(wxf / 116.0, wyf / 64.0, wzf / 116.0, 199);
                            patch_grid[gi] = self.noise3(wxf / 34.0, wyf / 28.0, wzf / 34.0, 241);
                        }
                        if has_overhangs {
                            overhang_grid[gi] = self.overhang_noise(wxf, wyf, wzf);
                        }
                    }
                }
            }
        }

        const PAD: usize = SECTION_SIZE + 2;
        for z in 0..SECTION_SIZE {
            let cz = z >> 2;
            let tz = (z & 3) as f64 * 0.25;
            for x in 0..SECTION_SIZE {
                let cx = x >> 2;
                let tx = (x & 3) as f64 * 0.25;

                let col = col_data.get(x + 1, z + 1);
                let surface = col.surface;
                let biome = col.biome;
                let cold_water =
                    (biome == Biome::SnowyPeaks || biome == Biome::AlpineTaiga) && !col.molten && (grand && biome == Biome::SnowyPeaks || surface <= SEA_LEVEL + 2);

                let hx0 = col_data.cols[(z + 1) * PAD + x].surface;
                let hx1 = col_data.cols[(z + 1) * PAD + (x + 2)].surface;
                let hz0 = col_data.cols[z * PAD + (x + 1)].surface;
                let hz1 = col_data.cols[(z + 2) * PAD + (x + 1)].surface;
                let slope = ((hx1 - hx0).abs().max((hz1 - hz0).abs())) as f64 * 0.5;

                let top_reach = surface + (col.overhang_strength * 19.0).ceil() as i32;
                let berg = if col.ice >= 1.0 { col.ice.round() as i32 } else { 0 };
                if oy > top_reach.max(col.water_level + berg) {
                    continue;
                }

                let wx = ox + x as i32;
                let wz = oz + z as i32;
                let above_y = oy + SECTION_SIZE_I32;
                let mut above_solid = above_y <= surface;
                if has_overhangs && col.overhang_strength > 0.06
                    && (surface - 14..=surface + 18).contains(&above_y)
                {
                    let i = cx + G * (cz + G * (G - 1));
                    let ov = lerp(
                        lerp(overhang_grid[i], overhang_grid[i + 1], tx),
                        lerp(overhang_grid[i + G], overhang_grid[i + G + 1], tx),
                        tz,
                    );
                    above_solid = (surface - above_y) as f64 + col.overhang_strength * ov >= 0.0;
                }

                for y in (0..SECTION_SIZE).rev() {
                    let wy = oy + y as i32;
                    let cy = y >> 2;
                    let ty = (y & 3) as f64 * 0.25;

                    let gi000 = cx + G * (cz + G * cy);
                    let gi100 = gi000 + 1;
                    let gi010 = gi000 + G * G;
                    let gi110 = gi010 + 1;
                    let gi001 = gi000 + G;
                    let gi101 = gi001 + 1;
                    let gi011 = gi001 + G * G;
                    let gi111 = gi011 + 1;

                    let is_solid = if wy <= WORLD_MIN_Y {
                        true
                    } else if has_overhangs
                        && col.overhang_strength > 0.06
                        && wy >= surface - 14
                        && wy <= surface + 18
                    {
                        let ov = trilerp(
                            overhang_grid[gi000],
                            overhang_grid[gi100],
                            overhang_grid[gi010],
                            overhang_grid[gi110],
                            overhang_grid[gi001],
                            overhang_grid[gi101],
                            overhang_grid[gi011],
                            overhang_grid[gi111],
                            tx,
                            ty,
                            tz,
                        );
                        (surface as f64 - wy as f64) + col.overhang_strength * ov >= 0.0
                    } else {
                        wy <= surface
                    };

                    let block = if wy <= WORLD_MIN_Y {
                        block_id::BEDROCK
                    } else if is_solid {
                        let depth_blocks = (surface - wy).max(0) as f64;
                        let surface_seal = smoothstep(6.0, 20.0, depth_blocks);
                        let world_bottom_fade = smoothstep(
                            (WORLD_MIN_Y + 4) as f64,
                            (WORLD_MIN_Y + 17) as f64,
                            wy as f64,
                        );
                        let high_fade = 1.0 - smoothstep(150.0, 196.0, wy as f64);
                        let cave_strength = surface_seal * world_bottom_fade * high_fade;

                        let mut cheese = 0.0;
                        let mut cave = false;
                        if need_underground && cave_strength > 0.02 && wy < col.cave_ceiling {
                            cheese = trilerp(
                                cave_grid[gi000],
                                cave_grid[gi100],
                                cave_grid[gi010],
                                cave_grid[gi110],
                                cave_grid[gi001],
                                cave_grid[gi101],
                                cave_grid[gi011],
                                cave_grid[gi111],
                                tx,
                                ty,
                                tz,
                            );
                            let cavern = trilerp(
                                cavern_grid[gi000],
                                cavern_grid[gi100],
                                cavern_grid[gi010],
                                cavern_grid[gi110],
                                cavern_grid[gi001],
                                cavern_grid[gi101],
                                cavern_grid[gi011],
                                cavern_grid[gi111],
                                tx,
                                ty,
                                tz,
                            );
                            cave = cheese > lerp(0.71, 0.565, cave_strength)
                                || (wy < 52 && cavern > lerp(0.59, 0.455, cave_strength));
                        }

                        if !cave {
                            let near_top = !above_solid;
                            let near_surface = near_top || wy >= surface - 3;
                            let steep = slope >= 1.65;

                            if grand && (near_surface || (steep && wy >= surface - 3 - (slope * 2.0) as i32)) {
                                self.ground_block(&col, slope, near_top, wx, wy, wz)
                            } else if near_surface && (steep || wy > surface + 1) {
                                pick_strata_block(self, biome, wx, wy, wz)
                            } else if near_top {
                                if biome == Biome::SnowyPeaks || wy > 158 {
                                    block_id::SNOW
                                } else if biome == Biome::Badlands {
                                    pick_terracotta_band(self, wx, wy, wz)
                                } else if biome == Biome::Desert {
                                    if wy <= SEA_LEVEL + 2 && col.river_distance < 0.08 {
                                        block_id::GRASS
                                    } else {
                                        block_id::SAND
                                    }
                                } else if biome == Biome::Beach || biome == Biome::TropicalLagoon {
                                    block_id::SAND
                                } else if biome == Biome::Ocean && surface < SEA_LEVEL - 6 {
                                    if col.river_distance < 0.03 {
                                        block_id::CLAY
                                    } else {
                                        block_id::GRAVEL
                                    }
                                } else if biome == Biome::Savanna {
                                    block_id::SAVANNA_GRASS
                                } else if biome == Biome::VolcanicCoast {
                                    if ((wx * 7 + wz * 11).rem_euclid(19)) > 11 {
                                        block_id::MOSS_BLOCK
                                    } else {
                                        block_id::BASALT
                                    }
                                } else if biome == Biome::Swamp {
                                    let p = ((wx * 5 + wz * 13).rem_euclid(17)) as i32;
                                    if p > 11 {
                                        block_id::MOSS_BLOCK
                                    } else if p < 5 {
                                        block_id::MUD
                                    } else {
                                        block_id::GRASS
                                    }
                                } else if biome == Biome::AlpineTaiga && wy > 134 {
                                    block_id::SNOW
                                } else if wy <= SEA_LEVEL && col.river_distance < 0.04 {
                                    block_id::SAND
                                } else {
                                    block_id::GRASS
                                }
                            } else if wy > surface - 4 {
                                if biome == Biome::SnowyPeaks || wy > 156 {
                                    if wy >= surface - 2 {
                                        block_id::SNOW
                                    } else {
                                        block_id::STONE
                                    }
                                } else if biome == Biome::Badlands {
                                    pick_terracotta_band(self, wx, wy, wz)
                                } else if biome == Biome::Desert {
                                    if wy > surface - 3 {
                                        block_id::SAND
                                    } else {
                                        block_id::SANDSTONE
                                    }
                                } else if biome == Biome::Beach || biome == Biome::TropicalLagoon {
                                    block_id::SAND
                                } else if biome == Biome::Ocean && surface < SEA_LEVEL - 5 {
                                    if wy > surface - 2 {
                                        block_id::GRAVEL
                                    } else {
                                        block_id::CLAY
                                    }
                                } else if biome == Biome::VolcanicCoast {
                                    block_id::BASALT
                                } else if biome == Biome::Swamp {
                                    block_id::MUD
                                } else {
                                    block_id::DIRT
                                }
                            } else {
                                // Fast hash-guided mineral scatter + trilinear stone strata
                                let stone_patch = if need_underground {
                                    trilerp(
                                        patch_grid[gi000],
                                        patch_grid[gi100],
                                        patch_grid[gi010],
                                        patch_grid[gi110],
                                        patch_grid[gi001],
                                        patch_grid[gi101],
                                        patch_grid[gi011],
                                        patch_grid[gi111],
                                        tx,
                                        ty,
                                        tz,
                                    )
                                } else {
                                    0.0
                                };
                                let oh = unit(
                                    self.seed
                                        ^ (wx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
                                        ^ (wy as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f)
                                        ^ (wz as u32 as u64).wrapping_mul(0x165667b19e3779f9),
                                );
                                if wy < -12 && oh > 0.994 {
                                    block_id::DIAMOND_ORE
                                } else if wy < 36 && oh > 0.986 {
                                    block_id::GOLD_ORE
                                } else if wy > 5 && wy < 126 && oh > 0.972 {
                                    block_id::COPPER_ORE
                                } else if wy < 104 && oh > 0.955 {
                                    block_id::IRON_ORE
                                } else if wy < 168 && oh > 0.935 {
                                    block_id::COAL_ORE
                                } else if wy < -42 && oh > 0.997 {
                                    block_id::GLOW_CRYSTAL
                                } else if wy < -10 {
                                    block_id::DEEPSLATE
                                } else if biome == Biome::VolcanicCoast && wy > 30 {
                                    block_id::BASALT
                                } else if wy > 52 && (if grand { col.red_rock > 0.5 } else { biome == Biome::Badlands }) {
                                    pick_terracotta_band(self, wx, wy, wz)
                                } else if stone_patch > 0.48 {
                                    block_id::GRANITE
                                } else if stone_patch < -0.50 {
                                    block_id::PALE_ROCK
                                } else if grand && stone_patch > 0.36 {
                                    block_id::SLATE
                                } else {
                                    block_id::STONE
                                }
                            }
                        } else if wy <= -46 {
                            block_id::LAVA
                        } else if wy <= 22 && (wy + wx / 32) % 3 != 0 {
                            block_id::WATER
                        } else if wy <= SEA_LEVEL
                            && (biome == Biome::Ocean
                                || biome == Biome::Beach
                                || biome == Biome::TropicalLagoon)
                        {
                            block_id::WATER
                        } else if wy == -45 && cheese > 0.78 {
                            block_id::GLOW_CRYSTAL
                        } else {
                            block_id::AIR
                        }
                    } else if berg > 0 && wy <= SEA_LEVEL + berg && wy >= SEA_LEVEL - berg * 2 {
                        if wy == SEA_LEVEL + berg { block_id::SNOW } else { block_id::GLACIER_ICE }
                    } else if wy <= col.water_level {
                        if col.molten && wy > SEA_LEVEL {
                            block_id::LAVA
                        } else if cold_water && wy == col.water_level {
                            block_id::ICE
                        } else {
                            block_id::WATER
                        }
                    } else {
                        block_id::AIR
                    };

                    out.blocks[block_index(x, y, z)] = block;
                    above_solid = is_solid;
                }
            }
        }

        populate_section_features(self, &mut out, ox, oy, oz, reserved);
        populate_section_flora(self, &mut out, coord, false);
        if let Some(site) = cave {
            site.carve(&mut out, &col_data);
        }

        out.state = SectionState::CpuReady;
        out.revision = 1;
        Arc::new(out)
    }

    fn generate_ember_section(&self, coord: SectionCoord) -> Arc<Section> {
        let mut out = Section::new(coord);
        out.state = SectionState::Generating;
        let ox = coord.x * SECTION_SIZE_I32;
        let oy = coord.y * SECTION_SIZE_I32;
        let oz = coord.z * SECTION_SIZE_I32;

        if oy > 165 || oy + SECTION_SIZE_I32 < -4 {
            out.state = SectionState::CpuReady;
            out.revision = 1;
            return Arc::new(out);
        }

        const G: usize = 9;
        let mut density = [0.0_f64; G * G * G];
        for gz in 0..G {
            let wz = (oz + (gz as i32) * 4) as f64;
            for gx in 0..G {
                let wx = (ox + (gx as i32) * 4) as f64;
                let floor_n = self.fbm2(wx / 90.0, wz / 90.0, 733, 3) * 14.0;
                let ceil_n = self.fbm2(wx / 96.0, wz / 96.0, 739, 3) * 16.0;
                let pillar_n = self.fbm2(wx / 38.0, wz / 38.0, 751, 2);
                for gy in 0..G {
                    let wy = (oy + (gy as i32) * 4) as f64;
                    let cave3 = self.noise3(wx / 28.0, wy / 24.0, wz / 28.0, 761) * 10.0;

                    let floor_d = (46.0 + floor_n) - wy;
                    let ceil_d = wy - (122.0 + ceil_n);
                    let pillar_d = (pillar_n - 0.56) * 28.0;
                    let d = floor_d.max(ceil_d).max(pillar_d) + cave3 * 0.45;
                    density[gx + G * (gz + G * gy)] = d;
                }
            }
        }

        for y in 0..SECTION_SIZE {
            let wy = oy + y as i32;
            let cy = y >> 2;
            let ty = (y & 3) as f64 * 0.25;
            for z in 0..SECTION_SIZE {
                let wz = oz + z as i32;
                let cz = z >> 2;
                let tz = (z & 3) as f64 * 0.25;
                for x in 0..SECTION_SIZE {
                    let wx = ox + x as i32;
                    let cx = x >> 2;
                    let tx = (x & 3) as f64 * 0.25;

                    let block = if wy <= 2 || wy >= 158 {
                        block_id::BEDROCK
                    } else {
                        let gi = cx + G * (cz + G * cy);
                        let d = trilerp(
                            density[gi],
                            density[gi + 1],
                            density[gi + G * G],
                            density[gi + G * G + 1],
                            density[gi + G],
                            density[gi + G + 1],
                            density[gi + G + G * G],
                            density[gi + G + G * G + 1],
                            tx,
                            ty,
                            tz,
                        );
                        if d >= 0.0 {
                            let h = unit(
                                self.seed
                                    ^ (wx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
                                    ^ (wy as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f)
                                    ^ (wz as u32 as u64).wrapping_mul(0x165667b19e3779f9),
                            );
                            if (39..=44).contains(&wy) && h > 0.78 {
                                block_id::OBSIDIAN
                            } else if wy == 41 && h > 0.64 {
                                block_id::MAGMA
                            } else if wy > 112 && d < 1.8 && h > 0.968 {
                                block_id::GLOW_CRYSTAL
                            } else if wy > 115 && d < 2.2 && h > 0.990 {
                                block_id::AMBER_LANTERN
                            } else if h > 0.65 {
                                block_id::BASALT
                            } else {
                                block_id::DEEPSLATE
                            }
                        } else if wy <= 40 {
                            block_id::LAVA
                        } else {
                            block_id::AIR
                        }
                    };
                    out.blocks[block_index(x, y, z)] = block;
                }
            }
        }

        out.state = SectionState::CpuReady;
        out.revision = 1;
        Arc::new(out)
    }

    fn aether_column_shape(&self, x: f64, z: f64) -> (f64, f64, f64) {
        let island = self.fbm2(x / 170.0, z / 170.0, 911, 3);
        let core = ((island - 0.04) * 3.2).clamp(-1.0, 1.0);
        let top = 108.0 + self.fbm2(x / 90.0, z / 90.0, 919, 3) * 14.0;
        (core, top, top - 6.0 - core.max(0.0) * 34.0)
    }

    fn aether_density(&self, x: f64, y: f64, z: f64, shape: (f64, f64, f64)) -> f64 {
        let (core, top, bottom) = shape;
        if core <= 0.0 {
            -20.0 + core * 30.0
        } else if y > top {
            top - y
        } else if y < bottom {
            y - bottom + self.noise3(x / 34.0, y / 22.0, z / 34.0, 929) * 7.0 * 0.4
        } else {
            12.0 * core - ((y - (top + bottom) * 0.5).abs() * 0.15)
        }
    }

    /// Highest solid voxel in the same interpolated island field used by the section generator.
    pub(crate) fn aether_surface(&self, x: i32, z: i32) -> Option<i32> {
        let x0 = (x.div_euclid(4) * 4) as f64;
        let z0 = (z.div_euclid(4) * 4) as f64;
        let tx = x.rem_euclid(4) as f64 * 0.25;
        let tz = z.rem_euclid(4) as f64 * 0.25;
        let corners = [(x0, z0), (x0 + 4.0, z0), (x0, z0 + 4.0), (x0 + 4.0, z0 + 4.0)]
            .map(|(x, z)| (x, z, self.aether_column_shape(x, z)));
        if corners.iter().all(|&(_, _, (core, _, _))| core <= 0.0) {
            return None;
        }
        let density_plane = |y: i32| {
            corners.map(|(x, z, shape)| self.aether_density(x, y as f64, z, shape))
        };
        let mut upper = density_plane(128);
        for y in (56..128).step_by(4).rev() {
            let lower = density_plane(y);
            if lerp(lerp(lower[0], lower[1], tx), lerp(lower[2], lower[3], tx), tz) >= 0.0 {
                return (0..4).rev().map(|dy| y + dy).find(|wy| {
                    trilerp(
                        lower[0], lower[1], upper[0], upper[1],
                        lower[2], lower[3], upper[2], upper[3],
                        tx, (*wy - y) as f64 * 0.25, tz,
                    ) >= 0.0
                });
            }
            upper = lower;
        }
        None
    }

    fn generate_aether_section(&self, coord: SectionCoord, reserved: &impl Fn(i32, i32, i32) -> bool) -> Arc<Section> {
        let mut out = Section::new(coord);
        out.state = SectionState::Generating;
        let ox = coord.x * SECTION_SIZE_I32;
        let oy = coord.y * SECTION_SIZE_I32;
        let oz = coord.z * SECTION_SIZE_I32;

        if oy > 184 || oy + SECTION_SIZE_I32 < 46 {
            out.state = SectionState::CpuReady;
            out.revision = 1;
            return Arc::new(out);
        }

        const G: usize = 9;
        let mut density = [0.0_f64; G * G * G];
        for gz in 0..G {
            let wz = (oz + (gz as i32) * 4) as f64;
            for gx in 0..G {
                let wx = (ox + (gx as i32) * 4) as f64;
                let shape = self.aether_column_shape(wx, wz);
                for gy in 0..G {
                    let wy = (oy + (gy as i32) * 4) as f64;
                    density[gx + G * (gz + G * gy)] = self.aether_density(wx, wy, wz, shape);
                }
            }
        }

        for z in 0..SECTION_SIZE {
            let cz = z >> 2;
            let tz = (z & 3) as f64 * 0.25;
            for x in 0..SECTION_SIZE {
                let cx = x >> 2;
                let tx = (x & 3) as f64 * 0.25;
                let wx = ox + x as i32;
                let wz = oz + z as i32;

                let above = cx + G * (cz + G * (G - 1));
                let mut above_solid = (56..=172).contains(&(oy + SECTION_SIZE_I32)) && lerp(
                    lerp(density[above], density[above + 1], tx),
                    lerp(density[above + G], density[above + G + 1], tx),
                    tz,
                ) >= 0.0;
                for y in (0..SECTION_SIZE).rev() {
                    let wy = oy + y as i32;
                    let cy = y >> 2;
                    let ty = (y & 3) as f64 * 0.25;
                    let gi = cx + G * (cz + G * cy);
                    let d = trilerp(
                        density[gi],
                        density[gi + 1],
                        density[gi + G * G],
                        density[gi + G * G + 1],
                        density[gi + G],
                        density[gi + G + 1],
                        density[gi + G + G * G],
                        density[gi + G + G * G + 1],
                        tx,
                        ty,
                        tz,
                    );
                    let is_solid = d >= 0.0 && (56..=172).contains(&wy);
                    let block = if is_solid {
                        if !above_solid {
                            let edge_h = unit(
                                self.seed
                                    ^ (wx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
                                    ^ (wz as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f),
                            );
                            if d < 1.2 && edge_h > 0.55 {
                                block_id::DREAM_SAND
                            } else if edge_h > 0.72 {
                                block_id::MOSS_BLOCK
                            } else {
                                block_id::GRASS
                            }
                        } else if d < 2.8 {
                            block_id::CLOUDSTONE
                        } else {
                            block_id::PALE_ROCK
                        }
                    } else {
                        block_id::AIR
                    };
                    out.blocks[block_index(x, y, z)] = block;
                    above_solid = is_solid;
                }
            }
        }

        populate_aether_features(self, &mut out, ox, oy, oz, reserved);
        populate_section_flora(self, &mut out, coord, true);

        out.state = SectionState::CpuReady;
        out.revision = 1;
        Arc::new(out)
    }
}

#[inline]
pub(crate) fn pick_terracotta_band(gen: &TerrainGenerator, wx: i32, wy: i32, wz: i32) -> BlockId {
    let shift = gen.noise2(wx as f64 / 48.0, wz as f64 / 48.0, 509) * 3.0;
    let band = ((wy as f64 + shift).round() as i32).rem_euclid(11);
    match band {
        0..=2 => block_id::TERRACOTTA_RED,
        3..=5 => block_id::TERRACOTTA_OCHRE,
        6 | 7 => block_id::TERRACOTTA_CREAM,
        8 | 9 => block_id::TERRACOTTA_OCHRE,
        _ => block_id::SANDSTONE,
    }
}

#[inline]
fn pick_strata_block(gen: &TerrainGenerator, biome: Biome, wx: i32, wy: i32, wz: i32) -> BlockId {
    match biome {
        Biome::Badlands => pick_terracotta_band(gen, wx, wy, wz),
        Biome::VolcanicCoast => block_id::BASALT,
        Biome::Desert => block_id::SANDSTONE,
        Biome::SnowyPeaks => {
            if wy > 142 && ((wy + wx / 6) % 7 == 0) {
                block_id::PALE_ROCK
            } else {
                block_id::STONE
            }
        }
        _ => {
            let band = ((wy + (wx / 10) + (wz / 12)).rem_euclid(9)) as i32;
            if band < 3 {
                block_id::PALE_ROCK
            } else if band == 4 {
                block_id::GRANITE
            } else {
                block_id::STONE
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScenicSpawn {
    pub position: DVec3,
    pub yaw: f64,
    pub pitch: f64,
}

/// Searches outward for an elevated lush Earth overlook with water, diverse trees,
/// and scenic hills/mountains in the view frustum.
pub fn find_scenic_spawn(seed: u64, preset: TerrainPreset) -> ScenicSpawn {
    let gen = TerrainGenerator::new(seed, preset);
    let mut best_score = f64::NEG_INFINITY;
    let mut best = ScenicSpawn {
        position: DVec3::new(0.0, 96.0, 0.0),
        yaw: 0.45,
        pitch: -0.14,
    };

    for gz in (-480..=480).step_by(24) {
        for gx in (-480..=480).step_by(24) {
            let col = gen.sample_column(gx, gz);
            if col.surface < SEA_LEVEL + 6 || col.surface > SEA_LEVEL + 42 {
                continue;
            }
            if matches!(col.biome, Biome::Ocean | Biome::Swamp | Biome::VolcanicCoast) || gen.pool_near(gx, gz, 24) {
                continue;
            }
            let h_max = gen
                .surface_height(gx + 4, gz)
                .max(gen.surface_height(gx - 4, gz))
                .max(gen.surface_height(gx, gz + 4))
                .max(gen.surface_height(gx, gz - 4));
            let h_min = gen
                .surface_height(gx + 4, gz)
                .min(gen.surface_height(gx - 4, gz))
                .min(gen.surface_height(gx, gz + 4))
                .min(gen.surface_height(gx, gz - 4));
            if h_max - h_min > 6 {
                continue;
            }

            let mut water_count = 0;
            let mut tree_biomes = 0;
            let mut high_count = 0;
            let mut distinct_biomes = [false; Biome::COUNT];
            let mut best_dir = (1.0_f64, 0.3_f64);
            let mut water_score_dir = 0.0_f64;

            for dz in (-96..=96).step_by(24) {
                for dx in (-96..=96).step_by(24) {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nb = gen.sample_column(gx + dx, gz + dz);
                    distinct_biomes[nb.biome as usize] = true;
                    if nb.surface <= SEA_LEVEL {
                        water_count += 1;
                        let dist = ((dx * dx + dz * dz) as f64).sqrt();
                        let dir_score = 1.0 / (1.0 + dist * 0.015);
                        if dir_score > water_score_dir {
                            water_score_dir = dir_score;
                            best_dir = (dx as f64, dz as f64);
                        }
                    }
                    if matches!(
                        nb.biome,
                        Biome::OakBirchForest
                            | Biome::CherryHills
                            | Biome::AutumnGrove
                            | Biome::AlpineTaiga
                    ) {
                        tree_biomes += 1;
                    }
                    if nb.surface > col.surface + 12 {
                        high_count += 1;
                    }
                }
            }

            let yaw = best_dir.1.atan2(best_dir.0);
            let (fx, fz) = (yaw.cos(), yaw.sin());
            let mut blocked_vista = false;
            for step_m in [20.0_f64, 36.0, 52.0] {
                let vx = gx + (fx * step_m).round() as i32;
                let vz = gz + (fz * step_m).round() as i32;
                if gen.surface_height(vx, vz) > col.surface + 8 {
                    blocked_vista = true;
                    break;
                }
            }
            if blocked_vista {
                continue;
            }

            let biome_diversity = distinct_biomes.iter().filter(|&&b| b).count();
            let mut score = 0.0;
            match col.biome {
                Biome::CherryHills | Biome::AutumnGrove => score += 32.0,
                Biome::Meadow | Biome::OakBirchForest => score += 26.0,
                _ => {}
            }
            if (3..=18).contains(&water_count) {
                score += 24.0 + (water_count as f64) * 1.8;
            } else if water_count > 18 {
                score -= (water_count - 18) as f64 * 1.6;
            }
            score += (tree_biomes.min(20) as f64) * 2.2;
            score += (high_count.min(14) as f64) * 2.0;
            score += (biome_diversity as f64) * 6.0;
            score += ((col.surface - SEA_LEVEL) as f64).min(24.0) * 0.55;
            score -= ((gx * gx + gz * gz) as f64).sqrt() * 0.015;

            if score > best_score {
                best_score = score;
                best = ScenicSpawn {
                    position: DVec3::new(
                        gx as f64 + 0.5,
                        col.surface as f64 + 14.0,
                        gz as f64 + 0.5,
                    ),
                    yaw,
                    pitch: -0.14,
                };
            }
        }
    }

    best
}

/// Like [`find_dimension_spawn`], but a City world starts on the metropolis plaza.
pub fn find_world_spawn(seed: u64, preset: TerrainPreset, dim: DimensionId, cities: CityRule) -> ScenicSpawn {
    if dim == DimensionId::Overworld && cities == CityRule::Metropolis {
        let ([x, y, z], yaw, pitch) = crate::world::metro::spawn();
        return ScenicSpawn { position: DVec3::new(x, y, z), yaw, pitch };
    }
    find_dimension_spawn(seed, preset, dim)
}

pub fn find_dimension_spawn(
    seed: u64,
    preset: TerrainPreset,
    dim: DimensionId,
) -> ScenicSpawn {
    match dim {
        DimensionId::Overworld => find_scenic_spawn(seed, preset),
        DimensionId::EmberDepths => {
            let gen = TerrainGenerator::new_with_dimension(seed, preset, dim);
            for gz in (-240..=240).step_by(24) {
                for gx in (-240..=240).step_by(24) {
                    let floor_n = gen.fbm2(gx as f64 / 90.0, gz as f64 / 90.0, 733, 3) * 14.0;
                    let fy = (46.0 + floor_n).round() as i32;
                    let pillar_n = gen.fbm2(gx as f64 / 38.0, gz as f64 / 38.0, 751, 2);
                    if fy >= 46 && fy <= 58 && pillar_n < 0.25 {
                        return ScenicSpawn {
                            position: DVec3::new(gx as f64 + 0.5, fy as f64 + 5.0, gz as f64 + 0.5),
                            yaw: 0.45,
                            pitch: -0.08,
                        };
                    }
                }
            }
            ScenicSpawn {
                position: DVec3::new(0.5, 58.0, 0.5),
                yaw: 0.45,
                pitch: -0.08,
            }
        }
        DimensionId::AetherIsles => {
            let gen = TerrainGenerator::new_with_dimension(seed, preset, dim);
            for gz in (-320..=320).step_by(24) {
                for gx in (-320..=320).step_by(24) {
                    if gen.fbm2(gx as f64 / 170.0, gz as f64 / 170.0, 911, 3) > 0.30 {
                        let Some(ty) = gen.aether_surface(gx, gz) else { continue };
                        return ScenicSpawn {
                            position: DVec3::new(gx as f64 + 0.5, ty as f64 + 8.0, gz as f64 + 0.5),
                            yaw: 0.35,
                            pitch: -0.14,
                        };
                    }
                }
            }
            ScenicSpawn {
                position: DVec3::new(0.5, 118.0, 0.5),
                yaw: 0.35,
                pitch: -0.14,
            }
        }
    }
}

/// Spirals outward to locate the closest matching Overworld biome center for `/locate biome`.
pub fn locate_nearest_biome(
    gen: &TerrainGenerator,
    origin: crate::world::types::IVec3,
    target: Biome,
) -> Option<crate::world::types::IVec3> {
    let step = 32_i32;
    let max_rings = 75_i32; // up to 2400 blocks
    let x0 = origin.x.div_euclid(4) * 4;
    let z0 = origin.z.div_euclid(4) * 4;
    for r in 0..=max_rings {
        for dz in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dz.abs() != r {
                    continue;
                }
                let wx = x0 + dx * step;
                let wz = z0 + dz * step;
                let col = gen.generated_column(wx, wz);
                if col.biome == target {
                    return Some(crate::world::types::IVec3::new(
                        wx,
                        gen.overworld_surface(wx, wz, col).max(col.water_level + 1),
                        wz,
                    ));
                }
            }
        }
    }
    None
}
