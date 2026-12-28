//! Landforms of worlds created with the grand terrain editions: eroded ranges, river gorges,
//! mesas, dunes, sea cliffs, stone towers, volcanoes, highland lakes and icebergs.
//! Worlds saved before these editions keep the classic height field in `terrain`.

use crate::world::block::block_id;
use crate::world::terrain::{
    clamp01, hash64, lerp, pick_terracotta_band, smoothstep, unit, Biome, CityRule, ClimateSample, ColumnSample,
    TerrainGenerator,
};
use crate::world::dimension::DimensionId;
use crate::world::types::{floor_div, BlockId, IVec3, SEA_LEVEL, WORLD_MAX_Y, WORLD_MIN_Y};

const LAKE_CELL: i32 = 208;
const VOLCANO_CELL: i32 = 640;
const VOLCANO_RADIUS: f64 = 104.0;
const CRATER_RADIUS: f64 = 15.0;
/// Farthest a pool reshapes the land, in radii.
const POOL_REACH: f64 = 2.2;
const SEA: f64 = SEA_LEVEL as f64;

/// A still body of liquid standing above the sea, sealed by its own rim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    pub x: i32,
    pub z: i32,
    pub level: i32,
    pub radius: f64,
    pub depth: f64,
    pub molten: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Volcano {
    x: f64,
    z: f64,
    height: f64,
}

fn cell_hash(seed: u64, cx: i32, cz: i32, salt: u64) -> u64 {
    hash64(seed ^ salt ^ hash64(cx as u32 as u64) ^ (hash64(cz as u32 as u64) << 1))
}

/// Lower of two heights with a rounded join `k` blocks wide.
fn soft_min(a: f64, b: f64, k: f64) -> f64 {
    let h = clamp01(0.5 + 0.5 * (b - a) / k);
    lerp(b, a, h) - k * h * (1.0 - h)
}

