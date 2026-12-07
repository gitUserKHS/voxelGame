use crate::world::block::block_id;
use crate::world::dimension::DimensionId;
use crate::world::terrain::{hash64, Biome, TerrainGenerator, TerrainPreset};
use crate::world::types::{
    floor_div, BlockId, IVec3, Section, SEA_LEVEL, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum StructureKind {
    RiversideVillage = 0,
    DesertPyramid = 1,
    AlpineWatchtower = 2,
    EmberRiftGate = 3,
    AetherSkyGate = 4,
    EmberCitadel = 5,
    AetherPavilion = 6,
    VillagePlaza = 7,
    VillageBelltower = 8,
    VillageWindmill = 9,
    VillageMarketHall = 10,
    VillageCottage = 11,
    VillageFarm = 12,
    StoneKeep = 13,
}

impl StructureKind {
    #[inline]
    pub const fn max_radius(self) -> i32 {
        match self {
            StructureKind::RiversideVillage | StructureKind::VillagePlaza => 58,
            StructureKind::DesertPyramid => 15,
            StructureKind::AlpineWatchtower => 10,
            StructureKind::EmberRiftGate | StructureKind::AetherSkyGate => 8,
            StructureKind::EmberCitadel => 16,
            StructureKind::AetherPavilion => 14,
            StructureKind::VillageBelltower => 7,
            StructureKind::VillageWindmill => 10,
            StructureKind::VillageMarketHall => 10,
            StructureKind::VillageCottage => 8,
            StructureKind::VillageFarm => 8,
            StructureKind::StoneKeep => 18,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VillagePaletteKind {
    Temperate,
    Cherry,
    Alpine,
    Autumn,
    Savanna,
    Desert,
    Swamp,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct VillagePalette {
    pub kind: VillagePaletteKind,
    pub wall: BlockId,
    pub trim: BlockId,
    pub foundation: BlockId,
    pub roof_main: BlockId,
    pub roof_accent: BlockId,
    pub road: BlockId,
    pub road_edge: BlockId,
    pub bridge: BlockId,
}

impl VillagePalette {
    pub fn from_biome(biome: Biome) -> Self {
        match biome {
            Biome::CherryHills => Self {
                kind: VillagePaletteKind::Cherry,
                wall: block_id::LIMESTONE,
                trim: block_id::CHERRY_LOG,
                foundation: block_id::COBBLESTONE,
                roof_main: block_id::TERRACOTTA_RED,
                roof_accent: block_id::OAK_PLANKS,
                road: block_id::GRAVEL,
                road_edge: block_id::COBBLESTONE,
                bridge: block_id::OAK_PLANKS,
            },
            Biome::AlpineTaiga | Biome::SnowyPeaks => Self {
                kind: VillagePaletteKind::Alpine,
                wall: block_id::OAK_PLANKS,
                trim: block_id::PINE_LOG,
                foundation: block_id::DEEPSLATE,
                roof_main: block_id::DEEPSLATE,
                roof_accent: block_id::COBBLESTONE,
                road: block_id::COBBLESTONE,
                road_edge: block_id::STONE,
                bridge: block_id::PINE_LOG,
            },
            Biome::AutumnGrove => Self {
                kind: VillagePaletteKind::Autumn,
                wall: block_id::OAK_PLANKS,
                trim: block_id::BIRCH_LOG,
                foundation: block_id::COBBLESTONE,
                roof_main: block_id::TERRACOTTA_OCHRE,
                roof_accent: block_id::TERRACOTTA_RED,
                road: block_id::GRAVEL,
                road_edge: block_id::COBBLESTONE,
                bridge: block_id::OAK_PLANKS,
            },
            Biome::Savanna => Self {
                kind: VillagePaletteKind::Savanna,
                wall: block_id::TERRACOTTA_CREAM,
                trim: block_id::ACACIA_LOG,
                foundation: block_id::SANDSTONE,
                roof_main: block_id::TERRACOTTA_OCHRE,
                roof_accent: block_id::TERRACOTTA_RED,
                road: block_id::SANDSTONE,
                road_edge: block_id::GRAVEL,
                bridge: block_id::ACACIA_LOG,
            },
            Biome::Desert | Biome::Badlands => Self {
                kind: VillagePaletteKind::Desert,
                wall: block_id::SANDSTONE,
                trim: block_id::TERRACOTTA_OCHRE,
                foundation: block_id::SANDSTONE,
                roof_main: block_id::TERRACOTTA_CREAM,
                roof_accent: block_id::TERRACOTTA_RED,
                road: block_id::SANDSTONE,
                road_edge: block_id::GRAVEL,
                bridge: block_id::OAK_PLANKS,
            },
            Biome::Swamp => Self {
                kind: VillagePaletteKind::Swamp,
                wall: block_id::OAK_PLANKS,
                trim: block_id::LOG,
                foundation: block_id::MOSS_BRICK,
                roof_main: block_id::MOSS_BLOCK,
                roof_accent: block_id::OAK_PLANKS,
                road: block_id::OAK_PLANKS,
                road_edge: block_id::MOSS_BRICK,
                bridge: block_id::OAK_PLANKS,
            },
            _ => Self {
                kind: VillagePaletteKind::Temperate,
                wall: block_id::OAK_PLANKS,
                trim: block_id::LOG,
                foundation: block_id::COBBLESTONE,
                roof_main: block_id::OAK_PLANKS,
                roof_accent: block_id::TERRACOTTA_RED,
                road: block_id::GRAVEL,
                road_edge: block_id::COBBLESTONE,
                bridge: block_id::OAK_PLANKS,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VillageBuildingKind {
    TownCenter,
    Cottage,
    LHall,
    Blacksmith,
    MarketHall,
    FarmPlot,
    BarnStable,
    Belltower,
    Windmill,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VillageRoadPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub is_bridge: bool,
    pub lamp: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VillageBuilding {
    pub kind: VillageBuildingKind,
    pub anchor: IVec3,
    pub rot: u8,
    pub half_w: i32,
    pub half_d: i32,
    pub wall_h: i32,
    pub roof_style: u8,
    pub seed: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VillagePlan {
    pub center: IVec3,
    pub seed: u64,
    pub palette: VillagePalette,
    pub roads: Vec<VillageRoadPoint>,
    pub buildings: Vec<VillageBuilding>,
    pub min_x: i32,
    pub max_x: i32,
    pub min_z: i32,
    pub max_z: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StructurePlacement {
    pub kind: StructureKind,
    pub anchor: IVec3,
    pub radius: i32,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub rot: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StructureManifest {
    pub dimension: DimensionId,
    pub placements: Vec<StructurePlacement>,
    pub village_centers: Vec<IVec3>,
    #[serde(default)]
    pub village_plans: Vec<VillagePlan>,
}

const GRID_CELL: i32 = 384;

#[inline]
fn rng_unit(seed: u64, salt: u64) -> f64 {
    let h = hash64(seed ^ salt.wrapping_mul(0x9e3779b97f4a7c15));
    ((h >> 11) as f64) * (1.0 / 9007199254740992.0)
}

#[inline]
fn rot_dir(dx: f64, dz: f64) -> u8 {
    // Faces front (+Z in BoxWriter local coords before rotation) toward (dx, dz)
    if dz.abs() >= dx.abs() {
        if dz >= 0.0 {
            0 // +Z
        } else {
            2 // -Z
        }
    } else if dx >= 0.0 {
        1 // +X
    } else {
        3 // -X
    }
}

#[inline]
fn front_vector(rot: u8) -> (i32, i32) {
    // Match rot_xz(0, 1, rot)
    match rot & 3 {
        0 => (0, 1),
        1 => (-1, 0),
        2 => (0, -1),
        _ => (1, 0),
    }
}

#[inline]
fn facing_rot_for_offset(to_road_x: i32, to_road_z: i32) -> u8 {
    for rot in 0..4u8 {
        let (fx, fz) = front_vector(rot);
        if fx * to_road_x + fz * to_road_z > 0 && fx.abs() * to_road_x.abs() >= fz.abs() * to_road_z.abs()
            || (fz * to_road_z > 0 && fz.abs() * to_road_z.abs() > fx.abs() * to_road_x.abs())
        {
            return rot;
        }
    }
    rot_dir(to_road_x as f64, to_road_z as f64)
}

/// Generates an organic, seed-unique village with branching curved roads, bridges over water,
/// biome palette, and non-overlapping parcels oriented toward their street.
pub fn generate_village_plan(
    gen: &TerrainGenerator,
    cx: i32,
    cz: i32,
    v_seed: u64,
    ensure_landmarks: bool,
) -> VillagePlan {
    let col = gen.sample_column(cx, cz);
    let center_y = col.surface.max(SEA_LEVEL + 2);
    let palette = VillagePalette::from_biome(col.biome);
    let center = IVec3::new(cx, center_y, cz);

    let mut occupied: Vec<(i32, i32, i32, i32)> = Vec::new();
    let mut road_cells: FxHashSet<(i32, i32)> = FxHashSet::default();
    let mut roads: Vec<VillageRoadPoint> = Vec::new();
    let mut buildings: Vec<VillageBuilding> = Vec::new();

    let center_rot = (hash64(v_seed ^ 0x11) % 4) as u8;
    let center_style = ((hash64(v_seed ^ 0x23) >> 4) % 4) as u8;
    buildings.push(VillageBuilding {
        kind: VillageBuildingKind::TownCenter,
        anchor: center,
        rot: center_rot,
        half_w: 5,
        half_d: 5,
        wall_h: 4,
        roof_style: center_style,
        seed: v_seed ^ 0xA1,
    });
    occupied.push((cx - 6, cz - 6, cx + 6, cz + 6));
    for z in (cz - 5)..=(cz + 5) {
        for x in (cx - 5)..=(cx + 5) {
            road_cells.insert((x, z));
        }
    }

    // 1. Grow 3 to 5 organic curving primary avenues + 2 to 4 branching side alleys
    let arm_count = 3 + (hash64(v_seed ^ 0x31) % 3) as usize; // 3..=5
    let base_angle = rng_unit(v_seed, 17) * std::f64::consts::TAU;
    let mut primary_midpoints: Vec<(i32, i32, f64, i32)> = Vec::new();
    let mut building_slots: Vec<(i32, i32, i32, i32, i32)> = Vec::new(); // (road_x, road_z, perp_x, perp_z, step)

    let mut grow_road = |start_x: f64,
                         start_z: f64,
                         mut heading: f64,
                         max_steps: i32,
                         start_y: i32,
                         salt_base: u64,
                         mut mid_out: Option<&mut Vec<(i32, i32, f64, i32)>>| {
        let mut px = start_x;
        let mut pz = start_z;
        let mut prev_y = start_y;
        for step in 1..=max_steps {
            if step % 6 == 0 {
                let bend = (rng_unit(v_seed, salt_base + step as u64) - 0.5) * 0.58;
                heading += bend;
            }
            px += heading.cos();
            pz += heading.sin();
            let ix = px.round() as i32;
            let iz = pz.round() as i32;
            let surf = gen.surface_height(ix, iz);
            let is_bridge = surf <= SEA_LEVEL;
            let road_y = if is_bridge { SEA_LEVEL + 1 } else { surf };
            if step > 1 && (road_y - prev_y).abs() > 6 {
                break;
            }
            prev_y = road_y;

            // 3-block road corridor
            let nx = (-heading.sin()).round() as i32;
            let nz = (heading.cos()).round() as i32;
            for w in -1..=1_i32 {
                let rx = ix + nx * w;
                let rz = iz + nz * w;
                if road_cells.insert((rx, rz)) {
                    let wy = if is_bridge {
                        road_y
                    } else {
                        gen.surface_height(rx, rz).max(SEA_LEVEL + 1)
                    };
                    roads.push(VillageRoadPoint {
                        x: rx,
                        y: wy,
                        z: rz,
                        is_bridge,
                        lamp: w == 1 && step % 9 == 4 && !is_bridge,
                    });
                }
            }

            if let Some(mids) = mid_out.as_deref_mut() {
                if step == 14 || step == 24 {
                    mids.push((ix, iz, heading, road_y));
                }
            }
            if !is_bridge && step >= 6 && step % 5 == 1 {
                let side_sign = if ((step / 5) + salt_base as i32) % 2 == 0 { 1 } else { -1 };
                let perp_dx = ((-heading.sin()) * side_sign as f64).round() as i32;
                let perp_dz = ((heading.cos()) * side_sign as f64).round() as i32;
                building_slots.push((ix, iz, perp_dx, perp_dz, step));
                building_slots.push((ix, iz, -perp_dx, -perp_dz, step));
            }
        }
    };

    for arm in 0..arm_count {
        let jitter = (rng_unit(v_seed, 100 + arm as u64) - 0.5) * 0.65;
        let heading = base_angle + (arm as f64) * (std::f64::consts::TAU / arm_count as f64) + jitter;
        let len = 28 + (rng_unit(v_seed, 200 + arm as u64) * 18.0) as i32;
        grow_road(
            cx as f64 + heading.cos() * 5.0,
            cz as f64 + heading.sin() * 5.0,
            heading,
            len,
            center_y,
            300 + (arm as u64) * 97,
            Some(&mut primary_midpoints),
        );
    }

    let max_branches = 2 + (hash64(v_seed ^ 0x59) % 3) as usize;
    for (bi, &(bx, bz, heading, by)) in primary_midpoints.iter().enumerate() {
        if bi >= max_branches {
            break;
        }
        let side = if rng_unit(v_seed, 700 + bi as u64) > 0.5 { 1.0 } else { -1.0 };
        let b_head = heading + side * std::f64::consts::FRAC_PI_2 + (rng_unit(v_seed, 750 + bi as u64) - 0.5) * 0.4;
        let blen = 14 + (rng_unit(v_seed, 800 + bi as u64) * 10.0) as i32;
        grow_road(bx as f64, bz as f64, b_head, blen, by, 900 + (bi as u64) * 71, None);
    }

    // Helper checking parcel collision with both existing buildings and roads
    let fits_parcel = |ax: i32,
                       az: i32,
                       hw: i32,
                       hd: i32,
                       occupied: &[(i32, i32, i32, i32)],
                       road_cells: &FxHashSet<(i32, i32)>|
     -> bool {
        let x0 = ax - hw - 1;
        let x1 = ax + hw + 1;
        let z0 = az - hd - 1;
        let z1 = az + hd + 1;
        for &(ox0, oz0, ox1, oz1) in occupied {
            if x0 <= ox1 && x1 >= ox0 && z0 <= oz1 && z1 >= oz0 {
                return false;
            }
        }
        for z in (az - hd)..=(az + hd) {
            for x in (ax - hw)..=(ax + hw) {
                if road_cells.contains(&(x, z)) {
                    return false;
                }
            }
        }
        true
    };

    // 2. Place varied buildings along organic road slots
    let mut has_belltower = false;
    let mut has_windmill = false;
    let target_buildings = 8 + (hash64(v_seed ^ 0x7D) % 5) as usize; // 8..=12

    // Pass A: try road-side slots; if ensure_landmarks is set and some landmark missed due to terrain, run Pass B fallback ring
    let mut fallback_slots = Vec::new();
    for &rad in &[13.0_f64, 19.0] {
        for a in 0..12_i32 {
            let ang = base_angle + (a as f64) * (std::f64::consts::TAU / 12.0);
            fallback_slots.push((
                cx + (ang.cos() * rad).round() as i32,
                cz + (ang.sin() * rad).round() as i32,
                ang.cos().round() as i32,
                ang.sin().round() as i32,
                10 + a,
            ));
        }
    }

    let mut all_slots = building_slots;
    if ensure_landmarks {
        all_slots.extend(fallback_slots);
    }

    for (si, &(rx, rz, pdx, pdz, _step)) in all_slots.iter().enumerate() {
        if buildings.len() >= target_buildings && (!ensure_landmarks || (has_belltower && has_windmill)) {
            break;
        }
        let b_seed = hash64(v_seed ^ (si as u64).wrapping_mul(0xbf58476d1ce4e5b9) ^ 0x4C);
        let roll = rng_unit(b_seed, 11);

        let kind = if !has_belltower && (ensure_landmarks || (roll < 0.16 && si >= 1)) {
            VillageBuildingKind::Belltower
        } else if !has_windmill && (ensure_landmarks || (roll < 0.28 && si >= 2)) {
            VillageBuildingKind::Windmill
        } else if roll < 0.36 {
            VillageBuildingKind::Blacksmith
        } else if roll < 0.48 {
            VillageBuildingKind::MarketHall
        } else if roll < 0.62 {
            VillageBuildingKind::FarmPlot
        } else if roll < 0.72 {
            VillageBuildingKind::BarnStable
        } else if roll < 0.80 {
            VillageBuildingKind::LHall
        } else {
            VillageBuildingKind::Cottage
        };

        let (hw, hd, wall_h) = match kind {
            VillageBuildingKind::Belltower => (2, 2, 11 + ((b_seed >> 8) % 6) as i32),
            VillageBuildingKind::Windmill => (3, 3, 10 + ((b_seed >> 8) % 4) as i32),
            VillageBuildingKind::Blacksmith => (4, 3, 3 + ((b_seed >> 9) % 2) as i32),
            VillageBuildingKind::MarketHall => (4 + ((b_seed >> 10) % 2) as i32, 3, 4),
            VillageBuildingKind::FarmPlot => (4 + ((b_seed >> 10) % 2) as i32, 3 + ((b_seed >> 12) % 2) as i32, 2),
            VillageBuildingKind::BarnStable => (4, 4, 4),
            VillageBuildingKind::LHall => (5, 4, 4),
            VillageBuildingKind::Cottage => (
                3 + ((b_seed >> 10) % 2) as i32,
                3 + ((b_seed >> 12) % 2) as i32,
                3 + ((b_seed >> 14) % 2) as i32,
            ),
            VillageBuildingKind::TownCenter => (5, 5, 4),
        };

        let rot = facing_rot_for_offset(-pdx, -pdz);
        let (eff_hw, eff_hd) = if rot % 2 == 1 { (hd, hw) } else { (hw, hd) };
        let offset = (eff_hw.max(eff_hd) + 3).max(5);
        let ax = rx + pdx * offset;
        let az = rz + pdz * offset;

        let c_surf = gen.surface_height(ax, az);
        if c_surf < SEA_LEVEL - 1 {
            continue;
        }
        let h_span = [
            gen.surface_height(ax + eff_hw, az),
            gen.surface_height(ax - eff_hw, az),
            gen.surface_height(ax, az + eff_hd),
            gen.surface_height(ax, az - eff_hd),
        ];
        let min_s = h_span.iter().copied().min().unwrap_or(c_surf);
        let max_s = h_span.iter().copied().max().unwrap_or(c_surf);
        let slope_limit = if ensure_landmarks && matches!(kind, VillageBuildingKind::Belltower | VillageBuildingKind::Windmill) {
            10
        } else {
            6
        };
        if max_s - min_s > slope_limit {
            continue;
        }
        if !fits_parcel(ax, az, eff_hw, eff_hd, &occupied, &road_cells) {
            continue;
        }

        if kind == VillageBuildingKind::Belltower {
            has_belltower = true;
        } else if kind == VillageBuildingKind::Windmill {
            has_windmill = true;
        }

        let by = c_surf.max(SEA_LEVEL + 1);
        occupied.push((ax - eff_hw - 1, az - eff_hd - 1, ax + eff_hw + 1, az + eff_hd + 1));

        // Connect doorstep path cleanly to street
        let step_x = (rx - ax).signum();
        let step_z = (rz - az).signum();
        let mut px_c = ax + step_x * eff_hw.min(offset - 1);
        let mut pz_c = az + step_z * eff_hd.min(offset - 1);
        for _ in 0..8 {
            if road_cells.contains(&(px_c, pz_c)) {
                break;
            }
            if road_cells.insert((px_c, pz_c)) {
                roads.push(VillageRoadPoint {
                    x: px_c,
                    y: gen.surface_height(px_c, pz_c).max(SEA_LEVEL + 1),
                    z: pz_c,
                    is_bridge: false,
                    lamp: false,
                });
            }
            if px_c != rx {
                px_c += (rx - px_c).signum();
            } else if pz_c != rz {
                pz_c += (rz - pz_c).signum();
            } else {
                break;
            }
        }

        buildings.push(VillageBuilding {
            kind,
            anchor: IVec3::new(ax, by, az),
            rot,
            half_w: hw,
            half_d: hd,
            wall_h,
            roof_style: ((b_seed >> 20) % 3) as u8,
            seed: b_seed,
        });
    }

    let mut min_x = cx - 8;
    let mut max_x = cx + 8;
    let mut min_z = cz - 8;
    let mut max_z = cz + 8;
    for r in &roads {
        min_x = min_x.min(r.x - 2);
        max_x = max_x.max(r.x + 2);
        min_z = min_z.min(r.z - 2);
        max_z = max_z.max(r.z + 2);
    }
    for b in &buildings {
        let pad = b.half_w.max(b.half_d) + 5;
        min_x = min_x.min(b.anchor.x - pad);
        max_x = max_x.max(b.anchor.x + pad);
        min_z = min_z.min(b.anchor.z - pad);
        max_z = max_z.max(b.anchor.z + pad);
    }

    VillagePlan {
        center,
        seed: v_seed,
        palette,
        roads,
        buildings,
        min_x,
        max_x,
        min_z,
        max_z,
    }
}

static VILLAGE_CACHE: OnceLock<RwLock<FxHashMap<(u64, u8, i32, i32), Arc<VillagePlan>>>> =
    OnceLock::new();

fn get_or_build_village_plan(
    gen: &TerrainGenerator,
    cx: i32,
    cz: i32,
    v_seed: u64,
    ensure_landmarks: bool,
) -> Arc<VillagePlan> {
    let cache = VILLAGE_CACHE.get_or_init(|| RwLock::new(FxHashMap::default()));
    let key = (gen.seed(), gen.dimension() as u8, cx, cz);
    {
        let r = cache.read();
        if let Some(p) = r.get(&key) {
            return Arc::clone(p);
        }
    }
    let plan = Arc::new(generate_village_plan(gen, cx, cz, v_seed, ensure_landmarks));
    let mut w = cache.write();
    if w.len() > 96 {
        w.clear();
    }
    Arc::clone(w.entry(key).or_insert(plan))
}

impl StructureManifest {
    pub fn generate(
        seed: u64,
        preset: TerrainPreset,
        dimension: DimensionId,
        spawn_xz: (i32, i32),
    ) -> Self {
        Self::generate_with_yaw(seed, preset, dimension, spawn_xz, 0.45)
    }

    pub fn generate_with_yaw(
        seed: u64,
        preset: TerrainPreset,
        dimension: DimensionId,
        spawn_xz: (i32, i32),
        spawn_yaw: f64,
    ) -> Self {
        let gen = TerrainGenerator::new_with_dimension(seed, preset, dimension);
        let mut placements = Vec::new();
        let mut village_centers = Vec::new();
        let mut village_plans = Vec::new();

        match dimension {
            DimensionId::Overworld => {
                // 1. Place organic starter village directly forward of camera gaze (48..68 blocks),
                //    widening outward across 360 deg if spawn_xz sits near ocean/cliffs
                let mut best_v = None;
                let mut best_score = f64::INFINITY;
                let pass0_dists: &[f64] = &[48.0, 58.0, 68.0];
                let pass1_dists: &[f64] = &[48.0, 64.0, 96.0, 144.0, 210.0, 290.0, 380.0];
                for pass in 0..2 {
                    let angle_range = if pass == 0 { 11 } else { 24 };
                    let dists = if pass == 0 { pass0_dists } else { pass1_dists };
                    for &dist in dists {
                        for step in 0..angle_range {
                            let ang = if pass == 0 {
                                spawn_yaw + ((step as f64 / 10.0) - 0.5) * 1.15
                            } else {
                                (step as f64 / 24.0) * std::f64::consts::TAU
                            };
                            let vx = spawn_xz.0 + (ang.cos() * dist).round() as i32;
                            let vz = spawn_xz.1 + (ang.sin() * dist).round() as i32;
                            let col = gen.sample_column(vx, vz);
                            if col.surface < SEA_LEVEL + 2 || col.surface > SEA_LEVEL + 42 {
                                continue;
                            }
                            if matches!(col.biome, Biome::Ocean | Biome::VolcanicCoast) {
                                continue;
                            }
                            let mut h_min = col.surface;
                            let mut h_max = col.surface;
                            for &(dx, dz) in &[(12, 0), (-12, 0), (0, 12), (0, -12)] {
                                let h = gen.surface_height(vx + dx, vz + dz);
                                h_min = h_min.min(h);
                                h_max = h_max.max(h);
                            }
                            let var = (h_max - h_min) as f64;
                            if var < best_score {
                                best_score = var;
                                best_v = Some((vx, vz));
                            }
                        }
                        if best_v.is_some() && pass == 1 {
                            break;
                        }
                    }
                    if best_v.is_some() {
                        break;
                    }
                }
                let (starter_x, starter_z) = best_v.unwrap_or((
                    spawn_xz.0 + (spawn_yaw.cos() * 52.0).round() as i32,
                    spawn_xz.1 + (spawn_yaw.sin() * 52.0).round() as i32,
                ));

                let plan = generate_village_plan(&gen, starter_x, starter_z, seed ^ 0x57A8, true);
                village_centers.push(plan.center);
                placements.push(StructurePlacement {
                    kind: StructureKind::VillagePlaza,
                    anchor: plan.center,
                    radius: StructureKind::VillagePlaza.max_radius(),
                    seed: plan.seed,
                    rot: 0,
                });
                // Surface landmark entries mirroring organic village buildings
                for b in &plan.buildings {
                    if let Some(sk) = match b.kind {
                        VillageBuildingKind::Belltower => Some(StructureKind::VillageBelltower),
                        VillageBuildingKind::Windmill => Some(StructureKind::VillageWindmill),
                        _ => None,
                    } {
                        placements.push(StructurePlacement {
                            kind: sk,
                            anchor: b.anchor,
                            radius: sk.max_radius(),
                            seed: b.seed,
                            rot: b.rot,
                        });
                    }
                }
                village_plans.push(plan);

                // 2. Guaranteed dimension gateways within reach of starter village
                let ember_x = starter_x + 34;
                let ember_z = starter_z - 26;
                let ember_y = gen.surface_height(ember_x, ember_z).max(SEA_LEVEL + 2);
                placements.push(StructurePlacement {
                    kind: StructureKind::EmberRiftGate,
                    anchor: IVec3::new(ember_x, ember_y, ember_z),
                    radius: StructureKind::EmberRiftGate.max_radius(),
                    seed: seed ^ 0xE3B7,
                    rot: 1,
                });

                let aether_x = starter_x - 34;
                let aether_z = starter_z + 26;
                let aether_y = gen.surface_height(aether_x, aether_z).max(SEA_LEVEL + 2);
                placements.push(StructurePlacement {
                    kind: StructureKind::AetherSkyGate,
                    anchor: IVec3::new(aether_x, aether_y, aether_z),
                    radius: StructureKind::AetherSkyGate.max_radius(),
                    seed: seed ^ 0xAE77,
                    rot: 2,
                });

                // 3. Seed-varied Stone Keep overlooking valley ~115 blocks away
                let keep_ang = spawn_yaw - 0.85 + rng_unit(seed, 551) * 0.6;
                let keep_x = starter_x + (keep_ang.cos() * 112.0).round() as i32;
                let keep_z = starter_z + (keep_ang.sin() * 112.0).round() as i32;
                let keep_y = gen.surface_height(keep_x, keep_z).max(SEA_LEVEL + 3);
                placements.push(StructurePlacement {
                    kind: StructureKind::StoneKeep,
                    anchor: IVec3::new(keep_x, keep_y, keep_z),
                    radius: StructureKind::StoneKeep.max_radius(),
                    seed: seed ^ 0x4EEF,
                    rot: (hash64(seed ^ 0x4EEF) % 4) as u8,
                });
            }
            DimensionId::EmberDepths => {
                let ay = gen.surface_height(spawn_xz.0, spawn_xz.1).max(46);
                placements.push(StructurePlacement {
                    kind: StructureKind::EmberRiftGate,
                    anchor: IVec3::new(spawn_xz.0 + 10, ay, spawn_xz.1 + 8),
                    radius: StructureKind::EmberRiftGate.max_radius(),
                    seed: seed ^ 0xE001,
                    rot: 0,
                });
                for i in 0..6_u64 {
                    let h = hash64(seed ^ i.wrapping_mul(0xbf58476d1ce4e5b9) ^ 0xE3B1);
                    let ang = ((h & 0xffff) as f64 / 65535.0) * std::f64::consts::TAU;
                    let dist = 55.0 + (((h >> 16) & 0xffff) as f64 / 65535.0) * 180.0;
                    let x = spawn_xz.0 + (ang.cos() * dist).round() as i32;
                    let z = spawn_xz.1 + (ang.sin() * dist).round() as i32;
                    let y = gen.surface_height(x, z).max(44);
                    placements.push(StructurePlacement {
                        kind: StructureKind::EmberCitadel,
                        anchor: IVec3::new(x, y, z),
                        radius: StructureKind::EmberCitadel.max_radius(),
                        seed: h,
                        rot: ((h >> 32) % 4) as u8,
                    });
                }
            }
            DimensionId::AetherIsles => {
                let ay = gen.surface_height(spawn_xz.0, spawn_xz.1);
                placements.push(StructurePlacement {
                    kind: StructureKind::AetherSkyGate,
                    anchor: IVec3::new(spawn_xz.0 + 10, ay, spawn_xz.1 + 8),
                    radius: StructureKind::AetherSkyGate.max_radius(),
                    seed: seed ^ 0xA001,
                    rot: 0,
                });
                for i in 0..8_u64 {
                    let h = hash64(seed ^ i.wrapping_mul(0x94d049bb133111eb) ^ 0xAE74);
                    let ang = ((h & 0xffff) as f64 / 65535.0) * std::f64::consts::TAU;
                    let dist = 55.0 + (((h >> 16) & 0xffff) as f64 / 65535.0) * 200.0;
                    let x = spawn_xz.0 + (ang.cos() * dist).round() as i32;
                    let z = spawn_xz.1 + (ang.sin() * dist).round() as i32;
                    let y = gen.surface_height(x, z);
                    placements.push(StructurePlacement {
                        kind: StructureKind::AetherPavilion,
                        anchor: IVec3::new(x, y, z),
                        radius: StructureKind::AetherPavilion.max_radius(),
                        seed: h,
                        rot: ((h >> 32) % 4) as u8,
                    });
                }
            }
        }

        Self {
            dimension,
            placements,
            village_centers,
            village_plans,
        }
    }
}

fn generate_cell_structures(
    gen: &TerrainGenerator,
    rx: i32,
    rz: i32,
    placements: &mut Vec<StructurePlacement>,
    village_centers: &mut Vec<IVec3>,
    village_plans: Option<&mut Vec<Arc<VillagePlan>>>,
) {
    if rx == 0 && rz == 0 {
        return;
    }
    let h = hash64(
        gen.seed()
            ^ ((rx as i64 as u64).wrapping_mul(0x9e3779b97f4a7c15))
            ^ ((rz as i64 as u64).wrapping_mul(0xbf58476d1ce4e5b9))
            ^ ((gen.dimension() as u64) << 56),
    );
    let cx = rx * GRID_CELL + 64 + ((h & 0xff) as i32 % (GRID_CELL - 128));
    let cz = rz * GRID_CELL + 64 + (((h >> 8) & 0xff) as i32 % (GRID_CELL - 128));
    let rot = ((h >> 24) % 4) as u8;

    match gen.dimension() {
        DimensionId::Overworld => {
            let col = gen.sample_column(cx, cz);
            if col.surface <= SEA_LEVEL + 1 {
                return;
            }
            let roll = ((h >> 16) & 0xff) % 10;
            match col.biome {
                Biome::Desert | Biome::Badlands => {
                    if roll < 4 {
                        let plan = get_or_build_village_plan(gen, cx, cz, h, false);
                        village_centers.push(plan.center);
                        if let Some(vp) = village_plans {
                            vp.push(plan);
                        }
                    } else if roll < 8 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::DesertPyramid,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::DesertPyramid.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::EmberRiftGate,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::EmberRiftGate.max_radius(),
                            seed: h,
                            rot,
                        });
                    }
                }
                Biome::AlpineTaiga | Biome::SnowyPeaks => {
                    if roll < 3 {
                        let plan = get_or_build_village_plan(gen, cx, cz, h, false);
                        village_centers.push(plan.center);
                        if let Some(vp) = village_plans {
                            vp.push(plan);
                        }
                    } else if roll < 7 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::AlpineWatchtower,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::AlpineWatchtower.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::StoneKeep,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::StoneKeep.max_radius(),
                            seed: h,
                            rot,
                        });
                    }
                }
                Biome::VolcanicCoast => {
                    placements.push(StructurePlacement {
                        kind: StructureKind::EmberRiftGate,
                        anchor: IVec3::new(cx, col.surface, cz),
                        radius: StructureKind::EmberRiftGate.max_radius(),
                        seed: h,
                        rot,
                    });
                }
                _ => {
                    if roll < 6 {
                        let plan = get_or_build_village_plan(gen, cx, cz, h, false);
                        village_centers.push(plan.center);
                        if let Some(vp) = village_plans {
                            vp.push(plan);
                        }
                    } else if roll < 8 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::StoneKeep,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::StoneKeep.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::AetherSkyGate,
                            anchor: IVec3::new(cx, col.surface, cz),
                            radius: StructureKind::AetherSkyGate.max_radius(),
                            seed: h,
                            rot,
                        });
                    }
                }
            }
        }
        DimensionId::EmberDepths => {
            let y = gen.surface_height(cx, cz).max(44);
            placements.push(StructurePlacement {
                kind: StructureKind::EmberCitadel,
                anchor: IVec3::new(cx, y, cz),
                radius: StructureKind::EmberCitadel.max_radius(),
                seed: h,
                rot,
            });
        }
        DimensionId::AetherIsles => {
            let y = gen.surface_height(cx, cz);
            placements.push(StructurePlacement {
                kind: StructureKind::AetherPavilion,
                anchor: IVec3::new(cx, y, cz),
                radius: StructureKind::AetherPavilion.max_radius(),
                seed: h,
                rot,
            });
        }
    }
}

/// Returns procedural grid-cell village plaza coordinates near `pos` across the infinite world.
pub fn procedural_village_centers_near(
    gen: &TerrainGenerator,
    pos: IVec3,
    radius_blocks: i32,
) -> Vec<IVec3> {
    let min_rx = floor_div(pos.x - radius_blocks, GRID_CELL);
    let max_rx = floor_div(pos.x + radius_blocks, GRID_CELL);
    let min_rz = floor_div(pos.z - radius_blocks, GRID_CELL);
    let max_rz = floor_div(pos.z + radius_blocks, GRID_CELL);

    let mut centers = Vec::new();
    let mut dummy_placements = Vec::new();
    for rz in min_rz..=max_rz {
        for rx in min_rx..=max_rx {
            generate_cell_structures(gen, rx, rz, &mut dummy_placements, &mut centers, None);
        }
    }
    centers
}

/// Locates nearest matching structure across starter manifest and procedural grid cells for `/locate structure`.
pub fn locate_nearest_structure(
    gen: &TerrainGenerator,
    manifest: Option<&StructureManifest>,
    origin: IVec3,
    query: &str,
) -> Option<(&'static str, IVec3)> {
    let q = query.trim().to_lowercase();
    let stripped = q.strip_prefix("minecraft:").unwrap_or(&q);
    let want_village = matches!(stripped, "village" | "마을" | "plaza");
    let want_keep = matches!(stripped, "keep" | "castle" | "stone_keep" | "fortress" | "성채");
    let want_pyramid = matches!(stripped, "pyramid" | "desert_pyramid" | "피라미드");
    let want_watchtower = matches!(stripped, "watchtower" | "tower" | "outpost" | "감시탑");
    let want_ember_gate = matches!(stripped, "ember_gate" | "rift" | "portal" | "nether_portal");
    let want_aether_gate = matches!(stripped, "aether_gate" | "sky_gate");
    let want_citadel = matches!(stripped, "citadel" | "ember_citadel" | "bastion");
    let want_pavilion = matches!(stripped, "pavilion" | "aether_pavilion" | "temple");

    let mut best: Option<(&'static str, IVec3, f64)> = None;
    let mut consider = |label: &'static str, pos: IVec3| {
        let d2 = ((pos.x - origin.x) as f64).powi(2) + ((pos.z - origin.z) as f64).powi(2);
        if best.is_none_or(|b| d2 < b.2) {
            best = Some((label, pos, d2));
        }
    };

    let matches_kind = |kind: StructureKind| -> Option<&'static str> {
        match kind {
            StructureKind::VillagePlaza | StructureKind::RiversideVillage if want_village => Some("Village"),
            StructureKind::StoneKeep if want_keep => Some("Stone Keep"),
            StructureKind::DesertPyramid if want_pyramid => Some("Desert Pyramid"),
            StructureKind::AlpineWatchtower if want_watchtower => Some("Alpine Watchtower"),
            StructureKind::EmberRiftGate if want_ember_gate => Some("Ember Rift Gate"),
            StructureKind::AetherSkyGate if want_aether_gate => Some("Aether Sky Gate"),
            StructureKind::EmberCitadel if want_citadel => Some("Ember Citadel"),
            StructureKind::AetherPavilion if want_pavilion => Some("Aether Pavilion"),
            _ => None,
        }
    };

    if let Some(m) = manifest {
        if want_village {
            for &vc in &m.village_centers {
                consider("Village", vc);
            }
        }
        for p in &m.placements {
            if let Some(lbl) = matches_kind(p.kind) {
                consider(lbl, p.anchor);
            }
        }
    }

    let r_cells = 4;
    let rx0 = floor_div(origin.x, GRID_CELL);
    let rz0 = floor_div(origin.z, GRID_CELL);
    let mut cell_places = Vec::new();
    let mut cell_villages = Vec::new();
    for rz in (rz0 - r_cells)..=(rz0 + r_cells) {
        for rx in (rx0 - r_cells)..=(rx0 + r_cells) {
            cell_places.clear();
            cell_villages.clear();
            generate_cell_structures(gen, rx, rz, &mut cell_places, &mut cell_villages, None);
            if want_village {
                for &vc in &cell_villages {
                    consider("Village", vc);
                }
            }
            for p in &cell_places {
                if let Some(lbl) = matches_kind(p.kind) {
                    consider(lbl, p.anchor);
                }
            }
        }
    }

    best.map(|(l, p, _)| (l, p))
}

struct BoxWriter<'a> {
    sec: &'a mut Section,
    ox: i32,
    oy: i32,
    oz: i32,
    ax: i32,
    ay: i32,
    az: i32,
    rot: u8,
}

impl<'a> BoxWriter<'a> {
    #[inline]
    fn rot_xz(&self, rx: i32, rz: i32) -> (i32, i32) {
        match self.rot & 3 {
            0 => (rx, rz),
            1 => (-rz, rx),
            2 => (-rx, -rz),
            _ => (rz, -rx),
        }
    }

    #[inline]
    fn set(&mut self, rx: i32, ry: i32, rz: i32, block: BlockId) {
        let (tx, tz) = self.rot_xz(rx, rz);
        let wx = self.ax + tx;
        let wy = self.ay + ry;
        let wz = self.az + tz;
        if wy < WORLD_MIN_Y + 1 || wy > WORLD_MAX_Y {
            return;
        }
        if wx >= self.ox
            && wx < self.ox + SECTION_SIZE_I32
            && wy >= self.oy
            && wy < self.oy + SECTION_SIZE_I32
            && wz >= self.oz
            && wz < self.oz + SECTION_SIZE_I32
        {
            self.sec.set(
                (wx - self.ox) as usize,
                (wy - self.oy) as usize,
                (wz - self.oz) as usize,
                block,
            );
        }
    }

    fn fill(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, block: BlockId) {
        let (ax0, az0) = self.rot_xz(x0, z0);
        let (ax1, az1) = self.rot_xz(x1, z1);
        let rx0 = ax0.min(ax1);
        let rx1 = ax0.max(ax1);
        let rz0 = az0.min(az1);
        let rz1 = az0.max(az1);

        let wx0 = (self.ax + rx0).max(self.ox);
        let wx1 = (self.ax + rx1).min(self.ox + SECTION_SIZE_I32 - 1);
        let wy0 = (self.ay + y0).max(self.oy).max(WORLD_MIN_Y + 1);
        let wy1 = (self.ay + y1).min(self.oy + SECTION_SIZE_I32 - 1).min(WORLD_MAX_Y);
        let wz0 = (self.az + rz0).max(self.oz);
        let wz1 = (self.az + rz1).min(self.oz + SECTION_SIZE_I32 - 1);
        if wx0 > wx1 || wy0 > wy1 || wz0 > wz1 {
            return;
        }
        for wy in wy0..=wy1 {
            for wz in wz0..=wz1 {
                for wx in wx0..=wx1 {
                    self.sec.set(
                        (wx - self.ox) as usize,
                        (wy - self.oy) as usize,
                        (wz - self.oz) as usize,
                        block,
                    );
                }
            }
        }
    }
}

fn stamp_village_plan(
    section: &mut Section,
    ox: i32,
    oy: i32,
    oz: i32,
    plan: &VillagePlan,
) {
    if plan.max_x < ox
        || plan.min_x >= ox + SECTION_SIZE_I32
        || plan.max_z < oz
        || plan.min_z >= oz + SECTION_SIZE_I32
    {
        return;
    }

    let pal = &plan.palette;

    // 1. Stamp organic road tiles, bridges, and roadside lanterns first
    for r in &plan.roads {
        if r.x < ox - 1 || r.x > ox + SECTION_SIZE_I32 || r.z < oz - 1 || r.z > oz + SECTION_SIZE_I32 {
            continue;
        }
        if r.y + 8 < oy || r.y - 6 >= oy + SECTION_SIZE_I32 {
            continue;
        }
        let mut rw = BoxWriter {
            sec: section,
            ox,
            oy,
            oz,
            ax: r.x,
            ay: r.y,
            az: r.z,
            rot: 0,
        };
        if r.is_bridge {
            rw.fill(0, -4, 0, 0, -1, 0, pal.trim);
            rw.set(0, 0, 0, pal.bridge);
            rw.fill(0, 1, 0, 0, 4, 0, block_id::AIR);
        } else {
            rw.fill(0, -2, 0, 0, -1, 0, pal.foundation);
            let surface_blk = if ((r.x * 7 + r.z * 11).rem_euclid(5)) == 0 {
                pal.road_edge
            } else {
                pal.road
            };
            rw.set(0, 0, 0, surface_blk);
            rw.fill(0, 1, 0, 0, 4, 0, block_id::AIR);
            if r.lamp {
                rw.set(0, 1, 0, pal.trim);
                rw.set(0, 2, 0, pal.trim);
                rw.set(0, 3, 0, pal.trim);
                rw.set(0, 4, 0, block_id::AMBER_LANTERN);
            }
        }
    }

    // 2. Stamp varied buildings oriented toward streets
    for b in &plan.buildings {
        let br = b.half_w.max(b.half_d) + 5;
        if b.anchor.x + br < ox
            || b.anchor.x - br >= ox + SECTION_SIZE_I32
            || b.anchor.z + br < oz
            || b.anchor.z - br >= oz + SECTION_SIZE_I32
            || b.anchor.y + 32 < oy
            || b.anchor.y - 16 >= oy + SECTION_SIZE_I32
        {
            continue;
        }
        let mut bw = BoxWriter {
            sec: section,
            ox,
            oy,
            oz,
            ax: b.anchor.x,
            ay: b.anchor.y,
            az: b.anchor.z,
            rot: b.rot,
        };
        build_village_building(&mut bw, b, pal);
    }
}

fn build_village_building(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let hw = b.half_w;
    let hd = b.half_d;
    let wh = b.wall_h;
    match b.kind {
        VillageBuildingKind::TownCenter => {
            w.fill(-5, -10, -5, 5, 0, 5, pal.foundation);
            w.fill(-5, 1, -5, 5, 9, 5, block_id::AIR);
            w.fill(-4, 0, -4, 4, 0, 4, pal.road);
            match b.roof_style {
                0 => {
                    // Cobblestone fountain well
                    w.fill(-2, 0, -2, 2, 1, 2, pal.foundation);
                    w.fill(-1, 1, -1, 1, 1, 1, block_id::WATER);
                    for &(px, pz) in &[(-2, -2), (2, -2), (-2, 2), (2, 2)] {
                        w.fill(px, 2, pz, px, 3, pz, pal.trim);
                    }
                    w.fill(-2, 4, -2, 2, 4, 2, pal.roof_main);
                    w.set(0, 5, 0, pal.roof_accent);
                    w.set(0, 3, 0, block_id::AMBER_LANTERN);
                }
                1 => {
                    // Plaza tree monument
                    w.fill(-2, 0, -2, 2, 1, 2, pal.road_edge);
                    w.fill(0, 1, 0, 0, 5, 0, pal.trim);
                    w.fill(-2, 5, -2, 2, 6, 2, if pal.kind == VillagePaletteKind::Cherry { block_id::CHERRY_LEAVES } else { block_id::LEAVES });
                    w.set(2, 2, 0, block_id::AMBER_LANTERN);
                    w.set(-2, 2, 0, block_id::AMBER_LANTERN);
                }
                2 => {
                    // Sunlit stone obelisk shrine
                    w.fill(-2, 0, -2, 2, 1, 2, pal.foundation);
                    w.fill(-1, 1, -1, 1, 2, 1, block_id::LIMESTONE);
                    w.fill(0, 3, 0, 0, 6, 0, block_id::SUN_TILE);
                    w.set(0, 7, 0, block_id::GLOW_CRYSTAL);
                    for &(px, pz) in &[(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                        w.set(px, 1, pz, block_id::AMBER_LANTERN);
                    }
                }
                _ => {
                    // Open market gazebo
                    for &(px, pz) in &[(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                        w.fill(px, 1, pz, px, 4, pz, pal.trim);
                    }
                    w.fill(-3, 5, -3, 3, 5, 3, pal.roof_accent);
                    w.fill(-1, 6, -1, 1, 6, 1, pal.roof_main);
                    w.set(0, 4, 0, block_id::AMBER_LANTERN);
                }
            }
        }
        VillageBuildingKind::Cottage => {
            w.fill(-hw - 1, -12, -hd - 1, hw + 1, 0, hd + 1, pal.foundation);
            w.fill(-hw - 1, 1, -hd - 1, hw + 1, wh + 6, hd + 1, block_id::AIR);
            for y in 1..=wh {
                for rz in -hd..=hd {
                    for rx in -hw..=hw {
                        let on_x = rx.abs() == hw;
                        let on_z = rz.abs() == hd;
                        if on_x && on_z {
                            w.set(rx, y, rz, pal.trim);
                        } else if on_x || on_z {
                            let is_door = rz == hd && rx == 0 && y <= 2;
                            let is_win = y == 2 && ((on_x && rz == 0) || (on_z && rz == -hd && rx == 0));
                            let mat = if is_door {
                                block_id::AIR
                            } else if is_win {
                                block_id::CLEAR_GLASS
                            } else {
                                pal.wall
                            };
                            w.set(rx, y, rz, mat);
                        }
                    }
                }
            }
            if pal.kind == VillagePaletteKind::Desert {
                w.fill(-hw, wh + 1, -hd, hw, wh + 1, hd, pal.roof_main);
                for z in -hd..=hd {
                    for x in -hw..=hw {
                        if (x.abs() == hw || z.abs() == hd) && (x + z).rem_euclid(2) == 0 {
                            w.set(x, wh + 2, z, pal.roof_accent);
                        }
                    }
                }
            } else if b.roof_style == 0 {
                // Hip/pyramid roof
                let steps = hw.min(hd) + 1;
                for s in 0..=steps {
                    let rx = (hw + 1 - s).max(0);
                    let rz = (hd + 1 - s).max(0);
                    w.fill(-rx, wh + 1 + s, -rz, rx, wh + 1 + s, rz, if s % 2 == 0 { pal.roof_main } else { pal.roof_accent });
                }
            } else {
                // Gable pitched roof
                for s in 0..=hw {
                    let mat = if b.roof_style == 2 && s % 2 == 1 { pal.roof_accent } else { pal.roof_main };
                    w.fill(-hw - 1 + s, wh + 1 + s, -hd - 1, hw + 1 - s, wh + 1 + s, hd + 1, mat);
                }
            }
            if b.seed % 3 != 0 && pal.kind != VillagePaletteKind::Desert {
                w.fill(-hw + 1, 1, -hd + 1, -hw + 1, wh + hw + 2, -hd + 1, pal.foundation);
            }
            w.set(0, wh, 0, block_id::AMBER_LANTERN);
            w.set(1, 2, hd + 1, block_id::AMBER_LANTERN);
        }
        VillageBuildingKind::LHall => {
            w.fill(-hw - 1, -12, -hd - 1, hw + 1, 0, hd + 1, pal.foundation);
            w.fill(-hw - 1, 1, -hd - 1, hw + 1, wh + 7, hd + 1, block_id::AIR);
            // Main wing (-hw..=hw, -hd..=0) + side wing (-hw..=1, 0..=hd)
            for y in 1..=wh {
                for rz in -hd..=hd {
                    for rx in -hw..=hw {
                        let in_a = rz <= 0;
                        let in_b = rx <= 1 && rz >= 0;
                        if !in_a && !in_b {
                            continue;
                        }
                        let edge = (in_a && (rx.abs() == hw || rz == -hd || (rz == 0 && rx > 1)))
                            || (in_b && (rx == -hw || rx == 1 || rz == hd));
                        if edge {
                            let door = rz == 0 && rx == 2 && y <= 2;
                            let win = y == 2 && !door && (rx == 0 || rz == -hd / 2);
                            let corner = (rx.abs() == hw && rz == -hd) || (rx == -hw && rz == hd) || (rx == 1 && rz == hd);
                            w.set(rx, y, rz, if door { block_id::AIR } else if win { block_id::CLEAR_GLASS } else if corner { pal.trim } else { pal.wall });
                        }
                    }
                }
            }
            for s in 0..=hd / 2 + 1 {
                w.fill(-hw - 1, wh + 1 + s, -hd - 1 + s, hw + 1, wh + 1 + s, (1 - s).max(-hd), pal.roof_accent);
            }
            for s in 0..=3 {
                w.fill(-hw - 1 + s, wh + 1 + s, 0, 2 - s, wh + 1 + s, hd + 1, pal.roof_main);
            }
            w.set(2, 2, 1, block_id::AMBER_LANTERN);
            w.set(-2, 3, -1, block_id::AMBER_LANTERN);
        }
        VillageBuildingKind::Blacksmith => {
            w.fill(-hw, -12, -hd, hw, 0, hd, pal.foundation);
            w.fill(-hw, 1, -hd, hw, wh + 5, hd, block_id::AIR);
            // Open stone porch on +Z front, stone forge bay on -X/-Z
            w.fill(-hw, 1, -hd, hw, wh, -hd, pal.foundation);
            w.fill(-hw, 1, -hd, -hw, wh, hd, pal.foundation);
            w.fill(hw, 1, -hd, hw, wh, hd, pal.wall);
            for y in 1..=wh {
                for rx in -hw..=hw {
                    if rx == 0 && y <= 2 {
                        continue;
                    }
                    if rx.abs() == hw {
                        w.set(rx, y, hd, pal.trim);
                    }
                }
            }
            w.fill(-hw - 1, wh + 1, -hd - 1, hw + 1, wh + 1, hd + 1, pal.foundation);
            // Glowing lava forge & stone chimney
            w.fill(-hw + 1, 0, -hd + 1, -hw + 2, 1, -hd + 2, block_id::STONE);
            w.set(-hw + 1, 1, -hd + 1, block_id::LAVA);
            w.fill(-hw + 1, 2, -hd + 1, -hw + 1, wh + 4, -hd + 1, block_id::COBBLESTONE);
            w.set(1, 1, 1, block_id::DEEPSLATE); // Anvil stand
            w.set(2, 3, hd, block_id::AMBER_LANTERN);
        }
        VillageBuildingKind::MarketHall => {
            w.fill(-hw, -12, -hd, hw, 0, hd, pal.foundation);
            w.fill(-hw, 1, -hd, hw, wh + 5, hd, block_id::AIR);
            for y in 1..=wh {
                for rz in -hd..=hd {
                    for rx in -hw..=hw {
                        let rim = rx.abs() == hw || rz.abs() == hd;
                        if rim {
                            let corner = rx.abs() == hw && rz.abs() == hd;
                            let door = y <= 2 && rx.abs() <= 1 && rz == hd;
                            let stall = y == 2 && !corner && !door;
                            if door {
                                w.set(rx, y, rz, block_id::AIR);
                            } else if stall {
                                w.set(rx, y, rz, block_id::CLEAR_GLASS);
                            } else if corner {
                                w.set(rx, y, rz, pal.trim);
                            } else {
                                w.set(rx, y, rz, pal.wall);
                            }
                        }
                    }
                }
            }
            for step in 0..=hd + 1 {
                let mat = if step % 2 == 0 { pal.roof_accent } else { pal.roof_main };
                w.fill(-hw - 1, wh + 1 + step, -hd - 1 + step, hw + 1, wh + 1 + step, hd + 1 - step, mat);
            }
            w.set(0, 3, 0, block_id::AMBER_LANTERN);
            w.set(-2, 3, hd + 1, block_id::AMBER_LANTERN);
        }
        VillageBuildingKind::FarmPlot => {
            w.fill(-hw, -8, -hd, hw, 0, hd, block_id::DIRT);
            w.fill(-hw, 1, -hd, hw, 4, hd, block_id::AIR);
            for z in -hd..=hd {
                for x in -hw..=hw {
                    if x.abs() == hw || z.abs() == hd {
                        let gate = z == hd && x == 0;
                        w.set(x, 0, z, pal.trim);
                        if !gate && (x.abs() == hw && z.abs() == hd) {
                            w.set(x, 1, z, pal.trim);
                            w.set(x, 2, z, block_id::AMBER_LANTERN);
                        }
                    } else if x == 0 {
                        w.set(x, 0, z, block_id::WATER);
                    } else {
                        w.set(x, 0, z, block_id::MOSS_BLOCK);
                        if (x + z).rem_euclid(3) == 0 {
                            w.set(x, 1, z, block_id::TALL_GRASS);
                        } else if (x + z).rem_euclid(5) == 1 {
                            w.set(x, 1, z, block_id::WILDFLOWER_GOLD);
                        }
                    }
                }
            }
        }
        VillageBuildingKind::BarnStable => {
            w.fill(-hw, -12, -hd, hw, 0, hd, pal.foundation);
            w.fill(-hw, 1, -hd, hw, wh + 6, hd, block_id::AIR);
            for &(px, pz) in &[(-hw, -hd), (hw, -hd), (-hw, hd), (hw, hd)] {
                w.fill(px, 1, pz, px, wh, pz, pal.trim);
            }
            w.fill(-hw, 1, -hd, hw, wh, -hd, pal.wall);
            w.fill(-hw, 1, -hd, -hw, 2, hd, pal.trim);
            w.fill(hw, 1, -hd, hw, 2, hd, pal.trim);
            for s in 0..=hw {
                w.fill(-hw - 1 + s, wh + 1 + s, -hd - 1, hw + 1 - s, wh + 1 + s, hd + 1, pal.roof_main);
            }
            w.fill(-2, 1, -2, -1, 2, -1, block_id::SUN_TILE);
            w.set(0, 3, hd, block_id::AMBER_LANTERN);
        }
        VillageBuildingKind::Belltower => {
            w.fill(-3, -12, -3, 3, 0, 3, pal.foundation);
            w.fill(-3, 1, -3, 3, wh + 8, 3, block_id::AIR);
            for y in 1..=wh {
                for rz in -2..=2_i32 {
                    for rx in -2..=2_i32 {
                        let rim = rx.abs() == 2 || rz.abs() == 2;
                        if rim {
                            let corner = rx.abs() == 2 && rz.abs() == 2;
                            let door = y <= 2 && rx == 0 && rz == 2;
                            let win = !door && y % 4 == 2 && (rx == 0 || rz == 0);
                            let mat = if door || win {
                                block_id::AIR
                            } else if corner {
                                pal.trim
                            } else if y % 4 == 0 {
                                pal.foundation
                            } else {
                                block_id::STONE
                            };
                            w.set(rx, y, rz, mat);
                        }
                    }
                }
            }
            let by = wh + 1;
            for &(px, pz) in &[(-2, -2), (2, -2), (-2, 2), (2, 2)] {
                w.fill(px, by, pz, px, by + 2, pz, pal.trim);
            }
            w.set(0, by + 1, 0, block_id::SUN_TILE);
            w.set(0, by, 0, block_id::AMBER_LANTERN);
            w.fill(-3, by + 3, -3, 3, by + 3, 3, pal.roof_main);
            w.fill(-2, by + 4, -2, 2, by + 4, 2, pal.roof_accent);
            w.fill(-1, by + 5, -1, 1, by + 5, 1, pal.roof_main);
            w.set(0, by + 6, 0, block_id::GLOW_CRYSTAL);
        }
        VillageBuildingKind::Windmill => {
            w.fill(-4, -12, -4, 4, 0, 4, pal.foundation);
            w.fill(-4, 1, -4, 4, wh + 8, 7, block_id::AIR);
            for y in 1..=wh {
                let r: i32 = if y <= wh / 2 { 3 } else { 2 };
                for rz in -r..=r {
                    for rx in -r..=r {
                        let rim = rx.abs() == r || rz.abs() == r;
                        if rim {
                            let door = y <= 2 && rx == 0 && rz == r;
                            if door {
                                w.set(rx, y, rz, block_id::AIR);
                            } else {
                                let mat = if y <= 3 {
                                    pal.foundation
                                } else if rx.abs() == r && rz.abs() == r {
                                    pal.trim
                                } else {
                                    pal.wall
                                };
                                w.set(rx, y, rz, mat);
                            }
                        }
                    }
                }
            }
            w.fill(-2, wh + 1, -2, 2, wh + 1, 2, pal.roof_main);
            w.fill(-1, wh + 2, -1, 1, wh + 2, 1, pal.roof_accent);
            let sy = wh - 1;
            w.fill(0, sy, 2, 0, sy, 5, pal.trim);
            for k in -5_i32..=5_i32 {
                if k != 0 {
                    w.set(0, sy + k, 4, pal.trim);
                    w.set(1, sy + k, 4, block_id::PRISM_TILE);
                    w.set(k, sy, 4, pal.trim);
                    w.set(k, sy + 1, 4, block_id::PRISM_TILE);
                }
            }
            w.set(0, 3, 4, block_id::AMBER_LANTERN);
        }
    }
}

fn build_structure(w: &mut BoxWriter<'_>, st: &StructurePlacement) {
    let seed = st.seed;
    match st.kind {
        StructureKind::StoneKeep => {
            let r = 9 + ((seed & 0x3) as i32) * 2; // 9, 11, 13
            let wh = 6 + (((seed >> 2) & 0x3) as i32); // 6..9
            let breach = (seed >> 5) % 3 == 0;
            w.fill(-r - 1, -14, -r - 1, r + 1, 0, r + 1, block_id::STONE);
            w.fill(-r, 1, -r, r, wh + 8, r, block_id::AIR);
            for y in 1..=wh {
                for z in -r..=r {
                    for x in -r..=r {
                        let rim = x.abs() == r || z.abs() == r;
                        if rim {
                            let gate = z == r && x.abs() <= 2 && y <= 4;
                            let ruined = breach && x == -r && z.abs() <= 2 && y >= 3;
                            if gate || ruined {
                                w.set(x, y, z, block_id::AIR);
                            } else if y == wh && (x + z).rem_euclid(2) == 0 {
                                w.set(x, y, z, block_id::AIR);
                            } else if y % 3 == 0 {
                                w.set(x, y, z, block_id::MOSS_BRICK);
                            } else {
                                w.set(x, y, z, block_id::COBBLESTONE);
                            }
                        }
                    }
                }
            }
            let corners = [(-r, -r), (r, -r), (-r, r), (r, r)];
            for (ci, &(tx, tz)) in corners.iter().enumerate() {
                if (seed >> (8 + ci)) % 5 == 0 && ci < 2 {
                    continue; // Asymmetric tower omission for variety
                }
                let th = wh + 3 + (((seed >> (12 + ci * 2)) & 0x3) as i32);
                w.fill(tx - 2, -12, tz - 2, tx + 2, th, tz + 2, block_id::STONE);
                w.fill(tx - 1, 1, tz - 1, tx + 1, th, tz + 1, block_id::AIR);
                w.fill(tx - 2, th, tz - 2, tx + 2, th, tz + 2, block_id::MOSS_BRICK);
                w.set(tx, th + 1, tz, block_id::AMBER_LANTERN);
            }
            let kh = wh + 2;
            w.fill(-4, 0, -4, 4, kh, 4, block_id::COBBLESTONE);
            w.fill(-3, 1, -3, 3, kh - 1, 3, block_id::AIR);
            w.fill(0, 1, 4, 0, 3, 4, block_id::AIR);
            w.set(0, 4, 0, if seed % 2 == 0 { block_id::GLOW_CRYSTAL } else { block_id::AMBER_LANTERN });
            w.set(-3, 3, 5, block_id::AMBER_LANTERN);
            w.set(3, 3, 5, block_id::AMBER_LANTERN);
        }
        StructureKind::DesertPyramid => {
            let layers = 6 + ((seed & 0x1) as i32) * 2; // 6 or 8
            let accent = if (seed >> 2) % 2 == 0 {
                block_id::TERRACOTTA_OCHRE
            } else {
                block_id::TERRACOTTA_RED
            };
            w.fill(-layers - 2, -10, -layers - 2, layers + 2, 0, layers + 2, block_id::SANDSTONE);
            for layer in 0..=layers {
                let r = layers - layer + 1;
                let mat = if layer % 2 == 1 { accent } else { block_id::SANDSTONE };
                w.fill(-r, 1 + layer, -r, r, 1 + layer, r, mat);
            }
            w.fill(-3, 1, -3, 3, 4, 3, block_id::AIR);
            w.fill(0, 1, 4, 0, 2, layers + 2, block_id::AIR);
            if (seed >> 4) % 2 == 0 {
                // Twin sandstone entrance obelisks
                for &ox in &[-3_i32, 3] {
                    w.fill(ox, 1, layers + 2, ox, 4, layers + 2, block_id::SANDSTONE);
                    w.set(ox, 5, layers + 2, block_id::SUN_TILE);
                }
            }
            w.set(0, 1, 0, block_id::SUN_TILE);
            w.set(0, 2, 0, block_id::GLOW_CRYSTAL);
            w.set(-2, 2, -2, block_id::AMBER_LANTERN);
            w.set(2, 2, -2, block_id::AMBER_LANTERN);
        }
        StructureKind::AlpineWatchtower => {
            let h = 9 + ((seed & 0x3) as i32) * 2; // 9..=15
            let pitched = (seed >> 3) % 2 == 0;
            w.fill(-4, -10, -4, 4, 0, 4, block_id::COBBLESTONE);
            w.fill(-3, 1, -3, 3, h + 6, 3, block_id::AIR);
            for y in 1..=h {
                for rz in -2..=2_i32 {
                    for rx in -2..=2_i32 {
                        let rim = rx.abs() == 2 || rz.abs() == 2;
                        if rim {
                            let door = y <= 2 && rx == 0 && rz == 2;
                            let mat = if door {
                                block_id::AIR
                            } else if y % 3 == 0 {
                                block_id::MOSS_BRICK
                            } else {
                                block_id::LIMESTONE
                            };
                            w.set(rx, y, rz, mat);
                        }
                    }
                }
            }
            w.fill(-3, h, -3, 3, h, 3, block_id::OAK_PLANKS);
            if pitched {
                for step in 0..=3 {
                    w.fill(-3 + step, h + 1 + step, -3 + step, 3 - step, h + 1 + step, 3 - step, block_id::PINE_LOG);
                }
                w.set(0, h + 5, 0, block_id::AMBER_LANTERN);
            } else {
                for &(bx, bz) in &[(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                    w.set(bx, h + 1, bz, block_id::COBBLESTONE);
                }
                w.set(0, h + 1, 0, block_id::AMBER_LANTERN);
            }
            if (seed >> 5) % 2 == 0 {
                // Attached supply annex on -X
                w.fill(-6, -8, -2, -3, 0, 2, block_id::COBBLESTONE);
                w.fill(-6, 1, -2, -3, 3, 2, block_id::OAK_PLANKS);
                w.fill(-5, 1, -1, -4, 2, 1, block_id::AIR);
                w.set(-4, 1, 2, block_id::AIR);
                w.set(-4, 2, 2, block_id::AIR);
            }
        }
        StructureKind::EmberRiftGate => {
            w.fill(-4, -10, -4, 4, 0, 4, block_id::BASALT);
            w.fill(-3, 1, -3, 3, 7, 3, block_id::AIR);
            for y in 1..=6 {
                w.set(-2, y, 0, block_id::OBSIDIAN);
                w.set(2, y, 0, block_id::OBSIDIAN);
            }
            for x in -2..=2 {
                w.set(x, 1, 0, block_id::OBSIDIAN);
                w.set(x, 6, 0, block_id::OBSIDIAN);
            }
            w.fill(-1, 2, 0, 1, 5, 0, block_id::RIFT_PORTAL);
            w.set(-3, 1, 2, block_id::MAGMA);
            w.set(3, 1, 2, block_id::MAGMA);
            w.set(-3, 1, -2, block_id::AMBER_LANTERN);
            if seed % 2 == 0 {
                w.fill(3, 1, -2, 3, 4, -2, block_id::BASALT);
                w.set(3, 5, -2, block_id::AMBER_LANTERN);
            } else {
                w.set(3, 1, -2, block_id::AMBER_LANTERN);
            }
        }
        StructureKind::AetherSkyGate => {
            w.fill(-4, -10, -4, 4, 0, 4, block_id::CLOUDSTONE);
            w.fill(-3, 1, -3, 3, 7, 3, block_id::AIR);
            for y in 1..=6 {
                w.set(-2, y, 0, block_id::MOONSTONE);
                w.set(2, y, 0, block_id::MOONSTONE);
            }
            for x in -2..=2 {
                w.set(x, 1, 0, block_id::CLOUDSTONE);
                w.set(x, 6, 0, block_id::MOONSTONE);
            }
            w.fill(-1, 2, 0, 1, 5, 0, block_id::AETHER_PORTAL);
            w.set(-3, 1, 2, block_id::STAR_GLASS);
            w.set(3, 1, 2, block_id::STAR_GLASS);
            if seed % 2 == 0 {
                w.fill(-4, 1, 0, -4, 4, 0, block_id::CLOUDSTONE);
                w.set(-4, 5, 0, block_id::GLOW_CRYSTAL);
            }
        }
        StructureKind::EmberCitadel => {
            let r = 6 + ((seed & 0x3) as i32); // 6..9
            let spire_h = 8 + (((seed >> 3) & 0x3) as i32); // 8..11
            w.fill(-r, -10, -r, r, 0, r, block_id::BASALT);
            w.fill(-r + 1, 1, -r + 1, r - 1, spire_h + 4, r - 1, block_id::AIR);
            for (i, &(px, pz)) in [(-r + 1, -r + 1), (r - 1, -r + 1), (-r + 1, r - 1), (r - 1, r - 1)]
                .iter()
                .enumerate()
            {
                let h_here = spire_h + ((i as i32 + (seed as i32 & 1)) % 3);
                w.fill(px, 1, pz, px, h_here, pz, block_id::OBSIDIAN);
                w.set(px, h_here + 1, pz, block_id::AMBER_LANTERN);
            }
            w.fill(-r + 1, spire_h - 1, -r + 1, r - 1, spire_h - 1, r - 1, block_id::BASALT);
            w.fill(-2, 0, -2, 2, 0, 2, if seed % 2 == 0 { block_id::LAVA } else { block_id::MAGMA });
            w.set(0, 1, 0, block_id::SUN_TILE);
            w.set(0, 2, 0, block_id::GLOW_CRYSTAL);
        }
        StructureKind::AetherPavilion => {
            let r = 4 + ((seed & 0x1) as i32) * 2; // 4 or 6
            let ph = 5 + (((seed >> 2) & 0x1) as i32) * 2; // 5 or 7
            w.fill(-r - 1, -8, -r - 1, r + 1, 0, r + 1, block_id::CLOUDSTONE);
            w.fill(-r, 1, -r, r, ph + 5, r, block_id::AIR);
            for &(px, pz) in &[(-r, -r), (r, -r), (-r, r), (r, r)] {
                w.fill(px, 1, pz, px, ph, pz, block_id::CLOUDSTONE);
            }
            w.fill(-r, ph + 1, -r, r, ph + 1, r, block_id::MOONSTONE);
            w.fill(-r + 2, ph + 2, -r + 2, r - 2, ph + 2, r - 2, block_id::STAR_GLASS);
            if seed % 2 == 0 {
                w.set(0, ph + 3, 0, block_id::GLOW_CRYSTAL);
            }
            w.set(0, 1, 0, block_id::PRISM_TILE);
            w.set(0, 2, 0, block_id::GLOW_CRYSTAL);
        }
        StructureKind::VillagePlaza
        | StructureKind::RiversideVillage
        | StructureKind::VillageBelltower
        | StructureKind::VillageWindmill
        | StructureKind::VillageMarketHall
        | StructureKind::VillageCottage
        | StructureKind::VillageFarm => {}
    }
}

pub fn apply_structures_to_section(section: &mut Section, manifest: &StructureManifest) {
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;

    for vp in &manifest.village_plans {
        stamp_village_plan(section, ox, oy, oz, vp);
    }

    for st in &manifest.placements {
        if matches!(
            st.kind,
            StructureKind::VillagePlaza
                | StructureKind::RiversideVillage
                | StructureKind::VillageBelltower
                | StructureKind::VillageWindmill
                | StructureKind::VillageMarketHall
                | StructureKind::VillageCottage
                | StructureKind::VillageFarm
        ) {
            continue;
        }
        let r = st.radius + 4;
        if st.anchor.x + r < ox
            || st.anchor.x - r >= ox + SECTION_SIZE_I32
            || st.anchor.z + r < oz
            || st.anchor.z - r >= oz + SECTION_SIZE_I32
            || st.anchor.y + 34 < oy
            || st.anchor.y - 16 >= oy + SECTION_SIZE_I32
        {
            continue;
        }
        let mut w = BoxWriter {
            sec: section,
            ox,
            oy,
            oz,
            ax: st.anchor.x,
            ay: st.anchor.y,
            az: st.anchor.z,
            rot: st.rot,
        };
        build_structure(&mut w, st);
    }
}

/// Infinite grid-cell procedural villages, castles, pyramids, and temples stamped seamlessly anywhere in the world.
pub fn apply_procedural_grid_structures(section: &mut Section, gen: &TerrainGenerator) {
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;

    let min_rx = floor_div(ox - 72, GRID_CELL);
    let max_rx = floor_div(ox + SECTION_SIZE_I32 + 72, GRID_CELL);
    let min_rz = floor_div(oz - 72, GRID_CELL);
    let max_rz = floor_div(oz + SECTION_SIZE_I32 + 72, GRID_CELL);

    let mut placements = Vec::new();
    let mut dummy_centers = Vec::new();
    let mut village_plans = Vec::new();
    for rz in min_rz..=max_rz {
        for rx in min_rx..=max_rx {
            generate_cell_structures(
                gen,
                rx,
                rz,
                &mut placements,
                &mut dummy_centers,
                Some(&mut village_plans),
            );
        }
    }

    for vp in &village_plans {
        stamp_village_plan(section, ox, oy, oz, vp);
    }

    for st in &placements {
        let r = st.radius + 4;
        if st.anchor.x + r < ox
            || st.anchor.x - r >= ox + SECTION_SIZE_I32
            || st.anchor.z + r < oz
            || st.anchor.z - r >= oz + SECTION_SIZE_I32
            || st.anchor.y + 34 < oy
            || st.anchor.y - 16 >= oy + SECTION_SIZE_I32
        {
            continue;
        }
        let mut w = BoxWriter {
            sec: section,
            ox,
            oy,
            oz,
            ax: st.anchor.x,
            ay: st.anchor.y,
            az: st.anchor.z,
            rot: st.rot,
        };
        build_structure(&mut w, st);
    }
}
