//! Procedural modern cities: a 5×5 grid of lots between asphalt streets.
//!
//! The layout and every building are pure functions of the city seed and each lot's
//! [`LotState`], so terrain generation and the runtime builder (construction,
//! demolition and redevelopment driven by the city simulation) share one source of truth.

use crate::world::block::{block_id, is_fluid};
use crate::world::terrain::{hash64, TerrainGenerator};
use crate::world::types::{BlockId, IVec3, Section, SECTION_SIZE_I32, SEA_LEVEL, WORLD_MAX_Y, WORLD_MIN_Y};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const LOTS_PER_SIDE: i32 = 5;
pub const LOT_COUNT: usize = (LOTS_PER_SIDE * LOTS_PER_SIDE) as usize;
pub const LOT_SIZE: i32 = 16;
pub const STREET: i32 = 4;
pub const PERIOD: i32 = LOT_SIZE + STREET;
pub const CITY_SPAN: i32 = LOTS_PER_SIDE * PERIOD + STREET;
pub const CITY_HALF: i32 = CITY_SPAN / 2;
/// Tallest building above the street, including antennas.
pub const MAX_BUILDING_HEIGHT: i32 = 60;
/// Height cleared above the street so cut hills never hang over the city.
pub const CLEAR_HEIGHT: i32 = 70;
const FOUNDATION_DEPTH: i32 = 14;
pub const CITY_HALL_LOT: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LotKind {
    Vacant,
    Park,
    Housing,
    Shop,
    Office,
    Factory,
    PowerPlant,
    TechLab,
    CityHall,
    Barracks,
}

impl LotKind {
    pub const ALL: [LotKind; 10] = [
        LotKind::Vacant,
        LotKind::Park,
        LotKind::Housing,
        LotKind::Shop,
        LotKind::Office,
        LotKind::Factory,
        LotKind::PowerPlant,
        LotKind::TechLab,
        LotKind::CityHall,
        LotKind::Barracks,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            LotKind::Vacant => "빈 땅",
            LotKind::Park => "공원",
            LotKind::Housing => "아파트",
            LotKind::Shop => "상점가",
            LotKind::Office => "오피스 빌딩",
            LotKind::Factory => "공장",
            LotKind::PowerPlant => "발전소",
            LotKind::TechLab => "첨단 연구소",
            LotKind::CityHall => "시청",
            LotKind::Barracks => "방위군 기지",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            LotKind::Vacant => "⬜",
            LotKind::Park => "🌳",
            LotKind::Housing => "🏠",
            LotKind::Shop => "🏪",
            LotKind::Office => "🏢",
            LotKind::Factory => "🏭",
            LotKind::PowerPlant => "⚡",
            LotKind::TechLab => "🔬",
            LotKind::CityHall => "🏤",
            LotKind::Barracks => "🛡",
        }
    }

    pub const fn max_level(self) -> u8 {
        match self {
            LotKind::Vacant | LotKind::Park | LotKind::CityHall => 1,
            LotKind::Barracks => 3,
            _ => 4,
        }
    }

    /// Lot kinds a developer or the mayor can build on an empty lot.
    pub const fn buildable(self) -> bool {
        !matches!(self, LotKind::Vacant | LotKind::CityHall)
    }

    pub fn map_color(self) -> [u8; 3] {
        match self {
            LotKind::Vacant => [120, 112, 98],
            LotKind::Park => [88, 160, 84],
            LotKind::Housing => [214, 160, 110],
            LotKind::Shop => [226, 112, 168],
            LotKind::Office => [96, 150, 210],
            LotKind::Factory => [200, 150, 60],
            LotKind::PowerPlant => [236, 214, 80],
            LotKind::TechLab => [110, 220, 210],
            LotKind::CityHall => [240, 236, 220],
            LotKind::Barracks => [120, 140, 90],
        }
    }
}

/// What stands on a lot. `style` varies materials and shapes between rebuilds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotState {
    pub kind: LotKind,
    pub level: u8,
    pub style: u32,
}