impl TerrainGenerator {
    /// Gradient noise with its slope: (value, d/dx, d/dz), value within about -1..1.
    fn slope_noise(&self, x: f64, z: f64, salt: u64) -> (f64, f64, f64) {
        let (xf, zf) = (x.floor(), z.floor());
        let (xi, zi) = (xf as i32, zf as i32);
        let (u, v) = (x - xf, z - zf);
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let rise = |t: f64| 30.0 * t * t * (t * (t - 2.0) + 1.0);
        let corner = |dx: i32, dz: i32| {
            let (sin, cos) = ((cell_hash(self.seed(), xi + dx, zi + dz, salt) >> 48) as f64 * (std::f64::consts::TAU / 65536.0)).sin_cos();
            (cos, sin, cos * (u - f64::from(dx)) + sin * (v - f64::from(dz)))
        };
        let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1));
        let (fu, fv, du, dv) = (fade(u), fade(v), rise(u), rise(v));
        let mix = |a: f64, b: f64, c: f64, d: f64| lerp(lerp(a, b, fu), lerp(c, d, fu), fv);
        let k = a.2 - b.2 - c.2 + d.2;
        (
            mix(a.2, b.2, c.2, d.2) * 1.42,
            (mix(a.0, b.0, c.0, d.0) + du * (b.2 - a.2 + fv * k)) * 1.42,
            (mix(a.1, b.1, c.1, d.1) + dv * (c.2 - a.2 + fu * k)) * 1.42,
        )
    }

    /// Layered hills whose fine detail fades on steep ground, like slopes smoothed by rain.
    fn eroded(&self, mut x: f64, mut z: f64, octaves: u32, salt: u64) -> f64 {
        let (mut sum, mut amp, mut norm, mut dx, mut dz) = (0.0, 0.5, 0.0, 0.0, 0.0);
        for i in 0..octaves {
            let (n, nx, nz) = self.slope_noise(x, z, salt.wrapping_add(u64::from(i) * 7919));
            dx += nx * 0.62;
            dz += nz * 0.62;
            sum += amp * n / (1.0 + dx * dx + dz * dz);
            norm += amp;
            amp *= 0.5;
            (x, z) = (1.6 * x - 1.2 * z + 11.3, 1.2 * x + 1.6 * z - 4.7);
        }
        sum / norm
    }

    /// Branching mountain crests, 0 in the valleys to 1 on the highest ridges.
    fn crests(&self, mut x: f64, mut z: f64, octaves: u32, salt: u64) -> f64 {
        let (mut sum, mut amp, mut norm, mut weight) = (0.0, 0.5, 0.0, 1.0);
        for i in 0..octaves {
            let n = 1.0 - self.slope_noise(x, z, salt.wrapping_add(u64::from(i) * 6007)).0.abs().min(1.0);
            let ridge = n * n * weight;
            weight = clamp01(ridge * 1.9);
            sum += ridge * amp;
            norm += amp;
            amp *= 0.52;
            (x, z) = (1.64 * x - 1.24 * z + 5.1, 1.24 * x + 1.64 * z + 9.7);
        }
        sum / norm
    }

    fn volcano(&self, cx: i32, cz: i32) -> Option<Volcano> {
        if let Some(found) = self.volcanoes.read().get(&(cx, cz)) {
            return *found;
        }
        let h = cell_hash(self.seed(), cx, cz, 0x70C4);
        let span = VOLCANO_CELL as f64 - VOLCANO_RADIUS * 2.0;
        let x = f64::from(cx * VOLCANO_CELL) + VOLCANO_RADIUS + unit(h ^ 1) * span;
        let z = f64::from(cz * VOLCANO_CELL) + VOLCANO_RADIUS + unit(h ^ 2) * span;
        let c = self.sample_climate(x as i32, z as i32);
        // Volcanoes rise from cool shores and shallows, never beside a river or in a City world.
        let fits = self.cities() != CityRule::Metropolis
            && (-0.36..-0.06).contains(&c.continental)
            && c.temperature < 0.02
            && c.river_distance > 0.10
            && unit(h ^ 5) < 0.7
            && !crate::world::structures::sites_near(self, x as i32, z as i32, 40);
        let found = fits.then(|| Volcano { x: x.floor(), z: z.floor(), height: 74.0 + unit(h ^ 3) * 34.0 });
        self.volcanoes.write().insert((cx, cz), found);
        found
    }

    fn volcano_near(&self, x: i32, z: i32) -> Option<(Volcano, f64)> {
        // Cones never cross their cell's border.
        let v = self.volcano(floor_div(x, VOLCANO_CELL), floor_div(z, VOLCANO_CELL))?;
        let d = ((f64::from(x) - v.x).powi(2) + (f64::from(z) - v.z).powi(2)).sqrt();
        (d < VOLCANO_RADIUS).then_some((v, d))
    }

    /// Glowing cracks that run down a volcano from the crater rim and thin out on the way.
    fn lava_vein(&self, x: i32, z: i32) -> bool {
        let Some((v, d)) = self.volcano_near(x, z) else { return false };
        let t = d / VOLCANO_RADIUS;
        if t > 0.62 || d < 1.0 {
            return false;
        }
        let (ax, az) = ((f64::from(x) - v.x) / d, (f64::from(z) - v.z) / d);
        let n = self.slope_noise(ax * 1.9 + v.x + t * 1.3, az * 1.9 + v.z - t * 1.1, 1321).0;
        // Constant width in blocks although the cone widens.
        n.abs() < (0.62 - t) * 5.0 / d.max(8.0) && self.slope_noise(f64::from(x) / 9.0, f64::from(z) / 9.0, 1323).0 > -0.35
    }

    pub(crate) fn grand_column(&self, x: i32, z: i32, c: &ClimateSample) -> ColumnSample {
        let (xf, zf) = (f64::from(x), f64::from(z));
        let (wx, wz) = (xf + c.warp_x, zf + c.warp_z);
        let potential = 0.5 + c.uplift * 0.5 + c.continental * 0.28 - (c.erosion - 0.5) * 0.32;
        let land = smoothstep(-0.275, -0.125, c.continental);
        let inland = smoothstep(-0.13, 0.44, c.continental);
        let hills = smoothstep(0.34, 0.60, potential) * land;
        let alps = smoothstep(0.555, 0.80, potential) * smoothstep(-0.12, 0.10, c.continental);
        let detail = self.slope_noise(wx / 58.0, wz / 58.0, 1201).0;
        let rolling = self.eroded(wx / 240.0, wz / 240.0, 4, 1213);

        // Sea floor: deep basins, shelves and shallow turquoise lagoons.
        let shelf = smoothstep(-0.52, -0.24, c.continental);
        let lagoon = smoothstep(0.10, 0.30, c.temperature) * smoothstep(-0.42, -0.30, c.continental);
        let floor = lerp(30.0 + shelf * 25.0 + rolling * 7.0 + detail * 1.5, SEA - 5.0 + detail * 2.6, lagoon * 0.85);

        // Gentle lowlands leave room for villages; hills and ranges grow on top of them.
        let mut ground = SEA + 3.0 + inland * 12.0 + rolling * (5.0 + hills * 16.0) + detail * (0.7 + hills * 1.3) + hills * 7.0;
        if alps > 0.0 {
            let bend_x = self.slope_noise(wx / 170.0, wz / 170.0, 1231).0 * 34.0;
            let bend_z = self.slope_noise(wx / 170.0, wz / 170.0, 1237).0 * 34.0;
            let crest = self.crests((wx + bend_x) / 430.0, (wz + bend_z) / 430.0, 6, 1249);
            let gully = self.eroded(wx / 92.0, wz / 92.0, 4, 1259);
            ground += alps * (10.0 + crest.powf(1.55) * 205.0 * lerp(1.0, 0.62, c.erosion) + gully * (9.0 + crest * 22.0));
        }

        // Coasts either slope into a beach or break off in a cliff.
        let cliff = smoothstep(0.06, 0.30, self.slope_noise(wx / 330.0, wz / 330.0, 1277).0)
            .max(if c.temperature < -0.10 && c.variant > 0.22 { 0.8 } else { 0.0 });
        let beach = smoothstep(-0.262, -0.125, c.continental);
        let shore = lerp(floor.min(SEA - 1.5), SEA + 2.6 + detail * 0.8, smoothstep(0.35, 0.80, beach));
        let mut height = lerp(shore, ground, smoothstep(-0.150, -0.075, c.continental));
        if cliff > 0.0 {
            let face = smoothstep(-0.186, -0.168, c.continental + detail * 0.006);
            let wall = lerp(floor.min(SEA - 5.0), ground.max(SEA + 11.0 + cliff * 16.0 + rolling * 9.0), face);
            height = lerp(height, wall, smoothstep(0.25, 0.75, cliff));
        }

        // Dunes: long windward backs and short lee faces.
        let dry = smoothstep(0.19, 0.28, c.temperature) * (1.0 - smoothstep(-0.20, -0.08, c.humidity)) * land * (1.0 - alps);
        let high_dry = smoothstep(0.08, 0.20, c.variant.max(c.uplift));
        if dry > 0.0 && high_dry < 1.0 {
            let bow = self.slope_noise(wx / 120.0, wz / 120.0, 1289).0;
            let phase = ((wx * 0.86 + wz * 0.5) / 54.0 + bow * 0.9).rem_euclid(1.0);
            let crest = if phase < 0.76 { smoothstep(0.0, 0.76, phase) } else { 1.0 - smoothstep(0.76, 1.0, phase) };
            let size = clamp01(0.62 + self.slope_noise(wx / 210.0, wz / 210.0, 1291).0 * 0.6);
            height += crest * 15.0 * size * dry * (1.0 - high_dry);
        }

        // Badlands: flat canyon floors below three tiers of banded mesas.
        let mesa = (smoothstep(0.20, 0.27, c.temperature) * (1.0 - smoothstep(-0.18, -0.06, c.humidity)) * high_dry * land)
            .max(smoothstep(0.20, 0.27, c.temperature) * (1.0 - smoothstep(-0.10, 0.0, c.humidity)) * alps);
        if mesa > 0.0 {
            let n = self.eroded(wx / 150.0, wz / 150.0, 4, 1301) + self.slope_noise(xf / 23.0, zf / 23.0, 1303).0 * 0.035;
            let tier = |at: f64| smoothstep(at, at + 0.045, n);
            let table = SEA + 6.0 + detail * 1.2 + inland * 6.0
                + tier(-0.16) * 15.0 + tier(-0.02) * 18.0 + tier(0.13) * 21.0 + tier(0.27) * 14.0 + rolling * 3.0;
            height = lerp(height, table, mesa);
        }

        // Clay runs through every badlands range, also where the ground is too high for mesas.
        let clay = mesa.max(smoothstep(0.215, 0.265, c.temperature) * land
            * ((1.0 - smoothstep(-0.05, 0.01, c.humidity)) * smoothstep(0.62, 0.72, potential))
                .max((1.0 - smoothstep(-0.17, -0.11, c.humidity)) * smoothstep(0.15, 0.21, c.variant.max(c.uplift))));

        // Swamps sink to the waterline.
        let swamp = smoothstep(0.28, 0.46, c.humidity) * (1.0 - smoothstep(0.08, 0.24, c.continental))
            * (1.0 - smoothstep(0.48, 0.60, potential)) * land;
        height = lerp(height, SEA + 0.6 + detail * 1.9, swamp * 0.86);

        // Free-standing stone towers in warm wet valleys and tropical shallows.
        let towers = self.towers(x, z, c, alps);
        let mut roughness = alps * 0.42 + mesa * 0.16 + cliff * smoothstep(-0.20, -0.17, c.continental) * (1.0 - inland) * 0.4;
        if towers.0 > 0.0 {
            height = height.max(SEA - 8.0) + towers.0;
            roughness = roughness.max(towers.1 * 0.34);
        }

        // Rivers cut down to sea level: meadows slope gently, ranges stand as gorge walls.
        let steep = lerp(0.75, 5.2, alps.max(mesa * 0.8));
        let river = c.river_distance;
        let bank = SEA - 4.6 + smoothstep(0.004, 0.030, river) * 4.4 + ((river - 0.026).max(0.0) / 0.066).powf(1.25) * 27.0 * steep;
        if land > 0.05 {
            let cut = soft_min(height, bank, 5.0);
            height = lerp(height, cut.min(height), smoothstep(0.05, 0.5, land));
        }

        let mut biome = self.classify_biome(c);
        if let Some((v, d)) = self.volcano_near(x, z) {
            let t = 1.0 - d / VOLCANO_RADIUS;
            // Gullies and shoulders keep every cone different.
            let folds = (self.slope_noise(xf / 26.0, zf / 26.0, 1319).0 * 5.0 + self.slope_noise(xf / 62.0, zf / 62.0, 1320).0 * 13.0) * t * (1.0 - t) * 4.0;
            let cone = SEA - 9.0 + v.height * t.powf(1.65) * 1.12 + 9.0 * smoothstep(0.0, 0.16, t) + folds;
            height = height.max(cone);
            if t > 0.12 && cone >= height - 1.0 {
                biome = Biome::VolcanicCoast;
            }
            roughness *= 1.0 - smoothstep(0.05, 0.3, t);
        }

        // Ground raised out of the sea or above the beach takes the look of the land around it.
        let raised = match biome {
            Biome::Ocean => height > SEA + 1.0,
            Biome::Beach | Biome::TropicalLagoon => height > SEA + 5.5,
            _ => false,
        };
        if raised {
            biome = if height <= SEA + 4.0 {
                Biome::Beach
            } else {
                match self.classify_biome(&ClimateSample { continental: c.continental.max(-0.10), river_mask: 0.0, ..*c }) {
                    Biome::Ocean | Biome::Beach | Biome::TropicalLagoon | Biome::Swamp => Biome::OakBirchForest,
                    other => other,
                }
            };
        } else if height < SEA - 3.0 && c.continental < -0.20 && !matches!(biome, Biome::Ocean | Biome::TropicalLagoon) {
            biome = Biome::Ocean;
        }

        let cold = smoothstep(-0.20, -0.30, c.temperature);
        let ice = if cold > 0.0 && height < SEA - 9.0 {
            let n = self.slope_noise(xf / 31.0, zf / 31.0, 1327).0;
            (smoothstep(0.42, 0.80, n) * (11.0 + self.slope_noise(xf / 13.0, zf / 13.0, 1331).0 * 6.0) * cold).max(0.0)
        } else {
            0.0
        };

        ColumnSample {
            surface: (height.round() as i32).clamp(WORLD_MIN_Y + 2, WORLD_MAX_Y - 40),
            biome,
            river_distance: river,
            ravine_distance: 1.0,
            overhang_strength: roughness.clamp(0.0, 0.62),
            red_rock: clay,
            ice,
            chill: smoothstep(-0.10, -0.24, c.temperature),
            ..ColumnSample::default()
        }
    }

    /// Height added by a stone tower and how close the column is to its walls.
    fn towers(&self, x: i32, z: i32, c: &ClimateSample, alps: f64) -> (f64, f64) {
        let region = self.slope_noise(f64::from(x) / 620.0, f64::from(z) / 620.0, 1361).0;
        let valley = smoothstep(0.16, 0.32, region) * smoothstep(-0.06, 0.08, c.humidity) * smoothstep(-0.22, -0.10, c.temperature)
            * smoothstep(-0.09, 0.0, c.continental) * (1.0 - smoothstep(0.0, 0.3, alps));
        let bay = smoothstep(-0.30, -0.10, region) * smoothstep(0.02, 0.14, c.temperature)
            * smoothstep(-0.46, -0.38, c.continental) * (1.0 - smoothstep(-0.25, -0.20, c.continental));
        let mask = valley.max(bay) * smoothstep(0.05, 0.10, c.river_distance).max(bay);
        if mask <= 0.01 {
            return (0.0, 0.0);
        }
        const CELL: i32 = 44;
        let wobble = self.slope_noise(f64::from(x) / 13.0, f64::from(z) / 13.0, 1367).0 * 2.6;
        let (cx, cz) = (floor_div(x, CELL), floor_div(z, CELL));
        let mut best = (0.0f64, 0.0f64);
        for gz in cz - 1..=cz + 1 {
            for gx in cx - 1..=cx + 1 {
                let h = cell_hash(self.seed(), gx, gz, 0x70E5);
                if unit(h ^ 7) > 0.50 {
                    continue;
                }
                let px = f64::from(gx * CELL) + 8.0 + unit(h ^ 1) * 28.0;
                let pz = f64::from(gz * CELL) + 8.0 + unit(h ^ 2) * 28.0;
                let radius = 7.5 + unit(h ^ 3) * 9.0;
                let d = ((f64::from(x) - px).powi(2) + (f64::from(z) - pz).powi(2)).sqrt() + wobble;
                let wall = 1.0 - smoothstep(radius * 0.74, radius * 1.16, d);
                if wall <= 0.0 {
                    continue;
                }
                let tall = (24.0 + unit(h ^ 4) * 46.0) * mask;
                let rise = tall * wall * (1.0 - 0.16 * (d / radius).clamp(0.0, 1.0).powi(2));
                if rise > best.0 {
                    best = (rise, smoothstep(0.0, 0.3, wall) * (1.0 - smoothstep(0.85, 1.0, wall)));
                }
            }
        }
        best
    }

    /// The lake of a lake cell, when its site can hold one.
    fn lake(&self, cx: i32, cz: i32) -> Option<Pool> {
        if let Some(found) = self.lakes.read().get(&(cx, cz)) {
            return *found;
        }
        let found = self.site_lake(cx, cz);
        self.lakes.write().insert((cx, cz), found);
        found
    }

    fn site_lake(&self, cx: i32, cz: i32) -> Option<Pool> {
        if self.cities() != CityRule::None {
            return None;
        }
        let h = cell_hash(self.seed(), cx, cz, 0x1A4E);
        let x = cx * LAKE_CELL + 68 + (unit(h ^ 1) * f64::from(LAKE_CELL - 136)) as i32;
        let z = cz * LAKE_CELL + 68 + (unit(h ^ 2) * f64::from(LAKE_CELL - 136)) as i32;
        let radius = 15.0 + unit(h ^ 3) * 15.0;
        let center = self.sample_column(x, z);
        if center.river_distance < 0.10
            || center.surface < SEA_LEVEL + 5
            || matches!(center.biome, Biome::Ocean | Biome::Beach | Biome::TropicalLagoon | Biome::Desert | Biome::Badlands | Biome::VolcanicCoast)
        {
            return None;
        }
        if crate::world::structures::sites_near(self, x, z, (radius * POOL_REACH) as i32 + 12) {
            return None;
        }
        let mut ring = [0i32; 14];
        for (i, level) in ring.iter_mut().enumerate() {
            let (sin, cos) = (i as f64 * std::f64::consts::TAU / 14.0).sin_cos();
            let col = self.sample_column(x + (cos * radius * 1.12) as i32, z + (sin * radius * 1.12) as i32);
            if col.river_distance < 0.092 {
                return None;
            }
            *level = col.surface;
        }
        ring.sort_unstable();
        // The outlet side may be dammed a little; the far side becomes a carved shore.
        let level = ring[0] + (ring[3] - ring[0]).min(5) - 1;
        if ring[3] - ring[0] > 7 || ring[13] - level > 46 || level < SEA_LEVEL + 3 || center.surface - level > 40 {
            return None;
        }
        Some(Pool { x, z, level, radius, depth: 4.0 + radius * 0.22, molten: false })
    }

    /// Lakes and craters that reshape the land between the two corners.
    pub(crate) fn pools_in(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> Vec<Pool> {
        let mut out = Vec::new();
        if !self.preset().grand() {
            return out;
        }
        let touches = |p: &Pool| {
            let r = (p.radius * POOL_REACH).ceil() as i32 + 1;
            p.x + r >= x0 && p.x - r <= x1 && p.z + r >= z0 && p.z - r <= z1
        };
        for cz in floor_div(z0 - 68, LAKE_CELL)..=floor_div(z1 + 68, LAKE_CELL) {
            for cx in floor_div(x0 - 68, LAKE_CELL)..=floor_div(x1 + 68, LAKE_CELL) {
                out.extend(self.lake(cx, cz).filter(touches));
            }
        }
        for cz in floor_div(z0, VOLCANO_CELL)..=floor_div(z1, VOLCANO_CELL) {
            for cx in floor_div(x0, VOLCANO_CELL)..=floor_div(x1, VOLCANO_CELL) {
                out.extend(self.volcano(cx, cz).map(|v| Pool {
                    x: v.x as i32,
                    z: v.z as i32,
                    // The crater sits below the summit so its walls stand clear of the lava.
                    level: (SEA + v.height * 0.80) as i32,
                    radius: CRATER_RADIUS,
                    depth: 7.0,
                    molten: true,
                }).filter(touches));
            }
        }
        out
    }

    /// True when a lake or crater lies within `reach` blocks.
    pub fn pool_near(&self, x: i32, z: i32, reach: i32) -> bool {
        self.pools_in(x - reach, z - reach, x + reach, z + reach).iter().any(|p| {
            let (dx, dz) = (f64::from(p.x - x), f64::from(p.z - z));
            (dx * dx + dz * dz).sqrt() < p.radius * POOL_REACH + f64::from(reach)
        })
    }

    /// Carves a pool's bowl and builds its watertight rim. Runs on finished columns, block by block.
    pub(crate) fn apply_pools(&self, col: &mut ColumnSample, x: i32, z: i32, pools: &[Pool]) {
        for p in pools {
            let (dx, dz) = (f64::from(x - p.x), f64::from(z - p.z));
            let dist = (dx * dx + dz * dz).sqrt();
            if dist > p.radius * POOL_REACH {
                continue;
            }
            let bays = if p.molten { 0.25 } else { 1.0 };
            let shape = self.slope_noise(f64::from(x) / 30.0, f64::from(z) / 30.0, 1373).0 * 0.32
                + self.slope_noise(f64::from(x) / 11.0, f64::from(z) / 11.0, 1375).0 * 0.10;
            let r = p.radius * (1.0 + bays * shape.clamp(-0.38, 0.38));
            let d = dist / r;
            let level = f64::from(p.level);
            let natural = f64::from(col.surface);
            if d < 1.0 {
                col.surface = (level - 1.0 - p.depth * (1.0 - d * d).powf(0.8)).round() as i32;
            } else {
                let out = (d - 1.0) * r;
                let low = level + 1.0 - (out - 4.0).max(0.0) * 1.1;
                let high = level + 1.0 + out * if p.molten { 1.9 } else { 0.9 + (natural - level).max(0.0) * 0.045 };
                let shaped = natural.clamp(low, high.max(low));
                // Far from the shore the untouched slope takes over again.
                col.surface = lerp(shaped, natural, smoothstep(1.75, 2.15, dist / p.radius)).round() as i32;
            }
            if d < 1.5 {
                col.water_level = if d < 1.2 { p.level } else { SEA_LEVEL };
                col.molten = p.molten && d < 1.2;
                col.overhang_strength = 0.0;
                col.cave_ceiling = p.level - p.depth as i32 - 9;
            } else {
                col.overhang_strength *= smoothstep(1.75, 2.15, dist / p.radius);
            }
        }
    }

    /// Exposed rock: folded beds whose stone changes from range to range.
    pub(crate) fn cliff_block(&self, col: &ColumnSample, wx: i32, wy: i32, wz: i32) -> BlockId {
        // Clay and hard rock finger into each other instead of meeting along a straight wall.
        if col.red_rock > 0.02 && col.red_rock + self.noise3(f64::from(wx) / 9.0, f64::from(wy) / 5.0, f64::from(wz) / 9.0, 1377) * 0.3 > 0.5 {
            return pick_terracotta_band(self, wx, wy, wz);
        }
        match col.biome {
            Biome::VolcanicCoast => return block_id::BASALT,
            Biome::Desert => return block_id::SANDSTONE,
            _ => {}
        }
        let (x, z) = (f64::from(wx), f64::from(wz));
        let fold = self.noise2(x / 110.0, z / 110.0, 1381) * 13.0 + self.noise2(x / 27.0, z / 27.0, 1399) * 1.6;
        let bed = floor_div((f64::from(wy) + fold).round() as i32, 4);
        let roll = unit(self.seed() ^ (bed as u32 as u64).wrapping_mul(0x9E37_79B9) ^ 0xBED);
        let region = self.noise2(x / 540.0, z / 540.0, 1409);
        if region < -0.16 {
            if roll < 0.72 { block_id::PALE_ROCK } else { block_id::STONE }
        } else if region > 0.24 {
            if roll < 0.50 { block_id::SLATE } else if roll < 0.92 { block_id::STONE } else { block_id::PALE_ROCK }
        } else if roll < 0.12 {
            block_id::PALE_ROCK
        } else if roll < 0.22 {
            block_id::GRANITE
        } else {
            block_id::STONE
        }
    }

    /// Everything within a few blocks of the open air: turf, sand, snow, scree and bare rock.
    /// `slope` is the height change per block and `top` marks the uppermost block.
    pub(crate) fn ground_block(&self, col: &ColumnSample, slope: f64, top: bool, wx: i32, wy: i32, wz: i32) -> BlockId {
        use block_id::*;
        let depth = col.surface - wy;
        let (x, z) = (f64::from(wx), f64::from(wz));
        let broad = self.noise2(x / 24.0, z / 24.0, 1423);
        let fine = self.noise2(x / 6.0, z / 6.0, 1427);
        let biome = col.biome;
        if col.molten {
            return if fine.abs() < 0.10 { MAGMA } else if broad > 0.45 { OBSIDIAN } else { BASALT };
        }
        if biome == Biome::VolcanicCoast && wy > SEA_LEVEL + 6 && self.lava_vein(wx, wz) {
            return MAGMA;
        }
        let bare = if biome == Biome::Desert { 2.6 } else { 1.95 };
        if depth < -1 || slope + fine * 0.35 + broad * 0.35 >= bare {
            // Ledges below the snow line hold a little moss.
            return if top && fine > 0.45 && wy < 118 && !matches!(biome, Biome::Badlands | Biome::Desert | Biome::VolcanicCoast) {
                MOSSY_ROCK
            } else {
                self.cliff_block(col, wx, wy, wz)
            };
        }
        if !top && slope >= 1.3 && !matches!(biome, Biome::Desert | Biome::Beach | Biome::TropicalLagoon) {
            return self.cliff_block(col, wx, wy, wz);
        }
        if wy <= col.water_level {
            // Beds of seas, rivers and lakes.
            return match biome {
                Biome::TropicalLagoon | Biome::Beach | Biome::Desert => SAND,
                Biome::Badlands => RED_SAND,
                Biome::Swamp => if broad > 0.0 { MUD } else { CLAY },
                Biome::VolcanicCoast => if broad > 0.2 { GRAVEL } else { BASALT },
                Biome::SnowyPeaks | Biome::AlpineTaiga => if broad > 0.35 { CLAY } else { GRAVEL },
                _ => if broad > 0.36 { CLAY } else if broad < -0.36 { GRAVEL } else { SAND },
            };
        }
        let lakeside = col.water_level > SEA_LEVEL && wy <= col.water_level + 1;
        let riverside = wy <= SEA_LEVEL + 1 && col.river_distance < 0.07;
        if (lakeside || riverside) && !matches!(biome, Biome::Swamp | Biome::VolcanicCoast | Biome::Badlands) && fine > -0.45 {
            return if matches!(biome, Biome::AlpineTaiga | Biome::SnowyPeaks) { GRAVEL } else { SAND };
        }

        let snow_line = match biome {
            Biome::SnowyPeaks => 82.0,
            Biome::AlpineTaiga => 136.0,
            Biome::Badlands | Biome::Desert | Biome::Savanna => 999.0,
            _ => 150.0,
        } + broad * 9.0 + fine * 3.0;
        let high = f64::from(wy) - snow_line;
        if high > 0.0 && biome != Biome::VolcanicCoast {
            return if slope > 1.7 && fine > -0.1 { self.cliff_block(col, wx, wy, wz) } else if depth <= 1 { SNOW } else { STONE };
        }
        if high > -11.0 && broad + high * 0.06 > -0.45 && biome != Biome::VolcanicCoast {
            return if top { SNOWY_GRASS } else { DIRT };
        }
        if wy > 112 && slope > 0.9 && fine > 0.05 && !matches!(biome, Biome::Badlands | Biome::VolcanicCoast) {
            return if fine > 0.4 { GRAVEL } else { STONE };
        }
        match biome {
            Biome::Badlands => {
                if wy <= SEA_LEVEL + 17 && slope < 1.2 && depth < 2 { RED_SAND } else { self.cliff_block(col, wx, wy, wz) }
            }
            Biome::Desert => if depth < 3 { SAND } else { SANDSTONE },
            // Frozen shores are shingle and snow instead of warm sand.
            Biome::Ocean | Biome::Beach if col.chill + broad * 0.4 > 0.5 => {
                if wy > SEA_LEVEL + 1 && depth < 2 && fine + broad > -0.25 { SNOW } else { GRAVEL }
            }
            Biome::Ocean | Biome::Beach | Biome::TropicalLagoon => SAND,
            Biome::VolcanicCoast => if top && broad > 0.05 && wy < 104 { MOSS_BLOCK } else { BASALT },
            Biome::Swamp => match () {
                _ if !top => MUD,
                _ if broad > 0.3 => MUD,
                _ if broad < -0.3 => MOSS_BLOCK,
                _ => GRASS,
            },
            _ if !top => DIRT,
            Biome::Savanna => if broad > 0.62 { DIRT } else { SAVANNA_GRASS },
            Biome::AlpineTaiga => if broad > 0.02 { FOREST_FLOOR } else if fine > 0.72 { MOSSY_ROCK } else { GRASS },
            Biome::OakBirchForest => if broad > 0.26 { FOREST_FLOOR } else { GRASS },
            Biome::AutumnGrove => if broad > -0.12 { FOREST_FLOOR } else { GRASS },
            _ => GRASS,
        }
    }
}

