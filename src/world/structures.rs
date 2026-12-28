use crate::world::block::block_id;
use crate::world::dimension::DimensionId;
use crate::world::terrain::{hash64, Biome, CityRule, TerrainGenerator, TerrainPreset};
use crate::world::trees::TREE_REACH;
use crate::world::types::{
    floor_div, BlockId, IVec3, Section, SectionCoord, SEA_LEVEL, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

mod conservatory;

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
    /// Hidden underground room with treasure, no entrance (dig or follow the compass).
    BuriedVault = 14,
    /// Modern city on a 9×9 lot grid (see `world::city`).
    City = 15,
    Conservatory = 16,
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
            StructureKind::BuriedVault => 7,
            StructureKind::Conservatory => 19,
            StructureKind::City => crate::world::city::CITY_HALF + crate::world::city::VERGE,
        }
    }

    /// Blocks below and above the anchor a structure may write.
    #[inline]
    pub const fn vertical_reach(self) -> (i32, i32) {
        match self {
            StructureKind::City => (crate::world::city::FOUNDATION_DEPTH, crate::world::city::CLEAR_HEIGHT + 1),
            _ => (16, 34),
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
const GRID_STRUCTURE_RADIUS: i32 = 72;

fn rotate_xz(x: i32, z: i32, rot: u8) -> (i32, i32) {
    match rot & 3 {
        0 => (x, z),
        1 => (-z, x),
        2 => (-x, -z),
        _ => (z, -x),
    }
}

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
        3 // +X
    } else {
        1 // -X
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
    let col = gen.generated_column(cx, cz);
    let center_y = gen.overworld_surface(cx, cz, col).max(SEA_LEVEL + 2);
    let palette = VillagePalette::from_biome(col.biome);
    let center = IVec3::new(cx, center_y, cz);

    let mut occupied: Vec<(i32, i32, i32, i32)> = Vec::new();
    let mut road_cells: FxHashMap<(i32, i32), i32> = FxHashMap::default();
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
            road_cells.insert((x, z), center_y);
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
        let mut prev_x = px.round() as i32;
        let mut prev_z = pz.round() as i32;
        for step in 1..=max_steps {
            if step % 6 == 0 {
                let bend = (rng_unit(v_seed, salt_base + step as u64) - 0.5) * 0.58;
                heading += bend;
            }
            px += heading.cos();
            pz += heading.sin();
            let ix = px.round() as i32;
            let iz = pz.round() as i32;
            let road_surface = gen.surface_height(ix, iz).max(SEA_LEVEL + 1);
            let road_y = road_cells.get(&(ix, iz)).copied()
                .unwrap_or(road_surface.clamp(prev_y - 1, prev_y + 1));
            if (road_y - prev_y).abs() > 1 || (road_surface - road_y).abs() > 4 {
                break;
            }

            let (nx, nz) = front_vector(rot_dir(-heading.sin(), heading.cos()));
            let is_bridge = gen.surface_height(ix, iz) < SEA_LEVEL;
            let corner = if ix != prev_x && iz != prev_z {
                let open_corner = [(ix, prev_z), (prev_x, iz)].into_iter().find(|pos| {
                    road_cells.get(pos).is_none_or(|&y| {
                        (y - prev_y).abs() <= 1 && (y - road_y).abs() <= 1
                    })
                });
                let Some(corner) = open_corner else { break };
                Some(corner)
            } else {
                None
            };
            let mut stamp_tile = |x, z, y, lamp| {
                if let std::collections::hash_map::Entry::Vacant(entry) = road_cells.entry((x, z)) {
                    let ground = gen.surface_height(x, z);
                    let is_bridge = ground < SEA_LEVEL;
                    entry.insert(y);
                    roads.push(VillageRoadPoint {
                        x,
                        y,
                        z,
                        is_bridge,
                        lamp: lamp && !is_bridge,
                    });
                }
            };
            if let Some((x, z)) = corner {
                stamp_tile(x, z, prev_y, false);
            }
            stamp_tile(ix, iz, road_y, false);
            for w in [-1, 1] {
                stamp_tile(ix + nx * w, iz + nz * w, road_y, w == 1 && step % 9 == 4);
            }
            (prev_x, prev_y, prev_z) = (ix, road_y, iz);

            if let Some(mids) = mid_out.as_deref_mut() {
                if step == 14 || step == 24 {
                    mids.push((ix, iz, heading, road_y));
                }
            }
            if !is_bridge && step >= 6 && step % 5 == 1 {
                let side_sign = if ((step / 5) + salt_base as i32) % 2 == 0 { 1 } else { -1 };
                let perp_dx = nx * side_sign;
                let perp_dz = nz * side_sign;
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
            cx as f64 + heading.cos() * 4.0,
            cz as f64 + heading.sin() * 4.0,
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
    let fits_parcel = |(x0, z0, x1, z1): (i32, i32, i32, i32),
                       occupied: &[(i32, i32, i32, i32)],
                       road_cells: &FxHashMap<(i32, i32), i32>| {
        for &(ox0, oz0, ox1, oz1) in occupied {
            if x0 <= ox1 && x1 >= ox0 && z0 <= oz1 && z1 >= oz0 {
                return false;
            }
        }
        for z in z0..=z1 {
            for x in x0..=x1 {
                if road_cells.contains_key(&(x, z)) {
                    return false;
                }
            }
        }
        true
    };

    // 2. Place varied buildings along organic road slots
    let mut has_belltower = false;
    let mut has_windmill = false;
    let mut has_field = false;
    let target_buildings = 8 + (hash64(v_seed ^ 0x7D) % 5) as usize; // 8..=12

    // Pass A: try road-side slots; if ensure_landmarks is set and some landmark missed due to terrain, run Pass B fallback ring
    let mut all_slots = building_slots;
    if ensure_landmarks {
        for road in roads.iter().filter(|r| !r.is_bridge).step_by(3) {
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                all_slots.push((road.x, road.z, dx, dz, 0));
            }
        }
    }

    for (si, &(rx, rz, pdx, pdz, _step)) in all_slots.iter().enumerate() {
        let complete = buildings.len() >= target_buildings;
        if complete && (!ensure_landmarks || (has_belltower && has_windmill && has_field)) {
            break;
        }
        let b_seed = hash64(v_seed ^ (si as u64).wrapping_mul(0xbf58476d1ce4e5b9) ^ 0x4C);
        let roll = rng_unit(b_seed, 11);

        let kind = if !has_belltower && (ensure_landmarks || (roll < 0.16 && si >= 1)) {
            VillageBuildingKind::Belltower
        } else if !has_windmill && (ensure_landmarks || (roll < 0.28 && si >= 2)) {
            VillageBuildingKind::Windmill
        } else if ensure_landmarks && complete && !has_field {
            // Use a spare roadside parcel without displacing any existing houses.
            VillageBuildingKind::FarmPlot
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
        // Include the windmill's sails and the full area that stamping clears.
        let (left, back, right, front) = match kind {
            VillageBuildingKind::Windmill => (-5, -4, 5, 7),
            _ => (-hw - 1, -hd - 1, hw + 1, hd + 1),
        };
        let offset = front + 4;
        let ax = rx + pdx * offset;
        let az = rz + pdz * offset;
        let (x0, z0) = rotate_xz(left, back, rot);
        let (x1, z1) = rotate_xz(right, front, rot);
        let bounds = (ax + x0.min(x1), az + z0.min(z1), ax + x0.max(x1), az + z0.max(z1));
        if !fits_parcel(bounds, &occupied, &road_cells) {
            continue;
        }

        let c_surf = gen.surface_height(ax, az);
        if c_surf < SEA_LEVEL - 1 {
            continue;
        }
        let h_span = [
            c_surf,
            gen.surface_height(bounds.0, bounds.1),
            gen.surface_height(bounds.0, bounds.3),
            gen.surface_height(bounds.2, bounds.1),
            gen.surface_height(bounds.2, bounds.3),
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
        let by = c_surf.max(SEA_LEVEL + 1);
        let end_distance = (front + 1..=offset).find(|&d| {
            road_cells.contains_key(&(ax - pdx * d, az - pdz * d))
        }).unwrap_or(offset);
        let street_y = road_cells[&(ax - pdx * end_distance, az - pdz * end_distance)];
        let approach_len = end_distance - front;
        if (by - street_y).abs() > approach_len || (front + 1..end_distance).any(|d| {
            let x = ax - pdx * d;
            let z = az - pdz * d;
            occupied.iter().any(|&(x0, z0, x1, z1)| {
                (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
            })
        }) {
            continue;
        }

        if kind == VillageBuildingKind::Belltower {
            has_belltower = true;
        } else if kind == VillageBuildingKind::Windmill {
            has_windmill = true;
        } else if kind == VillageBuildingKind::FarmPlot {
            has_field = true;
        }

        occupied.push(bounds);

        for d in front + 1..end_distance {
            let x = ax - pdx * d;
            let z = az - pdz * d;
            let y = by + ((street_y - by) * (d - front)) / approach_len;
            road_cells.insert((x, z), y);
            roads.push(VillageRoadPoint {
                x, y, z,
                is_bridge: gen.surface_height(x, z) < SEA_LEVEL,
                lamp: false,
            });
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

type VillageCacheKey = (u64, TerrainPreset, CityRule, u64, i32, i32);
static VILLAGE_CACHE: OnceLock<RwLock<FxHashMap<VillageCacheKey, Arc<VillagePlan>>>> = OnceLock::new();

fn get_or_build_village_plan(
    gen: &TerrainGenerator,
    cx: i32,
    cz: i32,
    v_seed: u64,
) -> Arc<VillagePlan> {
    let cache = VILLAGE_CACHE.get_or_init(|| RwLock::new(FxHashMap::default()));
    let key = (gen.seed(), gen.preset(), gen.cities(), v_seed, cx, cz);
    {
        let r = cache.read();
        if let Some(p) = r.get(&key) {
            return Arc::clone(p);
        }
    }
    let plan = Arc::new(generate_village_plan(gen, cx, cz, v_seed, false));
    let mut w = cache.write();
    if w.len() > 96 {
        w.clear();
    }
    Arc::clone(w.entry(key).or_insert(plan))
}

/// The generated plan of the village centered at `center`, if terrain generation built it.
pub fn cached_village_plan(gen: &TerrainGenerator, center: IVec3) -> Option<Arc<VillagePlan>> {
    let cache = VILLAGE_CACHE.get()?;
    let r = cache.read();
    r.iter()
        .find(|(key, plan)| key.0 == gen.seed() && key.1 == gen.preset() && key.2 == gen.cities()
            && plan.center.x == center.x && plan.center.z == center.z)
        .map(|(_, plan)| Arc::clone(plan))
}

fn aether_site(gen: &TerrainGenerator, x: i32, z: i32, radius: i32) -> Option<i32> {
    let y = gen.aether_surface(x, z)?;
    if [(-radius, -radius), (radius, -radius), (-radius, radius), (radius, radius)]
        .into_iter().all(|(dx, dz)| {
            gen.aether_surface(x + dx, z + dz).is_some_and(|ground| (y - ground).abs() <= 5)
        })
    {
        Some(y)
    } else {
        None
    }
}

fn overlaps_square(x: i32, z: i32, radius: i32, st: &StructurePlacement) -> bool {
    let reach = radius + st.radius;
    st.anchor.x.abs_diff(x) <= reach as u32 && st.anchor.z.abs_diff(z) <= reach as u32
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
                            let col = gen.generated_column(vx, vz);
                            if col.surface < SEA_LEVEL + 2 || col.surface > SEA_LEVEL + 42 {
                                continue;
                            }
                            if matches!(col.biome, Biome::Ocean | Biome::VolcanicCoast) || gen.pool_near(vx, vz, GRID_STRUCTURE_RADIUS) {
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
                // Keep the gateways outside the village footprint and prefer dry, level sites.
                for (kind, sign, gate_seed, rot) in [
                    (StructureKind::EmberRiftGate, 1, seed ^ 0xE3B7, 1),
                    (StructureKind::AetherSkyGate, -1, seed ^ 0xAE77, 2),
                ] {
                    let r = kind.max_radius();
                    let base = if sign == 1 { plan.max_x + r + 1 } else { plan.min_x - r - 1 };
                    let mut best = None;
                    for dx in [0, 12, 24] {
                        for dz in [-26, -12, 0, 12, 26] {
                            let (x, z) = (base + dx * sign, starter_z + dz);
                            let y = gen.surface_height(x, z);
                            let mut score = (SEA_LEVEL + 2 - y).max(0) * 4;
                            for (ox, oz) in [(-4, -4), (-4, 4), (4, -4), (4, 4)] {
                                score += (gen.surface_height(x + ox, z + oz) - y).abs();
                            }
                            if gen.pool_near(x, z, r) { score += 1000; }
                            if best.is_none_or(|(old_score, _)| score < old_score) {
                                best = Some((score, IVec3::new(x, y.max(SEA_LEVEL + 2), z)));
                            }
                        }
                    }
                    placements.push(StructurePlacement {
                        kind, anchor: best.unwrap().1, radius: r, seed: gate_seed, rot,
                    });
                }
                village_plans.push(plan);

                // 3. Seed-varied Stone Keep overlooking valley ~115 blocks away
                let keep_ang = spawn_yaw - 0.85 + rng_unit(seed, 551) * 0.6;
                let keep_x = starter_x + (keep_ang.cos() * 112.0).round() as i32;
                let keep_z = starter_z + (keep_ang.sin() * 112.0).round() as i32;
                let mut keep_x = keep_x;
                let mut keep_z = keep_z;
                let keep_radius = StructureKind::StoneKeep.max_radius();
                while gen.pool_near(keep_x, keep_z, keep_radius) || placements.iter().any(|st| {
                    // The plaza's radius covers all road and building geometry.
                    overlaps_square(keep_x, keep_z, keep_radius, st)
                }) {
                    keep_x += (keep_ang.cos() * 24.0).round() as i32;
                    keep_z += (keep_ang.sin() * 24.0).round() as i32;
                }
                let keep_y = gen.surface_height(keep_x, keep_z).max(SEA_LEVEL + 3);
                placements.push(StructurePlacement {
                    kind: StructureKind::StoneKeep,
                    anchor: IVec3::new(keep_x, keep_y, keep_z),
                    radius: keep_radius,
                    seed: seed ^ 0x4EEF,
                    rot: (hash64(seed ^ 0x4EEF) % 4) as u8,
                });
            }
            DimensionId::EmberDepths => {
                let ay = gen.surface_height(spawn_xz.0 + 10, spawn_xz.1 + 8).max(46);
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
                    if placements.iter().any(|p| overlaps_square(x, z, StructureKind::EmberCitadel.max_radius(), p)) {
                        continue;
                    }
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
                let (x, z, ay) = [(10, 8), (-10, 8), (10, -8), (-10, -8), (0, 0)]
                    .into_iter()
                    .find_map(|(dx, dz)| {
                        let (x, z) = (spawn_xz.0 + dx, spawn_xz.1 + dz);
                        aether_site(&gen, x, z, 4).map(|y| (x, z, y))
                    })
                    .unwrap_or_else(|| (spawn_xz.0, spawn_xz.1,
                        gen.aether_surface(spawn_xz.0, spawn_xz.1).unwrap_or(106)));
                placements.push(StructurePlacement {
                    kind: StructureKind::AetherSkyGate,
                    anchor: IVec3::new(x, ay, z),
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
                    if placements.iter().any(|p| overlaps_square(x, z, StructureKind::AetherPavilion.max_radius(), p)) {
                        continue;
                    }
                    let Some(y) = aether_site(&gen, x, z, 7) else { continue };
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

/// Each garden fits entirely within its grid cell, including its tree house.
pub fn garden_in_cell(gen: &TerrainGenerator, manifest: Option<&StructureManifest>, p: IVec3) -> Option<StructurePlacement> {
    if gen.dimension() != DimensionId::Overworld { return None; }
    let candidate = grid_candidate(gen, floor_div(p.x, GRID_CELL), floor_div(p.z, GRID_CELL))?;
    let mut sites = Vec::new();
    generate_cell_structures(gen, candidate, manifest, &mut sites, &mut Vec::new(), None);
    sites.into_iter().find(|s| s.kind == StructureKind::Conservatory)
}

impl StructurePlacement {
    pub fn local_position(&self, x: i32, y: i32, z: i32) -> IVec3 {
        let (dx, dz) = rotate_xz(x, z, self.rot);
        IVec3::new(self.anchor.x + dx, self.anchor.y + y, self.anchor.z + dz)
    }

    pub fn entrance_yaw(&self) -> f64 {
        let (dx, dz) = front_vector(self.rot);
        f64::from(-dz).atan2(f64::from(-dx))
    }
}

fn grid_candidate(gen: &TerrainGenerator, rx: i32, rz: i32) -> Option<(i32, i32, u64)> {
    if rx == 0 && rz == 0 {
        return None;
    }
    let h = hash64(
        gen.seed()
            ^ ((rx as i64 as u64).wrapping_mul(0x9e3779b97f4a7c15))
            ^ ((rz as i64 as u64).wrapping_mul(0xbf58476d1ce4e5b9))
            ^ ((gen.dimension() as u64) << 56),
    );
    let cx = rx * GRID_CELL + 64 + ((h & 0xff) as i32 % (GRID_CELL - 128));
    let cz = rz * GRID_CELL + 64 + (((h >> 8) & 0xff) as i32 % (GRID_CELL - 128));
    Some((cx, cz, h))
}

/// True when a village, tower or other gridded structure may stand within `reach` blocks.
pub(crate) fn sites_near(gen: &TerrainGenerator, x: i32, z: i32, reach: i32) -> bool {
    let r = reach + GRID_STRUCTURE_RADIUS;
    (floor_div(z - r, GRID_CELL)..=floor_div(z + r, GRID_CELL)).any(|rz| {
        (floor_div(x - r, GRID_CELL)..=floor_div(x + r, GRID_CELL)).any(|rx| {
            grid_candidate(gen, rx, rz).is_some_and(|(cx, cz, _)| (cx - x).abs() <= r && (cz - z).abs() <= r)
        })
    })
}

// A 384-block cell can put its anchor only 64 blocks from the boundary.
// Reserve space on both sides so a neighboring village or city cannot cut in.
fn city_fits(gen: &TerrainGenerator, cx: i32, cz: i32, manifest: Option<&StructureManifest>) -> bool {
    let radius = StructureKind::City.max_radius();
    if manifest.is_some_and(|m| m.placements.iter().any(|s| overlaps_square(cx, cz, radius, s))) {
        return false;
    }
    let (rx, rz) = (floor_div(cx, GRID_CELL), floor_div(cz, GRID_CELL));
    for z in rz-1..=rz+1 {
        for x in rx-1..=rx+1 {
            if (x,z) == (rx,rz) { continue; }
            if let Some((px,pz,h)) = grid_candidate(gen,x,z) {
                let reach = radius + if (h >> 52) % 4 == 0 { radius } else { GRID_STRUCTURE_RADIUS };
                if (px-cx).abs() <= reach && (pz-cz).abs() <= reach { return false; }
            }
        }
    }
    true
}

/// Conservative bound for distant meshes. Only columns near a potential
/// skyline need more than the ordinary vegetation/structure allowance.
pub(crate) fn skyline_top(gen: &TerrainGenerator, ox: i32, oz: i32) -> i32 {
    match gen.cities() {
        CityRule::None => return SEA_LEVEL,
        CityRule::Metropolis => return crate::world::metro::skyline_top(gen.seed(), ox, oz),
        CityRule::Scattered => {}
    }
    let r = crate::world::city::CITY_HALF;
    let mut top = SEA_LEVEL;
    for rz in floor_div(oz-r, GRID_CELL)..=floor_div(oz+SECTION_SIZE_I32+r, GRID_CELL) {
        for rx in floor_div(ox-r, GRID_CELL)..=floor_div(ox+SECTION_SIZE_I32+r, GRID_CELL) {
            let Some((x,z,h)) = grid_candidate(gen, rx, rz) else { continue };
            if (h >> 52) % 4 == 0 && x+r >= ox && x-r < ox+SECTION_SIZE_I32 && z+r >= oz && z-r < oz+SECTION_SIZE_I32 {
                if let Some(level) = crate::world::city::city_site(gen,x,z) {
                    top = top.max(level + crate::world::city::MAX_BUILDING_HEIGHT);
                }
            }
        }
    }
    top
}

fn generate_cell_structures(
    gen: &TerrainGenerator,
    candidate: (i32, i32, u64),
    manifest: Option<&StructureManifest>,
    placements: &mut Vec<StructurePlacement>,
    village_centers: &mut Vec<IVec3>,
    village_plans: Option<&mut Vec<Arc<VillagePlan>>>,
) {
    let (cx, cz, h) = candidate;
    // Nothing else grows inside or right beside the metropolis or its river.
    if gen.cities() == CityRule::Metropolis {
        use crate::world::metro;
        let (dx, dz) = (cx - metro::CENTER.x, cz - metro::CENTER.z);
        let (mid, half) = metro::river(gen.seed(), f64::from(dx));
        if metro::inside_city(metro::CENTER, cx, cz, 130) || (f64::from(dz) - mid).abs() < half + 90.0 {
            return;
        }
    }
    if manifest.is_some_and(|m| m.placements.iter().any(|st| {
        overlaps_square(cx, cz, GRID_STRUCTURE_RADIUS, st)
    })) {
        return;
    }
    let rot = ((h >> 24) % 4) as u8;

    match gen.dimension() {
        DimensionId::Overworld => {
            let col = gen.generated_column(cx, cz);
            let ground = gen.overworld_surface(cx, cz, col);
            if ground <= SEA_LEVEL + 1 {
                return;
            }
            let add_village = || {
                village_centers.push(IVec3::new(cx, ground, cz));
                if let Some(vp) = village_plans {
                    vp.push(get_or_build_village_plan(gen, cx, cz, h));
                }
            };
            let roll = ((h >> 16) & 0xff) % 10;
            // About one temperate cell in four grows into a city when the land is flat enough.
            let city_biome = !matches!(col.biome, Biome::Desert | Biome::Badlands | Biome::AlpineTaiga | Biome::SnowyPeaks | Biome::VolcanicCoast);
            if gen.cities() == CityRule::Scattered && city_biome && (h >> 52) % 4 == 0 && city_fits(gen, cx, cz, manifest) {
                if let Some(street) = crate::world::city::city_site(gen, cx, cz) {
                    placements.push(StructurePlacement {
                        kind: StructureKind::City,
                        anchor: IVec3::new(cx, street, cz),
                        radius: StructureKind::City.max_radius(),
                        seed: h,
                        rot: 0,
                    });
                    return;
                }
            }
            // Two cells in three also hide a vault deep under the ground nearby.
            if (h >> 40) % 3 != 0 {
                let vx = cx + if (h >> 42) & 1 == 0 { 44 } else { -44 };
                let vz = cz + if (h >> 43) & 1 == 0 { 36 } else { -36 };
                let vy = (gen.surface_height(vx, vz) - 22).max(32);
                placements.push(StructurePlacement {
                    kind: StructureKind::BuriedVault,
                    anchor: IVec3::new(vx, vy, vz),
                    radius: StructureKind::BuriedVault.max_radius(),
                    seed: h.rotate_left(17),
                    rot,
                });
            }
            match col.biome {
                Biome::Desert | Biome::Badlands => {
                    if roll < 4 {
                        add_village();
                    } else if roll < 8 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::DesertPyramid,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::DesertPyramid.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::EmberRiftGate,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::EmberRiftGate.max_radius(),
                            seed: h,
                            rot,
                        });
                    }
                }
                Biome::AlpineTaiga | Biome::SnowyPeaks => {
                    if roll < 3 {
                        add_village();
                    } else if roll < 7 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::AlpineWatchtower,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::AlpineWatchtower.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::StoneKeep,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::StoneKeep.max_radius(),
                            seed: h,
                            rot,
                        });
                    }
                }
                Biome::VolcanicCoast => {
                    placements.push(StructurePlacement {
                        kind: StructureKind::EmberRiftGate,
                        anchor: IVec3::new(cx, ground, cz),
                        radius: StructureKind::EmberRiftGate.max_radius(),
                        seed: h,
                        rot,
                    });
                }
                _ => {
                    if roll < 6 {
                        add_village();
                    } else if matches!(roll, 7 | 8) && conservatory::fits(gen, cx, ground, cz) {
                        placements.push(StructurePlacement {
                            kind: StructureKind::Conservatory,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::Conservatory.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else if roll < 8 {
                        placements.push(StructurePlacement {
                            kind: StructureKind::StoneKeep,
                            anchor: IVec3::new(cx, ground, cz),
                            radius: StructureKind::StoneKeep.max_radius(),
                            seed: h,
                            rot,
                        });
                    } else {
                        placements.push(StructurePlacement {
                            kind: StructureKind::AetherSkyGate,
                            anchor: IVec3::new(cx, ground, cz),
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
            let Some(y) = aether_site(gen, cx, cz, 7) else { return };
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
    village_centers_near(gen, None, pos, radius_blocks)
}

pub(crate) fn village_centers_near(
    gen: &TerrainGenerator,
    manifest: Option<&StructureManifest>,
    pos: IVec3,
    radius_blocks: i32,
) -> Vec<IVec3> {
    if gen.dimension() != DimensionId::Overworld || radius_blocks < 0 {
        return Vec::new();
    }
    let min_rx = floor_div(pos.x - radius_blocks, GRID_CELL);
    let max_rx = floor_div(pos.x + radius_blocks, GRID_CELL);
    let min_rz = floor_div(pos.z - radius_blocks, GRID_CELL);
    let max_rz = floor_div(pos.z + radius_blocks, GRID_CELL);

    let mut centers = Vec::new();
    let mut dummy_placements = Vec::new();
    for rz in min_rz..=max_rz {
        for rx in min_rx..=max_rx {
            if let Some((x, z, h)) = grid_candidate(gen, rx, rz) {
                let dx = i64::from(x) - i64::from(pos.x);
                let dz = i64::from(z) - i64::from(pos.z);
                if dx * dx + dz * dz <= i64::from(radius_blocks).pow(2) {
                    dummy_placements.clear();
                    generate_cell_structures(gen, (x, z, h), manifest, &mut dummy_placements, &mut centers, None);
                }
            }
        }
    }
    centers
}

/// Procedural city placements (center at street level, seed) near `pos`.
pub fn city_placements_near(gen: &TerrainGenerator, pos: IVec3, radius_blocks: i32) -> Vec<(IVec3, u64)> {
    cities_near(gen, None, pos, radius_blocks)
}

pub fn cities_near(gen: &TerrainGenerator, manifest: Option<&StructureManifest>, pos: IVec3, radius_blocks: i32) -> Vec<(IVec3, u64)> {
    if gen.dimension() != DimensionId::Overworld || radius_blocks < 0 {
        return Vec::new();
    }
    if gen.cities() == CityRule::Metropolis {
        let c = crate::world::metro::CENTER;
        let (dx, dz) = (i64::from(c.x - pos.x), i64::from(c.z - pos.z));
        return if dx * dx + dz * dz <= i64::from(radius_blocks).pow(2) { vec![(c, gen.seed())] } else { Vec::new() };
    }
    if gen.cities() == CityRule::None {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut placements = Vec::new();
    let mut centers = Vec::new();
    for rz in floor_div(pos.z - radius_blocks, GRID_CELL)..=floor_div(pos.z + radius_blocks, GRID_CELL) {
        for rx in floor_div(pos.x - radius_blocks, GRID_CELL)..=floor_div(pos.x + radius_blocks, GRID_CELL) {
            let Some((x, z, h)) = grid_candidate(gen, rx, rz) else { continue };
            let (dx, dz) = (i64::from(x - pos.x), i64::from(z - pos.z));
            if dx * dx + dz * dz > i64::from(radius_blocks).pow(2) {
                continue;
            }
            placements.clear();
            generate_cell_structures(gen, (x, z, h), manifest, &mut placements, &mut centers, None);
            out.extend(placements.iter().filter(|p| p.kind == StructureKind::City).map(|p| (p.anchor, p.seed)));
        }
    }
    out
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
    let want_vault = matches!(stripped, "vault" | "buried_vault" | "dungeon" | "보관소");
    let want_garden = matches!(stripped, "garden" | "conservatory" | "온실" | "정원");
    let want_city = matches!(stripped, "city" | "metropolis" | "town" | "도시");

    let mut best: Option<(&'static str, IVec3, f64)> = None;
    let found = std::cell::Cell::new(false);
    let mut consider = |label: &'static str, pos: IVec3| {
        found.set(true);
        let d2 = (f64::from(pos.x) - f64::from(origin.x)).powi(2)
            + (f64::from(pos.z) - f64::from(origin.z)).powi(2);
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
            StructureKind::BuriedVault if want_vault => Some("Buried Vault"),
            StructureKind::Conservatory if want_garden => Some("Sun Garden"),
            StructureKind::City if want_city => Some("City"),
            _ => None,
        }
    };

    if want_city {
        match gen.cities() {
            CityRule::Metropolis => return Some(("City", crate::world::metro::CENTER)),
            CityRule::None => return None,
            CityRule::Scattered => {}
        }
    }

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

    let rx0 = floor_div(origin.x, GRID_CELL);
    let rz0 = floor_div(origin.z, GRID_CELL);
    let mut cell_places = Vec::new();
    let mut cell_villages = Vec::new();
    // Search about 1.5 km first, then widen to about 4 km in rings when nothing turned up.
    let mut inner = -1;
    for r_cells in [4, 10] {
        if found.get() {
            break;
        }
    for rz in (rz0 - r_cells)..=(rz0 + r_cells) {
        for rx in (rx0 - r_cells)..=(rx0 + r_cells) {
            if (rx - rx0).abs().max((rz - rz0).abs()) <= inner {
                continue;
            }
            cell_places.clear();
            cell_villages.clear();
            let Some(candidate) = grid_candidate(gen, rx, rz) else { continue };
            generate_cell_structures(gen, candidate, manifest, &mut cell_places, &mut cell_villages, None);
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
        inner = r_cells;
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
        rotate_xz(rx, rz, self.rot)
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
        if x0 > x1 || y0 > y1 || z0 > z1 {
            return;
        }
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
        if b.kind != VillageBuildingKind::TownCenter {
            let front = if b.kind == VillageBuildingKind::Windmill { 7 } else { b.half_d + 1 };
            bw.fill(0, -3, b.half_d + 1, 0, 0, front, pal.foundation);
            bw.fill(0, 1, b.half_d + 1, 0, 2, front, block_id::AIR);
        }
    }
}

/// Ground, crop and lantern layers in local farm coordinates. Keep the gate,
/// both channel ends and a central crossing dry even on the smallest parcel.
pub fn farm_surface(hw: i32, hd: i32, x: i32, z: i32, trim: BlockId, seed: u64) -> [BlockId; 3] {
    use block_id::*;
    if x.abs() == hw || z.abs() == hd {
        let gate = z == hd && x == 0;
        let corner = x.abs() == hw && z.abs() == hd;
        return [trim, if gate { AIR } else { trim }, if corner { AMBER_LANTERN } else { AIR }];
    }
    if x == 0 {
        let wet = z != 0 && z.abs() <= hd - 2;
        return [if wet { WATER } else { OAK_PLANKS }, AIR, AIR];
    }
    let stage = (seed >> ((x + 3 * z).rem_euclid(13) * 3)) % 7;
    let crop = match stage {
        0 => SUNGRAIN_SEEDLING,
        1 | 2 => SUNGRAIN_GREEN,
        _ => SUNGRAIN_RIPE,
    };
    [GARDEN_SOIL, crop, AIR]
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
                                block_id::DOOR_CLOSED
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
                            let door = rz == hd && rx == 0 && y <= 2;
                            let win = y == 2 && !door && (rx == 0 || rz == -hd / 2);
                            let corner = (rx.abs() == hw && rz == -hd) || (rx == -hw && rz == hd) || (rx == 1 && rz == hd);
                            w.set(rx, y, rz, if door { block_id::DOOR_CLOSED } else if win { block_id::CLEAR_GLASS } else if corner { pal.trim } else { pal.wall });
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
            w.fill(-hw, -8, -hd, hw, -2, hd, block_id::DIRT);
            w.fill(-hw, -1, -hd, hw, -1, hd, block_id::CLAY);
            w.fill(-hw, 3, -hd, hw, 7, hd, block_id::AIR);
            for z in -hd..=hd {
                for x in -hw..=hw {
                    for (y, id) in farm_surface(hw, hd, x, z, pal.trim, b.seed).into_iter().enumerate() {
                        w.set(x, y as i32, z, id);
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
                            let mat = if door {
                                block_id::DOOR_CLOSED
                            } else if win {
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
                                w.set(rx, y, rz, block_id::DOOR_CLOSED);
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
            w.set(2, 1, -2, block_id::TREASURE_CHEST);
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
            w.set(2, 1, 1, block_id::TREASURE_CHEST);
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
            w.set(-1, 1, -1, block_id::TREASURE_CHEST);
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
            w.set(-r + 2, 1, 0, block_id::TREASURE_CHEST);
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
            w.set(2, 1, 0, block_id::TREASURE_CHEST);
        }
        StructureKind::Conservatory => conservatory::build(w, seed),
        StructureKind::City => crate::world::city::stamp_city(w.sec, st.anchor, st.seed),
        StructureKind::BuriedVault => {
            // Mossy brick room with pillars, lanterns, treasure and a pair of blast barrels.
            w.fill(-6, -2, -6, 6, 6, 6, block_id::MOSS_BRICK);
            w.fill(-5, -1, -5, 5, -1, 5, block_id::COBBLESTONE);
            w.fill(-5, 0, -5, 5, 5, 5, block_id::AIR);
            for &(px, pz) in &[(-3, -3), (3, -3), (-3, 3), (3, 3)] {
                w.fill(px, 0, pz, px, 5, pz, block_id::MOSS_BRICK);
                w.set(px, 3, pz + if pz < 0 { 1 } else { -1 }, block_id::AMBER_LANTERN);
            }
            w.set(0, 5, 0, block_id::GLOW_CRYSTAL);
            w.set(0, 0, -4, block_id::TREASURE_CHEST);
            // The dusk core keeps calling creatures until someone breaks it.
            w.set(0, 0, 0, block_id::MOSS_BRICK);
            w.set(0, 1, 0, block_id::DUSK_CORE);
            if seed % 2 == 0 {
                w.set(4, 0, 0, block_id::TREASURE_CHEST);
            } else {
                w.set(-4, 0, 0, block_id::TREASURE_CHEST);
            }
            w.set(-4, 0, 4, block_id::BLAST_BARREL);
            w.set(-3, 0, 4, block_id::BLAST_BARREL);
            w.fill(2, 0, 4, 4, 0, 4, block_id::CRATE);
            w.set(3, 1, 4, block_id::CRATE);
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
            || st.anchor.y + st.kind.vertical_reach().1 < oy
            || st.anchor.y - st.kind.vertical_reach().0 >= oy + SECTION_SIZE_I32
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
    GridStructures::collect(section.coord, gen, None).stamp(section, gen);
}

fn village_reserves_tree(plan: &VillagePlan, x: i32, y: i32, z: i32) -> bool {
    (plan.min_x - TREE_REACH..=plan.max_x + TREE_REACH).contains(&x)
        && (plan.min_z - TREE_REACH..=plan.max_z + TREE_REACH).contains(&z)
        && (plan.roads.iter().any(|r| r.x.abs_diff(x) <= TREE_REACH as u32
            && r.z.abs_diff(z) <= TREE_REACH as u32 && r.y.abs_diff(y) <= 27)
            || plan.buildings.iter().any(|b| {
                let reach = TREE_REACH + b.half_w.max(b.half_d) + 2;
                b.anchor.x.abs_diff(x) <= reach as u32 && b.anchor.z.abs_diff(z) <= reach as u32
                    && b.anchor.y.abs_diff(y) <= 38
            }))
}

fn placements_reserve_tree(placements: &[StructurePlacement], x: i32, y: i32, z: i32) -> bool {
    placements.iter().any(|p| {
        if matches!(p.kind, StructureKind::VillagePlaza | StructureKind::RiversideVillage)
            || !overlaps_square(x, z, TREE_REACH, p) || p.anchor.y.abs_diff(y) > 42 {
            return false;
        }
        if p.kind == StructureKind::City {
            let dx = x - p.anchor.x;
            let dz = z - p.anchor.z;
            if dx.abs() + dz.abs() > 120 {
                use crate::world::city::{boundary_distance, initial_lots, VERGE};
                return boundary_distance(&initial_lots(p.seed),dx,dz) <= VERGE + TREE_REACH * 2;
            }
        }
        true
    })
}

impl StructureManifest {
    pub(crate) fn reserves_tree(&self, x: i32, y: i32, z: i32) -> bool {
        placements_reserve_tree(&self.placements, x, y, z)
            || self.village_plans.iter().any(|plan| village_reserves_tree(plan, x, y, z))
    }
}

#[derive(Default)]
pub(crate) struct GridStructures {
    /// World seed of the metropolis when this section may touch it.
    metropolis: Option<u64>,
    placements: Vec<StructurePlacement>,
    village_plans: Vec<Arc<VillagePlan>>,
}

impl GridStructures {
    pub(crate) fn collect(coord: SectionCoord, gen: &TerrainGenerator, manifest: Option<&StructureManifest>) -> Self {
    let ox = coord.x * SECTION_SIZE_I32;
    let oz = coord.z * SECTION_SIZE_I32;
    let mut grid = Self::default();
    if gen.cities() == CityRule::Metropolis
        && crate::world::metro::inside_city(crate::world::metro::CENTER, ox + 16, oz + 16, 16 + 2 * TREE_REACH)
    {
        grid.metropolis = Some(gen.seed());
        return grid;
    }
    if coord.y * SECTION_SIZE_I32 + SECTION_SIZE_I32 <= 24 {
        return grid;
    }
    let reach = StructureKind::City.max_radius().max(GRID_STRUCTURE_RADIUS) + 2 * TREE_REACH;
    let min_rx = floor_div(ox - reach, GRID_CELL);
    let max_rx = floor_div(ox + SECTION_SIZE_I32 - 1 + reach, GRID_CELL);
    let min_rz = floor_div(oz - reach, GRID_CELL);
    let max_rz = floor_div(oz + SECTION_SIZE_I32 - 1 + reach, GRID_CELL);

    let mut dummy_centers = Vec::new();
    for rz in min_rz..=max_rz {
        for rx in min_rx..=max_rx {
            let Some((x, z, h)) = grid_candidate(gen, rx, rz) else { continue };
            if x + reach < ox || x - reach >= ox + SECTION_SIZE_I32
                || z + reach < oz || z - reach >= oz + SECTION_SIZE_I32
            {
                continue;
            }
            generate_cell_structures(
                gen,
                (x, z, h),
                manifest,
                &mut grid.placements,
                &mut dummy_centers,
                Some(&mut grid.village_plans),
            );
        }
    }

    grid
    }

    pub(crate) fn reserves_tree(&self, x: i32, y: i32, z: i32) -> bool {
        self.metropolis.is_some_and(|seed| crate::world::metro::clears_nature(seed, x, z, TREE_REACH + 1))
            || placements_reserve_tree(&self.placements, x, y, z)
            || self.village_plans.iter().any(|plan| village_reserves_tree(plan, x, y, z))
    }

    pub(crate) fn stamp(&self, section: &mut Section, gen: &TerrainGenerator) {
    if let Some(seed) = self.metropolis {
        crate::world::metro::stamp(section, seed);
        return;
    }
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;
    for vp in &self.village_plans {
        stamp_village_plan(section, ox, oy, oz, vp);
    }

    for st in &self.placements {
        if st.kind == StructureKind::City {
            crate::world::city::stamp_verge(section, st.anchor, st.seed, gen);
        }
        let r = st.radius + 4;
        if st.anchor.x + r < ox
            || st.anchor.x - r >= ox + SECTION_SIZE_I32
            || st.anchor.z + r < oz
            || st.anchor.z - r >= oz + SECTION_SIZE_I32
            || st.anchor.y + st.kind.vertical_reach().1 < oy
            || st.anchor.y - st.kind.vertical_reach().0 >= oy + SECTION_SIZE_I32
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
}