impl LotState {
    pub const VACANT: LotState = LotState { kind: LotKind::Vacant, level: 1, style: 0 };

    pub const fn new(kind: LotKind, level: u8, style: u32) -> Self {
        Self { kind, level, style }
    }

    /// Highest built layer above the street (0 for open lots).
    pub fn height(self) -> i32 {
        let l = i32::from(self.level.clamp(1, 4));
        match self.kind {
            LotKind::Vacant => 2,
            LotKind::Park => 7,
            LotKind::Housing => [2, 4, 7, 11][(l - 1) as usize] * 3 + 4,
            LotKind::Shop => [1, 2, 2, 3][(l - 1) as usize] * 4 + 2,
            LotKind::Office => [4, 8, 12, 16][(l - 1) as usize] * 3 + 6 + l,
            LotKind::Factory => 6 + l + 8 + 2 * l,
            LotKind::PowerPlant => if l >= 3 { 12 + 3 * l } else { 6 },
            LotKind::TechLab => 4 + 4 * l + 8,
            LotKind::CityHall => 24,
            LotKind::Barracks => 10 + 2 * l,
        }
        .clamp(5, MAX_BUILDING_HEIGHT)
    }
}

pub fn city_name(seed: u64) -> String {
    const PREFIX: [&str; 12] = [
        "새벽빛", "은하수", "푸른물결", "별무리", "한울", "다솜", "노을빛", "바람결", "해오름", "미리내", "빛고을", "너울",
    ];
    format!("{}시", PREFIX[(hash64(seed ^ 0xC17) % PREFIX.len() as u64) as usize])
}

/// Lot layout the generator stamps. Lot 12 (the middle) is always the city hall.
pub fn initial_lots(seed: u64) -> [LotState; LOT_COUNT] {
    let mut lots = [LotState::VACANT; LOT_COUNT];
    let pool: [(LotKind, u32); 8] = [
        (LotKind::Housing, 7),
        (LotKind::Shop, 4),
        (LotKind::Office, 3),
        (LotKind::Factory, 3),
        (LotKind::TechLab, 2),
        (LotKind::Park, 2),
        (LotKind::Vacant, 2),
        (LotKind::PowerPlant, 1),
    ];
    let total: u32 = pool.iter().map(|p| p.1).sum();
    for (i, lot) in lots.iter_mut().enumerate() {
        let h = hash64(seed ^ (i as u64).wrapping_mul(0x9E37_79B9));
        let mut roll = (h % u64::from(total)) as u32;
        let mut kind = LotKind::Housing;
        for &(k, w) in &pool {
            if roll < w {
                kind = k;
                break;
            }
            roll -= w;
        }
        let level = 1 + ((h >> 16) % u64::from(kind.max_level())) as u8;
        *lot = LotState::new(kind, level, (h >> 32) as u32);
    }
    lots[CITY_HALL_LOT] = LotState::new(LotKind::CityHall, 1, seed as u32);
    // Every city starts with power, a garrison, homes and at least one factory.
    let edge = [0usize, 4, 20, 24][(seed % 4) as usize];
    lots[edge] = LotState::new(LotKind::Barracks, 2, (seed >> 8) as u32);
    let power = [2usize, 10, 14, 22][((seed >> 4) % 4) as usize];
    lots[power] = LotState::new(LotKind::PowerPlant, 2, (seed >> 12) as u32);
    for (slot, kind) in [(6usize, LotKind::Housing), (8, LotKind::Housing), (16, LotKind::Housing), (18, LotKind::Factory)] {
        if slot != edge && slot != power {
            let level = lots[slot].level.min(kind.max_level()).max(2);
            lots[slot] = LotState::new(kind, level, lots[slot].style);
        }
    }
    lots
}

/// World coordinates of lot `index`'s corner (lot-local 0,0) at street level.
pub fn lot_origin(center: IVec3, index: usize) -> IVec3 {
    let col = (index as i32) % LOTS_PER_SIDE;
    let row = (index as i32) / LOTS_PER_SIDE;
    IVec3::new(
        center.x - CITY_HALF + col * PERIOD + STREET,
        center.y,
        center.z - CITY_HALF + row * PERIOD + STREET,
    )
}