/// A kind of scenery worth travelling to, for `/locate landform`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landform {
    Peak,
    Canyon,
    Lake,
    Volcano,
    Towers,
    SeaTowers,
    Mesa,
    Dunes,
    Icebergs,
}

impl Landform {
    pub const ALL: [Self; 9] = [
        Self::Peak, Self::Canyon, Self::Lake, Self::Volcano, Self::Towers, Self::SeaTowers, Self::Mesa, Self::Dunes, Self::Icebergs,
    ];

    pub fn name_ko(self) -> &'static str {
        match self {
            Self::Peak => "높은 봉우리",
            Self::Canyon => "강 협곡",
            Self::Lake => "산정 호수",
            Self::Volcano => "화산",
            Self::Towers => "돌기둥 계곡",
            Self::SeaTowers => "바다 기암섬",
            Self::Mesa => "붉은 메사",
            Self::Dunes => "모래 언덕",
            Self::Icebergs => "빙산",
        }
    }

    pub fn from_name(query: &str) -> Option<Self> {
        Some(match query.trim().to_lowercase().as_str() {
            "peak" | "mountain" | "봉우리" | "산" => Self::Peak,
            "canyon" | "gorge" | "협곡" => Self::Canyon,
            "lake" | "호수" => Self::Lake,
            "volcano" | "화산" => Self::Volcano,
            "towers" | "pillars" | "돌기둥" => Self::Towers,
            "sea_towers" | "islets" | "기암섬" => Self::SeaTowers,
            "mesa" | "메사" => Self::Mesa,
            "dunes" | "dune" | "사구" => Self::Dunes,
            "icebergs" | "iceberg" | "빙산" => Self::Icebergs,
            _ => return None,
        })
    }
}