/// Lot index containing a world column, if it is inside a lot (not a street).
pub fn lot_at(center: IVec3, x: i32, z: i32) -> Option<usize> {
    let lx = x - (center.x - CITY_HALF);
    let lz = z - (center.z - CITY_HALF);
    if !(0..CITY_SPAN).contains(&lx) || !(0..CITY_SPAN).contains(&lz) || lx % PERIOD < STREET || lz % PERIOD < STREET {
        return None;
    }
    let col = lx / PERIOD;
    let row = lz / PERIOD;
    (col < LOTS_PER_SIDE && row < LOTS_PER_SIDE).then_some((row * LOTS_PER_SIDE + col) as usize)
}

pub fn inside_city(center: IVec3, x: i32, z: i32, margin: i32) -> bool {
    (x - center.x).abs() <= CITY_HALF + margin && (z - center.z).abs() <= CITY_HALF + margin
}

#[inline]
fn h3(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    hash64(seed ^ (x as u64 & 0xff) ^ ((y as u64 & 0xff) << 8) ^ ((z as u64 & 0xff) << 16))
}

/// Ground block (street level) of a lot.
fn lot_ground(state: LotState, x: i32, z: i32) -> BlockId {
    let sidewalk = x == 0 || z == 0 || x == LOT_SIZE - 1 || z == LOT_SIZE - 1;
    if sidewalk {
        return block_id::CONCRETE;
    }
    match state.kind {
        LotKind::Park => {
            if x == 7 || x == 8 || z == 7 || z == 8 {
                block_id::LIMESTONE
            } else {
                block_id::GRASS
            }
        }
        LotKind::Vacant => {
            if h3(u64::from(state.style), x, 0, z) % 5 == 0 { block_id::DIRT } else { block_id::GRAVEL }
        }
        LotKind::Barracks => block_id::GRAVEL,
        _ => block_id::CONCRETE,
    }
}

/// The block a finished building puts at lot-local (x, y, z); y = 0 is street level.
pub fn building_block(state: LotState, x: i32, y: i32, z: i32) -> BlockId {
    if !(0..LOT_SIZE).contains(&x) || !(0..LOT_SIZE).contains(&z) || y < 0 {
        return block_id::AIR;
    }
    if y == 0 {
        return lot_ground(state, x, z);
    }
    // Street lamp on the lot corner.
    if x == 0 && z == 0 {
        return match y {
            1..=4 => block_id::STEEL_FRAME,
            5 => block_id::AMBER_LANTERN,
            _ => block_id::AIR,
        };
    }
    let s = u64::from(state.style);
    let l = i32::from(state.level.clamp(1, 4));
    match state.kind {
        LotKind::Vacant => {
            let stack = (x, z) == (4, 11) && y <= 2 || (x, z) == (5, 11) && y == 1;
            if stack { block_id::CRATE } else { block_id::AIR }
        }
        LotKind::Park => park_block(x, y, z),
        LotKind::Housing => housing_block(s, l, x, y, z),
        LotKind::Shop => shop_block(s, l, x, y, z),
        LotKind::Office => office_block(s, l, x, y, z),
        LotKind::Factory => factory_block(s, l, x, y, z),
        LotKind::PowerPlant => power_block(l, x, y, z),
        LotKind::TechLab => tech_block(s, l, x, y, z),
        LotKind::CityHall => hall_block(x, y, z),
        LotKind::Barracks => barracks_block(l, x, y, z),
    }
}

fn park_block(x: i32, y: i32, z: i32) -> BlockId {
    for &(tx, tz) in &[(3, 3), (12, 3), (3, 12), (12, 12)] {
        let (dx, dz) = (x - tx, z - tz);
        if dx == 0 && dz == 0 && y <= 4 {
            return block_id::LOG;
        }
        let r2 = dx * dx + dz * dz + (y - 5) * (y - 5);
        if (3..=7).contains(&y) && r2 <= 6 {
            return block_id::LEAVES;
        }
    }
    let (cx, cz) = (x * 2 - 15, z * 2 - 15);
    if cx.abs() <= 3 && cz.abs() <= 3 {
        return match y {
            1 => block_id::LIMESTONE,
            2..=3 if cx.abs() <= 1 && cz.abs() <= 1 => block_id::LIMESTONE,
            4 if cx.abs() <= 1 && cz.abs() <= 1 => block_id::GLOW_CRYSTAL,
            _ => block_id::AIR,
        };
    }
    if y == 1 && x != 7 && x != 8 && z != 7 && z != 8 && (x + 3 * z) % 7 == 0 && x > 0 && z > 0 && x < 15 && z < 15 {
        return block_id::WILDFLOWER_GOLD;
    }
    block_id::AIR
}

fn housing_block(s: u64, l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let floors = [2, 4, 7, 11][(l - 1) as usize];
    let top = floors * 3;
    let (lo, hi) = (2, 13);
    if x < lo || x > hi || z < lo || z > hi {
        return block_id::AIR;
    }
    let wall = if s % 3 == 0 { block_id::BRICKS } else if s % 3 == 1 { block_id::CONCRETE } else { block_id::LIMESTONE };
    let edge = x == lo || x == hi || z == lo || z == hi;
    let corner = (x == lo || x == hi) && (z == lo || z == hi);
    if y == top + 1 {
        return if edge { wall } else { block_id::AIR };
    }
    if y == top {
        return block_id::CONCRETE;
    }
    if y > top + 1 {
        // Rooftop water tank on taller blocks.
        return if l >= 3 && y <= top + 4 && (5..=7).contains(&x) && (5..=7).contains(&z) { block_id::STEEL_FRAME } else { block_id::AIR };
    }
    if edge {
        if z == hi && (7..=8).contains(&x) && y <= 2 {
            return block_id::AIR;
        }
        if corner || y % 3 == 0 {
            return wall;
        }
        let along = if x == lo || x == hi { z } else { x };
        if along % 3 != 1 {
            return if h3(s, x, y / 3, z) % 3 == 0 { block_id::LIT_WINDOW } else { block_id::CURTAIN_WALL };
        }
        return wall;
    }
    if y % 3 == 0 { block_id::CONCRETE } else { block_id::AIR }
}

fn shop_block(s: u64, l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let floors = [1, 2, 2, 3][(l - 1) as usize];
    let top = floors * 4;
    let (x0, x1, z0, z1) = (2, 13, 3, 12);
    if x < x0 || x > x1 || z < z0 || z > z1 {
        // Neon sign hanging over the sidewalk.
        return if z == z1 + 1 && (6..=9).contains(&x) && y == 5 { block_id::NEON_SIGN } else { block_id::AIR };
    }
    let edge = x == x0 || x == x1 || z == z0 || z == z1;
    if y == top + 1 {
        return if edge { block_id::CONCRETE } else { block_id::AIR };
    }
    if y == top {
        return block_id::CONCRETE;
    }
    if y > top {
        return block_id::AIR;
    }
    let wall = if s % 2 == 0 { block_id::BRICKS } else { block_id::CONCRETE };
    if edge {
        if z == z1 && y <= 3 {
            return if (7..=8).contains(&x) && y <= 2 { block_id::AIR } else if x == x0 || x == x1 { wall } else { block_id::CURTAIN_WALL };
        }
        if y % 4 == 0 {
            return wall;
        }
        return if (x + z) % 4 == 0 && y % 4 == 2 { block_id::LIT_WINDOW } else { wall };
    }
    if y % 4 == 0 {
        return block_id::CONCRETE;
    }
    if y == 1 && z == z0 + 2 && (4..=11).contains(&x) {
        return block_id::CRATE;
    }
    block_id::AIR
}