/// Finds the nearest example of a landform, ring by ring. Only grand terrain editions have them.
pub fn locate_landform(gen: &TerrainGenerator, origin: IVec3, kind: Landform) -> Option<IVec3> {
    if !gen.preset().grand() || gen.dimension() != DimensionId::Overworld {
        return None;
    }
    if matches!(kind, Landform::Lake | Landform::Volcano) {
        // Pools are few and cached: widen the search until one turns up.
        return [600, 1400, 2800].into_iter().find_map(|r| {
            gen.pools_in(origin.x - r, origin.z - r, origin.x + r, origin.z + r)
                .into_iter()
                .filter(|p| p.molten == (kind == Landform::Volcano))
                .min_by_key(|p| i64::from(p.x - origin.x).pow(2) + i64::from(p.z - origin.z).pow(2))
                .map(|p| IVec3::new(p.x, p.level, p.z))
        });
    }
    const STEP: i32 = 24;
    let (x0, z0) = (floor_div(origin.x, 4) * 4, floor_div(origin.z, 4) * 4);
    let around = |x: i32, z: i32, r: i32| [(r, 0), (-r, 0), (0, r), (0, -r)].map(|(dx, dz)| gen.sample_column(x + dx, z + dz).surface);
    for r in 0..=110i32 {
        for dz in -r..=r {
            for dx in (-r..=r).step_by(if dz.abs() == r { 1 } else { (2 * r).max(1) as usize }) {
                let (x, z) = (x0 + dx * STEP, z0 + dz * STEP);
                let c = gen.sample_column(x, z);
                let found = match kind {
                    Landform::Peak => c.surface > 185,
                    Landform::Canyon => c.river_distance < 0.03 && c.surface < SEA_LEVEL && around(x, z, 40).into_iter().filter(|&h| h > SEA_LEVEL + 44).count() >= 2,
                    Landform::Towers => c.surface > SEA_LEVEL + 42 && c.overhang_strength < 0.3 && around(x, z, 20).into_iter().all(|h| h < c.surface - 24 && h > SEA_LEVEL),
                    Landform::SeaTowers => c.surface > SEA_LEVEL + 22 && around(x, z, 22).into_iter().filter(|&h| h < SEA_LEVEL).count() >= 3,
                    Landform::Mesa => c.biome == Biome::Badlands && c.surface > SEA_LEVEL + 52 && around(x, z, 40).into_iter().any(|h| h < SEA_LEVEL + 26),
                    Landform::Dunes => c.biome == Biome::Desert && c.surface > SEA_LEVEL + 20,
                    Landform::Icebergs => c.ice > 7.0,
                    Landform::Lake | Landform::Volcano => false,
                };
                if found {
                    return Some(IVec3::new(x, c.surface.max(c.water_level), z));
                }
            }
        }
    }
    None
}