fn office_block(s: u64, l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let floors = [4, 8, 12, 16][(l - 1) as usize];
    let top = floors * 3;
    let (lo, hi) = (3, 12);
    // Rooftop antenna and beacon.
    if y > top {
        if (7..=8).contains(&x) && (7..=8).contains(&z) {
            let mast = 4 + l;
            return if y <= top + mast { block_id::STEEL_FRAME } else if y == top + mast + 1 { block_id::NEON_SIGN } else { block_id::AIR };
        }
        if y == top + 1 && (x == lo || x == hi || z == lo || z == hi) && x >= lo && x <= hi && z >= lo && z <= hi {
            return block_id::STEEL_FRAME;
        }
        return block_id::AIR;
    }
    if x < lo || x > hi || z < lo || z > hi {
        // Entrance canopy.
        return if z == hi + 1 && (6..=9).contains(&x) && y == 4 { block_id::STEEL_FRAME } else { block_id::AIR };
    }
    if y == top {
        return block_id::CONCRETE;
    }
    let edge = x == lo || x == hi || z == lo || z == hi;
    let corner = (x == lo || x == hi) && (z == lo || z == hi);
    if edge {
        if corner {
            return block_id::STEEL_FRAME;
        }
        if z == hi && (7..=8).contains(&x) && y <= 2 {
            return block_id::AIR;
        }
        if y % 3 == 0 {
            return if s % 2 == 0 { block_id::STEEL_FRAME } else { block_id::CONCRETE };
        }
        return if h3(s, x + z, y / 3, x * z) % 4 == 0 { block_id::LIT_WINDOW } else { block_id::CURTAIN_WALL };
    }
    if y % 3 == 0 {
        return block_id::CONCRETE;
    }
    if y % 3 == 1 && x % 3 == 0 && z % 4 == 1 {
        return block_id::SERVER_RACK;
    }
    block_id::AIR
}

fn factory_block(s: u64, l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let wall_h = 6 + l;
    let (x0, x1, z0, z1) = (1, 14, 2, 13);
    // Chimney with a soot-dark cap.
    let chimney_top = wall_h + 8 + 2 * l;
    if (12..=13).contains(&x) && (z0..=z0 + 1).contains(&z) {
        return if y <= chimney_top - 1 { block_id::BRICKS } else if y == chimney_top { block_id::BASALT } else { block_id::AIR };
    }
    if x < x0 || x > x1 || z < z0 || z > z1 {
        return block_id::AIR;
    }
    // Sawtooth roof: each 4-wide bay rises by two with a glazed north face.
    let bay = (x - x0) % 4;
    let roof_y = wall_h + bay / 2;
    if y > wall_h + 2 {
        return block_id::AIR;
    }
    if y >= wall_h {
        if y == roof_y {
            return if bay == 3 { block_id::CURTAIN_WALL } else { block_id::STEEL_FRAME };
        }
        return if y < roof_y && (x == x0 || x == x1 || z == z0 || z == z1) { block_id::STEEL_FRAME } else { block_id::AIR };
    }
    let edge = x == x0 || x == x1 || z == z0 || z == z1;
    if edge {
        if z == z1 && (6..=9).contains(&x) && y <= 4 {
            return if y == 4 { block_id::STEEL_FRAME } else { block_id::AIR };
        }
        if (x - x0) % 4 == 0 && (z == z0 || z == z1) || (z - z0) % 4 == 0 && (x == x0 || x == x1) {
            return block_id::STEEL_FRAME;
        }
        if y == wall_h - 2 {
            return block_id::CURTAIN_WALL;
        }
        return if s % 2 == 0 { block_id::BRICKS } else { block_id::CONCRETE };
    }
    // Production lines.
    if y == 1 && z % 4 == 0 && (3..=11).contains(&x) {
        return if x % 2 == 1 { block_id::MACHINE_BLOCK } else { block_id::STEEL_FRAME };
    }
    if y == 2 && z % 4 == 0 && x % 4 == 1 && (3..=11).contains(&x) {
        return block_id::MACHINE_BLOCK;
    }
    block_id::AIR
}

fn power_block(l: i32, x: i32, y: i32, z: i32) -> BlockId {
    // Cooling tower on the eastern half for large plants.
    if l >= 3 && x >= 8 {
        let (cx, cz) = (11.5_f32, 7.5_f32);
        let top = 12 + 3 * l;
        let d = ((x as f32 - cx).powi(2) + (z as f32 - cz).powi(2)).sqrt();
        let t = y as f32 / top as f32;
        // Hyperboloid: narrowest two-thirds of the way up.
        let r = 3.6 - 1.2 * (1.0 - ((t - 0.66) / 0.66).powi(2)).max(0.0);
        if y <= top && (d - r).abs() < 0.75 {
            return block_id::CONCRETE;
        }
        return block_id::AIR;
    }
    let field_x1 = if l >= 3 { 7 } else { 14 };
    if l == 2 && x >= 10 {
        // Substation: transformers behind a steel fence.
        let edge = x == 10 || x == 14 || z == 1 || z == 14;
        return match y {
            1 if edge => block_id::STEEL_FRAME,
            1..=2 if x % 2 == 0 && z % 3 == 1 => block_id::MACHINE_BLOCK,
            3 if x % 2 == 0 && z % 3 == 1 => block_id::SERVER_RACK,
            _ => block_id::AIR,
        };
    }
    if !(1..=field_x1).contains(&x) || !(1..=14).contains(&z) {
        return block_id::AIR;
    }
    let row = z % 4;
    match y {
        1 if row == 2 && x % 3 == 1 => block_id::STEEL_FRAME,
        2 if row != 0 => block_id::SOLAR_PANEL,
        _ => block_id::AIR,
    }
}

fn tech_block(s: u64, l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let body = 4 + 4 * l;
    let (cx, cz) = (7.5_f32, 7.5_f32);
    let d = ((x as f32 - cx).powi(2) + (z as f32 - cz).powi(2)).sqrt();
    let radius = 6.4_f32;
    if y <= body {
        if d > radius {
            return block_id::AIR;
        }
        let shell = d > radius - 1.0;
        if shell {
            if z > 12 && (7..=8).contains(&x) && y <= 2 {
                return block_id::AIR;
            }
            if y % 4 == 0 {
                return block_id::STEEL_FRAME;
            }
            return if h3(s, x, y, z) % 5 == 0 { block_id::LIT_WINDOW } else { block_id::CURTAIN_WALL };
        }
        if y % 4 == 0 {
            return block_id::CONCRETE;
        }
        if y % 4 != 3 && x % 3 == 1 && (4..=11).contains(&z) && z != 7 && z != 8 {
            return block_id::SERVER_RACK;
        }
        return block_id::AIR;
    }
    // Glass dome and a satellite dish.
    let dy = (y - body) as f32;
    let dome_r = (radius * radius - dy * dy * 2.2).max(0.0).sqrt();
    if dy > 0.0 && d <= dome_r && d > dome_r - 1.1 {
        return block_id::CURTAIN_WALL;
    }
    if (x, z) == (7, 7) && y <= body + 7 {
        return block_id::STEEL_FRAME;
    }
    if y == body + 8 && (6..=9).contains(&x) && (6..=8).contains(&z) {
        return block_id::SOLAR_PANEL;
    }
    block_id::AIR
}

fn hall_block(x: i32, y: i32, z: i32) -> BlockId {
    let (x0, x1, z0, z1) = (2, 13, 2, 12);
    let top = 10;
    // Flag mast on the plaza.
    if (x, z) == (7, 14) {
        return match y {
            1..=12 => block_id::STEEL_FRAME,
            _ => block_id::AIR,
        };
    }
    if (8..=9).contains(&x) && z == 14 && (10..=11).contains(&y) {
        return block_id::WOOL;
    }
    if y > top {
        // Glass dome over the council chamber.
        let d = (((x as f32 - 7.5).powi(2) + (z as f32 - 7.0).powi(2)) + ((y - top) as f32 * 1.3).powi(2)).sqrt();
        return if (4.2..5.3).contains(&d) { block_id::CURTAIN_WALL } else if (x, z, y) == (7, 7, top + 5) || (x, z, y) == (8, 7, top + 5) { block_id::GLOW_CRYSTAL } else { block_id::AIR };
    }
    // Colonnade.
    if z == z1 + 1 && x >= x0 && x <= x1 {
        if y == top - 1 || y == top {
            return block_id::LIMESTONE;
        }
        return if x % 2 == 0 && y < top - 1 { block_id::LIMESTONE } else { block_id::AIR };
    }
    if x < x0 || x > x1 || z < z0 || z > z1 {
        return block_id::AIR;
    }
    if y == top {
        return block_id::LIMESTONE;
    }
    let edge = x == x0 || x == x1 || z == z0 || z == z1;
    if edge {
        if z == z1 && (6..=9).contains(&x) && y <= 4 {
            return if y == 4 { block_id::LIMESTONE } else { block_id::AIR };
        }
        if y % 5 != 0 && (x + z) % 3 == 0 {
            return block_id::LIT_WINDOW;
        }
        return block_id::CONCRETE;
    }
    if y == 5 {
        return block_id::CONCRETE;
    }
    if y == 1 && (z == 4) && (4..=11).contains(&x) {
        return block_id::OAK_PLANKS;
    }
    block_id::AIR
}

fn barracks_block(l: i32, x: i32, y: i32, z: i32) -> BlockId {
    let wall_h = 3 + l;
    let ring = x == 1 || x == 14 || z == 1 || z == 14;
    let inside = (1..=14).contains(&x) && (1..=14).contains(&z);
    if !inside {
        return block_id::AIR;
    }
    // Watchtower in the back corner.
    if (11..=14).contains(&x) && (1..=4).contains(&z) {
        let top = 8 + 2 * l;
        let shell = x == 11 || x == 14 || z == 1 || z == 4;
        return if y < top && shell {
            if y % 4 == 2 && (x == 11 || z == 4) && !(x == 11 && z == 4) { block_id::CURTAIN_WALL } else { block_id::CONCRETE }
        } else if y == top {
            block_id::CONCRETE
        } else if y == top + 1 && shell && (x + z) % 2 == 0 {
            block_id::CONCRETE
        } else if y == top + 1 && (x, z) == (12, 2) {
            block_id::AMBER_LANTERN
        } else {
            block_id::AIR
        };
    }
    if ring {
        if z == 14 && (6..=9).contains(&x) {
            return if y == wall_h { block_id::STEEL_FRAME } else { block_id::AIR };
        }
        if y < wall_h {
            return block_id::CONCRETE;
        }
        return if y == wall_h && (x + z) % 2 == 0 { block_id::CONCRETE } else { block_id::AIR };
    }
    // Barrack hall.
    if (3..=9).contains(&x) && (3..=8).contains(&z) {
        let edge = x == 3 || x == 9 || z == 3 || z == 8;
        return match y {
            1..=3 if edge => if y == 2 && x % 2 == 0 && z == 8 { block_id::CURTAIN_WALL } else if z == 8 && x == 6 && y <= 2 { block_id::AIR } else { block_id::BRICKS },
            4 => block_id::STEEL_FRAME,
            _ => block_id::AIR,
        };
    }
    // Training yard targets.
    if y <= 2 && z == 12 && x % 3 == 0 && x <= 10 {
        return if y == 2 { block_id::WOOL } else { block_id::OAK_PLANKS };
    }
    block_id::AIR
}

/// What the generated city puts at a world cell.
enum CityCell {
    Set(BlockId),
    /// Fill caves and water under the city, keep natural rock and ores.
    Solidify,
    Keep,
}

fn city_cell(center: IVec3, lots: &[LotState; LOT_COUNT], x: i32, y: i32, z: i32) -> CityCell {
    let lx = x - (center.x - CITY_HALF);
    let lz = z - (center.z - CITY_HALF);
    if !(0..CITY_SPAN).contains(&lx) || !(0..CITY_SPAN).contains(&lz) {
        return CityCell::Keep;
    }
    let ly = y - center.y;
    if ly < -FOUNDATION_DEPTH || ly > CLEAR_HEIGHT {
        return CityCell::Keep;
    }
    if ly < -3 {
        return CityCell::Solidify;
    }
    if ly < 0 {
        return CityCell::Set(if ly == -1 { block_id::DIRT } else { block_id::STONE });
    }
    let street_x = lx % PERIOD < STREET;
    let street_z = lz % PERIOD < STREET;
    if street_x || street_z {
        if ly > 0 {
            return CityCell::Set(block_id::AIR);
        }
        // Lane marking down the middle of north-south streets.
        let marking = street_x && !street_z && lx % PERIOD == 2;
        return CityCell::Set(if marking { block_id::ROAD_MARKING } else { block_id::ASPHALT });
    }
    let col = lx / PERIOD;
    let row = lz / PERIOD;
    let index = (row * LOTS_PER_SIDE + col) as usize;
    let state = lots[index];
    CityCell::Set(building_block(state, lx % PERIOD - STREET, ly, lz % PERIOD - STREET))
}

/// Stamps the generated city into one section.
pub fn stamp_city(section: &mut Section, center: IVec3, seed: u64) {
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;
    if ox + SECTION_SIZE_I32 <= center.x - CITY_HALF
        || ox > center.x - CITY_HALF + CITY_SPAN
        || oz + SECTION_SIZE_I32 <= center.z - CITY_HALF
        || oz > center.z - CITY_HALF + CITY_SPAN
        || oy + SECTION_SIZE_I32 <= center.y - FOUNDATION_DEPTH
        || oy > center.y + CLEAR_HEIGHT
    {
        return;
    }
    let lots = initial_lots(seed);
    for ly in 0..SECTION_SIZE_I32 {
        let y = oy + ly;
        if y <= WORLD_MIN_Y || y > WORLD_MAX_Y {
            continue;
        }
        for lz in 0..SECTION_SIZE_I32 {
            for lx in 0..SECTION_SIZE_I32 {
                let (xu, yu, zu) = (lx as usize, ly as usize, lz as usize);
                match city_cell(center, &lots, ox + lx, y, oz + lz) {
                    CityCell::Keep => {}
                    CityCell::Set(id) => section.set(xu, yu, zu, id),
                    CityCell::Solidify => {
                        let cur = section.get(xu, yu, zu);
                        if cur == block_id::AIR || is_fluid(cur) {
                            section.set(xu, yu, zu, block_id::STONE);
                        }
                    }
                }
            }
        }
    }
}

type SiteKey = (u64, crate::world::terrain::TerrainPreset, i32, i32);
static SITE_CACHE: OnceLock<RwLock<FxHashMap<SiteKey, Option<i32>>>> = OnceLock::new();

/// Street level for a city centered at (cx, cz), or `None` when the land is too rough or wet.
pub fn city_site(gen: &TerrainGenerator, cx: i32, cz: i32) -> Option<i32> {
    let cache = SITE_CACHE.get_or_init(|| RwLock::new(FxHashMap::default()));
    let key = (gen.seed(), gen.preset(), cx, cz);
    if let Some(&site) = cache.read().get(&key) {
        return site;
    }
    let mut heights = Vec::with_capacity(13);
    let reach = CITY_HALF;
    for &(dx, dz) in &[
        (0, 0), (-reach, -reach), (reach, -reach), (-reach, reach), (reach, reach),
        (0, -reach), (0, reach), (-reach, 0), (reach, 0),
        (-reach / 2, -reach / 2), (reach / 2, reach / 2), (-reach / 2, reach / 2), (reach / 2, -reach / 2),
    ] {
        heights.push(gen.surface_height(cx + dx, cz + dz));
    }
    let min = *heights.iter().min().unwrap_or(&0);
    let max = *heights.iter().max().unwrap_or(&0);
    let mut sorted = heights.clone();
    sorted.sort_unstable();
    let level = sorted[sorted.len() / 2].max(SEA_LEVEL + 2);
    let site = (max - min <= 16 && min >= SEA_LEVEL - 1).then_some(level);
    let mut w = cache.write();
    if w.len() > 512 {
        w.clear();
    }
    w.insert(key, site);
    site
}
