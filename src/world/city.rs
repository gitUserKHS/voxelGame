//! Procedural modern cities: a 9×9 grid of lots between asphalt streets.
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

pub const LOTS_PER_SIDE: i32 = 9;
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
pub const FOUNDATION_DEPTH: i32 = 26;
pub const VERGE: i32 = 12;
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
    Observatory,
    Waterfront,
    Avenue,
    Wild,
    /// Part of a special site of the metropolis (central park, stadium, …).
    Landmark,
}

impl LotKind {
    pub const ALL: [LotKind; 15] = [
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
        LotKind::Observatory,
        LotKind::Waterfront,
        LotKind::Avenue,
        LotKind::Wild,
        LotKind::Landmark,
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
            LotKind::Observatory => "별빛 전망대",
            LotKind::Waterfront => "강변 산책로",
            LotKind::Avenue => "사선 대로",
            LotKind::Wild => "자연 녹지",
            LotKind::Landmark => "도시 명소",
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
            LotKind::Observatory => "⭐",
            LotKind::Waterfront => "≈",
            LotKind::Avenue => "↗",
            LotKind::Wild => " ",
            LotKind::Landmark => "✦",
        }
    }

    pub const fn max_level(self) -> u8 {
        match self {
            LotKind::Vacant | LotKind::Park | LotKind::CityHall | LotKind::Observatory | LotKind::Waterfront | LotKind::Avenue | LotKind::Wild | LotKind::Landmark => 1,
            LotKind::Barracks => 3,
            _ => 4,
        }
    }

    /// Lot kinds a developer or the mayor can build on an empty lot.
    pub const fn buildable(self) -> bool {
        !matches!(self, LotKind::Vacant | LotKind::CityHall | LotKind::Observatory) && !self.corridor()
    }

    pub const fn corridor(self) -> bool {
        matches!(self, Self::Waterfront | Self::Avenue | Self::Wild | Self::Landmark)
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
            LotKind::Observatory => [164, 115, 212],
            LotKind::Waterfront => [43, 127, 170],
            LotKind::Avenue => [78, 97, 92],
            LotKind::Wild => [43, 66, 51],
            LotKind::Landmark => [242, 206, 120],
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
            LotKind::CityHall => 15,
            LotKind::Observatory => 60,
            LotKind::Waterfront | LotKind::Avenue | LotKind::Wild | LotKind::Landmark => return 0,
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

// Keep the old 25 addresses (including every resident, firm and construction site)
// in place. Append the two outer rings in row order.
pub const CORE_LOTS: usize = 25;
pub const fn lot_index(col: i32, row: i32) -> usize {
    let prior_core = if row < 2 { 0 } else if row > 6 { 25 } else {
        (row - 2) * 5 + if col < 2 { 0 } else if col > 6 { 5 } else { col - 2 }
    };
    if col >= 2 && col <= 6 && row >= 2 && row <= 6 {
        prior_core as usize
    } else {
        CORE_LOTS + (row * LOTS_PER_SIDE + col - prior_core) as usize
    }
}

const POSITIONS: [(i32, i32); LOT_COUNT] = {
    let mut positions = [(0, 0); LOT_COUNT];
    let mut n = 0;
    while n < LOT_COUNT as i32 {
        let (col, row) = (n % LOTS_PER_SIDE, n / LOTS_PER_SIDE);
        positions[lot_index(col, row)] = (col, row);
        n += 1;
    }
    positions
};

pub fn lot_grid(index: usize) -> (i32, i32) { POSITIONS[index] }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum District { Center, Works, Campus, Garden, Bazaar }

impl District {
    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "중앙 업무지구",
            Self::Works => "산업단지",
            Self::Campus => "연구단지",
            Self::Garden => "정원 주택가",
            Self::Bazaar => "시장 거리",
        }
    }
}

/// Districts rotate around the historic core with the city's seed.
pub fn district(seed: u64, index: usize) -> District {
    if index < CORE_LOTS { return District::Center; }
    let (col, row) = lot_grid(index);
    let (x, z) = (col - 4, row - 4);
    let side = if z < -x.abs() { 0 } else if x >= z.abs() { 1 } else if z > x.abs() { 2 } else { 3 };
    [District::Works, District::Campus, District::Garden, District::Bazaar][(side + (seed >> 36) as usize) % 4]
}

fn outer_lot(seed: u64, index: usize, hash: u64) -> LotState {
    use LotKind::*;
    let (col, row) = lot_grid(index);
    let along = if (col - 4).abs() > (row - 4).abs() { row } else { col };
    let outer = col == 0 || row == 0 || col == 8 || row == 8;
    let mut style = (hash >> 32) as u32;
    let roll = hash % 10;
    let (kind, level) = match district(seed, index) {
        District::Works if along == 4 => (PowerPlant, if outer { 3 } else { 2 }),
        District::Works if along == 3 || along == 5 => {
            style = (style & !1) | u32::from(along == 5);
            (Factory, 2)
        }
        District::Works => ([Housing, Vacant, Factory, Housing, Shop][roll as usize % 5], 1),
        District::Campus if along == 4 && !outer => (Office, 4),
        District::Campus if along == 4 || along == 3 && !outer => (TechLab, 3),
        District::Campus => ([Housing, Park, Office, Housing, TechLab][roll as usize % 5], 1 + (hash >> 12) as u8 % 3),
        District::Garden if along == 4 || roll < 3 => (Park, 1),
        District::Garden => (Housing, if outer { 1 } else { 2 + (hash >> 10) as u8 % 3 }),
        District::Bazaar if along == 4 && outer => (Vacant, 1),
        District::Bazaar if along == 4 || roll < 4 => (Shop, 1 + (hash >> 7) as u8 % 2),
        District::Bazaar => (Housing, 2 + (hash >> 8) as u8 % 2),
        District::Center => unreachable!(),
    };
    LotState::new(kind, level.min(kind.max_level()), style)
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
        if i >= CORE_LOTS {
            *lot = outer_lot(seed, i, h);
            continue;
        }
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
    plan_waterfront(seed, &mut lots);
    lots
}

/// East-west waterway, three crossings and a diagonal commercial spine.
/// Parcel boundaries are kept only for addresses and construction safety.
pub const BRIDGES: [i32; 3] = [-50, 10, 50];
pub const RIVER_Z: i32 = -40;

pub fn avenue_z(seed: u64, x: i32) -> i32 {
    let run = if seed & 1 == 0 { x } else { -x };
    34 + ((seed >> 14) % 5) as i32 - run.div_euclid(2)
}

fn plan_waterfront(seed: u64, lots: &mut [LotState; LOT_COUNT]) {
    use LotKind::*;
    for (i, lot) in lots.iter_mut().enumerate() {
        let (col, row) = lot_grid(i);
        let (x, z) = ((col - 4) * PERIOD, (row - 4) * PERIOD);
        let corner = x.abs() + z.abs();
        let cutoff = 115 + 20 * (hash64(seed ^ (col/5 + 2*(row/5)) as u64) % 2) as i32;
        let kind = if z == RIVER_Z {
            Waterfront
        } else if corner > cutoff {
            Wild
        } else if (z - avenue_z(seed, x)).abs() <= 17 {
            Avenue
        } else { continue };
        *lot = LotState::new(kind, 1, 0);
    }
    // The arc of towers across the river forms a distinct second skyline.
    for (x, z, kind, level) in [
        (-60,-60,Park,1), (60,-60,Shop,2), (-40,-60,Office,3), (-20,-60,Housing,3), (0,-60,Office,4),
        (20,-60,TechLab,3), (40,-60,Office,3), (0,-80,Observatory,1),
        (-20,-20,Housing,3), (20,-20,Housing,3), (0,-20,Shop,2),
        (-20,0,Shop,2), (20,0,Office,4),
    ] {
        let i = lot_index(4+x/20,4+z/20);
        lots[i] = LotState::new(kind,level,hash64(seed ^ i as u64) as u32);
    }
    // Keep essential industries even if an old parcel became a public right of way.
    for (kind,level,parity) in [(Barracks,2,0), (PowerPlant,3,0), (Factory,2,0), (Factory,2,1), (Vacant,1,0)] {
        if lots.iter().any(|l| l.kind == kind && (kind != Factory || l.style % 2 == parity)) { continue; }
        if let Some((i,lot)) = lots.iter_mut().enumerate().rev().find(|(i,l)| {
            *i >= CORE_LOTS && matches!(l.kind, Housing | Park | Shop) && (*i != lot_index(4,0))
        }) {
            *lot = LotState::new(kind,level,(hash64(seed ^ i as u64) as u32 & !1) | parity);
        }
    }
}

/// World coordinates of lot `index`'s corner (lot-local 0,0) at street level.
pub fn lot_origin(center: IVec3, index: usize) -> IVec3 {
    let (col, row) = lot_grid(index);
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
    (col < LOTS_PER_SIDE && row < LOTS_PER_SIDE).then_some(lot_index(col, row))
}

pub fn inside_city(center: IVec3, x: i32, z: i32, margin: i32) -> bool {
    let bounds = -CITY_HALF - margin..CITY_HALF + margin;
    bounds.contains(&(x - center.x)) && bounds.contains(&(z - center.z))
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
    if y > state.height() { return block_id::AIR; }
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
    use LotKind::*;
    // A continuous ladder shaft, including through floor slabs. Keep the adjacent
    // landing clear on every level, and leave a solid back wall for the ladder.
    let roof = match state.kind {
        Housing => [2, 4, 7, 11][l as usize - 1] * 3,
        Office => 12 * l,
        Shop => [1, 2, 2, 3][l as usize - 1] * 4,
        CityHall => 10,
        TechLab => 4 + 4 * l,
        _ => 0,
    };
    if y <= roof && z == 7 {
        let wall = if state.kind == Office { 3 } else { 2 };
        if x == wall { return block_id::STEEL_FRAME; }
        if x == wall + 1 { return block_id::LADDER; }
    }
    match state.kind {
        Observatory => observatory(x, y, z),
        Wild | Avenue | Waterfront | Landmark => block_id::AIR,
        LotKind::Vacant => {
            let stack = (x, z) == (4, 11) && y <= 2 || (x, z) == (5, 11) && y == 1;
            if stack { block_id::CRATE } else { block_id::AIR }
        }
        LotKind::Park => park_block(s, x, y, z),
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

/// A fluted four-sided tower with two cantilevered galleries and a golden crown.
fn observatory(x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    let (u, v) = ((2 * x - 15).abs() / 2, (2 * z - 15).abs() / 2);
    let r = u.max(v);
    if r == 7 { return AIR; }
    if y > 49 {
        let width = (59 - y).max(0) / 2;
        return if r > width { AIR } else if y == 60 { GLOW_CRYSTAL }
            else if u == v || y % 2 == 0 { SUN_TILE } else { TIDEGLASS };
    }
    let radius = match y {
        1..=6 | 23..=27 | 44..=49 => 6,
        7..=10 | 28..=30 => 4,
        _ => 3,
    };
    if r > radius { return AIR; }
    if (x,z) == (6,7) { return STEEL_FRAME; }
    if (x,z) == (7,7) && y < 49 { return LADDER; }
    if matches!(y, 6 | 23 | 27 | 44 | 49) || radius <= 4 && y % 4 == 0 {
        return if r == radius { SUN_TILE } else { LIMESTONE };
    }
    if y == 45 && (x,z) == (10,9) { return TREASURE_CHEST; }
    if y == 1 && (x,z) == (10,9) { return SERVER_RACK; }
    if r < radius { return AIR; }
    if y < 5 && u.min(v) == 0 { return AIR; }
    if y == 5 || y == 26 || y == 48 { return NEON_SIGN; }
    if u == v || u.min(v) == 2 { return LIMESTONE; }
    if radius == 6 && y > 20 { return if y == 24 || y == 45 { STEEL_FRAME } else { AIR }; }
    if u.min(v) == 0 { LIT_WINDOW } else { CURTAIN_WALL }
}

fn park_block(s: u64, x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    // Two rows of flowering pergolas flank the central walk.
    if s % 3 == 0 {
        let d = (x - if x < 8 { 4 } else { 11 }).abs();
        if d <= 2 && (2..=13).contains(&z) {
            if d == 2 && z % 5 == 2 && y <= 4 { return RUNE_WOOD; }
            if y == 4 && (z % 5 == 2 || d == 2) { return OAK_PLANKS; }
            if y == 5 && (d == 2 || z % 5 == 2) { return CHERRY_LEAVES; }
            if y == 3 && d == 0 && z % 5 == 2 { return AMBER_LANTERN; }
            if y == 1 && d < 2 && z % 5 == 2 { return OAK_PLANKS; }
        }
        return AIR;
    }
    for &(tx, tz) in &[(3, 3), (12, 3), (3, 12), (12, 12)] {
        let (dx, dz) = (x - tx, z - tz);
        if dx == 0 && dz == 0 && y <= 4 {
            return block_id::LOG;
        }
        let r2 = dx * dx + dz * dz + (y - 5) * (y - 5);
        if (3..=7).contains(&y) && r2 <= 6 {
            return if s % 3 == 1 { block_id::AUTUMN_LEAVES_GOLD } else { block_id::LEAVES };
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
    // Low-rise row houses get pitched tile roofs. Taller blocks have balcony gardens.
    if l <= 2 && s % 2 == 0 && y > top && (1..=14).contains(&z) {
        let pitch = 4 - (2*x - 15).abs() / 4;
        if y == top + pitch { return if s % 4 == 0 { block_id::TERRACOTTA_RED } else { block_id::BASALT }; }
        if y < top + pitch && (z == 2 || z == 13) { return block_id::TERRACOTTA_CREAM; }
        return block_id::AIR;
    }
    if l >= 3 && (z == 1 || z == 14) && (3..=12).contains(&x) && y <= top {
        if y % 3 == 0 { return block_id::LIMESTONE; }
        if y > 3 && y % 3 == 1 && matches!(x, 3 | 4 | 11 | 12) {
            return if s % 2 == 0 { block_id::CHERRY_LEAVES } else { block_id::LEAVES };
        }
    }
    if y <= top && y % 3 == 1 && (x == 4 || x == 11) && z == 4 { return block_id::BOOKSHELF; }
    if y <= top && y % 3 == 1 && x == 10 && z == 10 { return block_id::OAK_PLANKS; }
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
    if y == 4 && (2..=13).contains(&x) && (13..=14).contains(&z) {
        return if x % 2 == 0 { block_id::WOOL } else if s % 2 == 0 { block_id::TERRACOTTA_RED } else { block_id::TERRACOTTA_OCHRE };
    }
    if y == 1 && (x == 4 || x == 11) && (8..=10).contains(&z) {
        return if z == 10 { block_id::SERVER_RACK } else { block_id::BOOKSHELF };
    }
    if s % 2 == 1 && y <= 3 && (z == z1 || x == x0 || x == x1) && (8..=12).contains(&z) && (2..=13).contains(&x) {
        return if x == 2 || x == 13 { block_id::BRICKS } else { block_id::AIR };
    }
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
    // Glass setback towers, a broad podium, or a narrow rectangular high-rise.
    let lo = match s % 3 {
        0 if y <= top / 3 => 1,
        0 if y <= top * 2 / 3 => 2,
        1 if y <= 6 => 1,
        _ => 3,
    };
    let hi = 15 - lo;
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
    if y == 1 && (x == 5 || x == 10) && z == 10 { return block_id::SERVER_RACK; }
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
            1..=3 if edge => if y == 2 && x != 6 && x % 2 == 0 && z == 8 { block_id::CURTAIN_WALL } else if z == 8 && x == 6 && y <= 2 { block_id::AIR } else { block_id::BRICKS },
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

/// Route cross-river commuters to a bridge approach, then along the deck.
/// Coordinates are relative to the city center, at the center of each voxel.
pub fn crossing_waypoint(x: f64, z: f64, goal_z: f64) -> Option<(f64, f64)> {
    let north = goal_z < f64::from(RIVER_Z);
    let (near, far) = if north { (-27.5, -52.5) } else { (-52.5, -27.5) };
    if (north && z <= far + 1.0) || (!north && z >= far - 1.0) { return None; }
    let bridge = BRIDGES.into_iter().map(|b| f64::from(b)+0.5)
        .min_by(|a,b| (a-x).abs().total_cmp(&(b-x).abs()))?;
    let approaching = if north { z >= near } else { z <= near };
    if approaching && (x-bridge).abs() > 2.5 {
        Some((bridge,near))
    } else {
        Some((bridge,far + if north { -3.0 } else { 3.0 }))
    }
}

/// The freight concourse runs under the first street south of city hall.
/// Its three open stairs rise westward. The two side aisles stay continuous.
fn freight_line(x: i32, y: i32, z: i32) -> Option<BlockId> {
    use block_id::*;
    if !(-85..=85).contains(&x) || !(5..=14).contains(&z) || !(-9..=5).contains(&y) {
        return None;
    }
    let step = x - (if x < -35 { -70 } else if x > 35 { 70 } else { 0 });
    if (0..=8).contains(&step) && (9..=10).contains(&z) {
        return Some(if y == -step { LIMESTONE } else if y < -step { STONE }
            else if y <= -2 || step <= 4 { AIR } else if y < 0 { CONCRETE }
            else if y == 0 { ASPHALT } else { AIR });
    }
    if (z == 8 || z == 11) && (0..=5).contains(&step) && y >= -1 {
        return Some(match y {
            -1..=0 => CONCRETE,
            1 if step == 0 => SERVER_RACK,
            1..=4 if step == 1 || step == 5 => STEEL_FRAME,
            5 => NEON_SIGN,
            1 => LIMESTONE,
            _ => AIR,
        });
    }
    if (1..=5).contains(&step) && (9..=10).contains(&z) && y == 5 { return Some(TIDEGLASS); }
    if y > -2 { return None; }
    let bay = x.rem_euclid(10);
    Some(match y {
        -9 => STONE,
        -8 if z == 8 || z == 11 => SUN_TILE,
        -8 => CONCRETE,
        -2 if bay == 0 && (z == 7 || z == 12) => AMBER_LANTERN,
        -2 => STEEL_FRAME,
        _ if x.abs() == 85 || z == 5 || z == 14 =>
            if bay == 0 { STEEL_FRAME } else if y == -4 { TERRACOTTA_OCHRE } else { BRICKS },
        -7 if x.abs() == 83 && z == 9 => TREASURE_CHEST,
        -7..=-6 if (x.abs() == 82 || x.abs() == 83) && (z == 8 || z == 10) => CRATE,
        -7 if bay == 4 && (z == 6 || z == 13) => CRATE,
        _ => AIR,
    })
}

/// Vary the bank line and the width independently, keeping a continuous
/// embankment between the water and the nearest developable parcel.
pub fn banks(seed: u64, x: i32) -> (i32,i32) {
    let phase = (seed % 628) as f32 * 0.01;
    let bend = ((x as f32 * 0.068 + phase).sin() * 3.0).round() as i32;
    let half = 9 + ((x as f32 * 0.12 - phase).cos() * 1.5).round() as i32;
    let taper = (x.abs() - 75).max(0);
    let width = (half - taper / 2).max(0);
    ((RIVER_Z + bend - width).max(-51), (RIVER_Z + bend + width).min(-29))
}

fn riverside(seed: u64, x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    let (north,south) = banks(seed,x);
    let along = (z - RIVER_Z).abs();
    let water = z > north && z < south && x.abs() < 88;
    let crossing = BRIDGES.into_iter().find(|b| (x-b).abs() <= 4);
    if let Some(bridge) = crossing {
        let side = (x-bridge).abs();
        let suspension = bridge == 10;
        let beam = if suspension { STEEL_FRAME } else { LIMESTONE };
        if y == 0 {
            return if side >= 3 { LIMESTONE } else if side == 0 && along % 5 < 3 { ROAD_MARKING } else { ASPHALT };
        }
        if y == -1 { return beam; }
        if side == 4 {
            if suspension {
                if along >= 8 && along <= 9 && y <= 20 {
                    return if y == 20 { AMBER_LANTERN } else if y % 5 == 0 { SUN_TILE } else { BRICKS };
                }
                // One continuous stepped cable and spaced suspenders. At the
                // end piers the cable meets the masonry, leaving the skyline open.
                if along < 8 {
                    let cable = |d: i32| 5 + (d * d * 12) / 64;
                    if (cable(along)..cable(along+1).max(cable(along)+1)).contains(&y)
                        || along % 3 == 0 && (2..cable(along)).contains(&y) {
                        return STEEL_FRAME;
                    }
                }
            } else if along == 8 && (1..=4).contains(&y) {
                return if y == 4 { AMBER_LANTERN } else { BRICKS };
            }
            if y == 1 && along < 11 { return beam; }
        }
        if suspension && (8..=9).contains(&along) && (y == 18 || y == 14 || y == 8 + side) {
            return if y == 14 { SUN_TILE } else { BRICKS };
        }
        if y > 0 { return AIR; }
        if !suspension && y < -1 && y >= -2 - along * along / 18 { return beam; }
    }
    if water {
        let pier = (x.abs() == 28 || x.abs() == 32) && z >= south - 5;
        if x.abs() == 30 && z == south - 6 && (-3..=0).contains(&y) { return LADDER; }
        if x.abs() == 30 && z == south - 5 && (-7..=0).contains(&y) { return LOG; }
        return match y {
            0 if (28..=32).contains(&x.abs()) && z >= south - 5 => OAK_PLANKS,
            -7..=-1 if pier && z == south-5 => LOG,
            -7..=-4 => WATER,
            -8 => if x % 4 == 0 { CLAY } else { GRAVEL },
            _ if y < -8 => STONE,
            _ => AIR,
        };
    }
    let edge = z == north || z == south;
    if y < 0 { return if edge || x.abs() >= 87 { BRICKS } else { STONE }; }
    if y == 0 { return if edge { LIMESTONE } else { OAK_PLANKS }; }
    if edge && x.rem_euclid(10) == 0 && y <= 3 {
        return if y == 3 { AMBER_LANTERN } else { STEEL_FRAME };
    }
    if edge && y == 1 && x.abs() % 20 < 5 { return OAK_PLANKS; }
    AIR
}

/// Narrow triangular buildings follow the diagonal instead of the lot grid.
fn avenue_block(seed: u64, x: i32, y: i32, z: i32, street: bool) -> BlockId {
    use block_id::*;
    let d = (z - avenue_z(seed,x)).abs();
    let u = (x + CITY_HALF).rem_euclid(PERIOD) - STREET;
    let v = (z + CITY_HALF).rem_euclid(PERIOD) - STREET;
    if y == 0 {
        return match d {
            0 if x.rem_euclid(7) < 4 => ROAD_MARKING,
            0..=3 => ASPHALT,
            4..=5 => LIMESTONE,
            _ if street => ASPHALT,
            _ if d >= 9 => CONCRETE,
            _ => GRASS,
        };
    }
    if street { return AIR; }
    if d == 5 && x.rem_euclid(12) == 0 && y <= 4 {
        return if y == 4 { AMBER_LANTERN } else { STEEL_FRAME };
    }
    if d >= 9 && (1..=14).contains(&u) && (1..=14).contains(&v) {
        let h = hash64(seed ^ ((x+CITY_HALF)/PERIOD) as u64);
        let top = 6 + (h % 5) as i32 * 3;
        if y > top { return AIR; }
        let edge = d == 9 || u == 1 || v == 1 || u == 14 || v == 14;
        if y == top { return LIMESTONE; }
        if edge {
            if d == 9 && y <= 2 && (6..=9).contains(&u) { return AIR; }
            if y % 3 == 0 { return if h % 2 == 0 { BRICKS } else { TERRACOTTA_CREAM }; }
            if (x+z).rem_euclid(5) == 0 { return LIT_WINDOW; }
            return CURTAIN_WALL;
        }
        if y % 3 == 0 { return CONCRETE; }
    }
    if d == 7 && y == 1 { return if x.rem_euclid(4) == 0 { WILDFLOWER_CORAL } else { LEAVES }; }
    AIR
}

/// Rounded union of inhabited blocks. Streets terminate at the last
/// frontage and terrain returns between the ends of neighboring districts.
pub fn boundary_distance(lots: &[LotState; LOT_COUNT], x: i32, z: i32) -> i32 {
    let col = (x + CITY_HALF).div_euclid(PERIOD);
    let row = (z + CITY_HALF).div_euclid(PERIOD);
    let mut nearest = i32::MAX;
    for j in (row-2).max(0)..=(row+1).min(8) {
        for i in (col-2).max(0)..=(col+1).min(8) {
            if lots[lot_index(i,j)].kind == LotKind::Wild { continue; }
            let a = x - (i-4)*PERIOD;
            let b = z - (j-4)*PERIOD;
            let dx = (a.max(-a-1) - 7).max(0);
            let dz = (b.max(-b-1) - 7).max(0);
            nearest = nearest.min(dx*dx + dz*dz);
        }
    }
    (nearest as f32).sqrt().ceil() as i32 - STREET
}

/// Blend the street datum into natural slopes using the same cached column
/// samples as the terrain generator. Keep four gravel trails out to the hills.
pub(crate) fn stamp_verge(section: &mut Section, center: IVec3, seed: u64, gen: &TerrainGenerator) {
    use block_id::*;
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;
    if oy > center.y + CLEAR_HEIGHT || oy + SECTION_SIZE_I32 <= center.y - FOUNDATION_DEPTH { return; }
    let lots = initial_lots(seed);
    let cols = gen.column_chunk(section.coord.x, section.coord.z);
    for z in 0..SECTION_SIZE_I32 {
        for x in 0..SECTION_SIZE_I32 {
            let (dx, dz) = (ox + x - center.x, oz + z - center.z);
            let distance = boundary_distance(&lots, dx, dz);
            if !(1..=VERGE).contains(&distance) { continue; }
            let natural = cols.get(x as usize + 1, z as usize + 1).surface;
            let delta = (natural.max(SEA_LEVEL) - center.y).clamp(-FOUNDATION_DEPTH+3, CLEAR_HEIGHT-1);
            // Keep the continuous walking loop level, then grade the bank.
            let grade = center.y + delta * (distance - 4).max(0) / (VERGE - 4);
            let walk = (2..=4).contains(&distance);
            let trail = (8..=11).contains(&dx) || (8..=11).contains(&dz);
            let lamp = distance == 5 && !trail && (dx + dz).rem_euclid(17) == 0;
            let hedge = distance == 1 && !trail && dx.rem_euclid(20).abs_diff(10) > 2
                && dz.rem_euclid(20).abs_diff(10) > 2 && (dz - avenue_z(seed,dx)).abs() > 5;
            for y in 0..SECTION_SIZE_I32 {
                let h = y + oy;
                if h > center.y + CLEAR_HEIGHT || h < center.y - FOUNDATION_DEPTH { continue; }
                let id = if h > grade {
                    match h - grade {
                        1..=2 if lamp => RUNE_WOOD,
                        3 if lamp => AMBER_LANTERN,
                        1 if hedge => LEAVES,
                        _ => AIR,
                    }
                } else if h == grade {
                    if walk { if distance == 3 { TERRACOTTA_OCHRE } else { SANDSTONE } }
                    else if trail { GRAVEL } else if grade <= SEA_LEVEL + 1 { SAND } else { GRASS }
                } else if h >= grade - 2 { DIRT } else {
                    let old = section.get(x as usize, y as usize, z as usize);
                    if old != AIR && !is_fluid(old) { continue; }
                    STONE
                };
                section.set(x as usize, y as usize, z as usize, id);
            }
        }
    }
}

/// What the generated city puts at a world cell.
enum CityCell {
    Set(BlockId),
    /// Fill caves and water under the city, keep natural rock and ores.
    Solidify,
    Keep,
}

fn city_cell(center: IVec3, seed: u64, lots: &[LotState; LOT_COUNT], x: i32, y: i32, z: i32) -> CityCell {
    let lx = x - (center.x - CITY_HALF);
    let lz = z - (center.z - CITY_HALF);
    if !(0..CITY_SPAN).contains(&lx) || !(0..CITY_SPAN).contains(&lz) {
        return CityCell::Keep;
    }
    let ly = y - center.y;
    if ly < -FOUNDATION_DEPTH || ly > CLEAR_HEIGHT {
        return CityCell::Keep;
    }
    if let Some(id) = freight_line(x - center.x, ly, z - center.z) {
        return CityCell::Set(id);
    }
    let (dx,dz) = (x-center.x,z-center.z);
    if (-52..=-29).contains(&dz) && ly >= -9 {
        return CityCell::Set(riverside(seed,dx,ly,dz));
    }
    if ly < -3 {
        return CityCell::Solidify;
    }
    if ly < 0 {
        return CityCell::Set(if ly == -1 { block_id::DIRT } else { block_id::STONE });
    }
    let street_x = lx % PERIOD < STREET;
    let street_z = lz % PERIOD < STREET;
    let street = street_x || street_z;
    let avenue = if street {
        (dz - avenue_z(seed, dx)).abs() <= 5
    } else {
        lots[lot_index(lx / PERIOD, lz / PERIOD)].kind == LotKind::Avenue
    };
    if avenue { return CityCell::Set(avenue_block(seed,dx,ly,dz,street)); }
    if street {
        if ly > 0 {
            return CityCell::Set(block_id::AIR);
        }
        let (along, across) = if street_x { (lz % PERIOD, lx % PERIOD) } else { (lx % PERIOD, lz % PERIOD) };
        if (along == STREET || along == PERIOD - 1) && across % 2 == 0 {
            return CityCell::Set(block_id::LIMESTONE);
        }
        let marking = street_x && !street_z && across == 2 && along % 6 < 4;
        return CityCell::Set(if marking { block_id::ROAD_MARKING } else { block_id::ASPHALT });
    }
    let col = lx / PERIOD;
    let row = lz / PERIOD;
    let index = lot_index(col, row);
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
    for lz in 0..SECTION_SIZE_I32 {
        for lx in 0..SECTION_SIZE_I32 {
            if boundary_distance(&lots, ox+lx-center.x, oz+lz-center.z) > 0 { continue; }
            for ly in 0..SECTION_SIZE_I32 {
                let y = oy + ly;
                if y <= WORLD_MIN_Y || y > WORLD_MAX_Y { continue; }
                let (xu, yu, zu) = (lx as usize, ly as usize, lz as usize);
                match city_cell(center, seed, &lots, ox + lx, y, oz + lz) {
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
    // Use the original core samples for street Y so existing cities stay anchored.
    let reach = 52;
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
    let viable = max - min <= 16 && min >= SEA_LEVEL - 1 && level + CLEAR_HEIGHT <= WORLD_MAX_Y;
    let site = (viable && (-2i32..=2).all(|i| (-2i32..=2).all(|j| {
        i.abs().max(j.abs()) < 2 || (gen.surface_height(cx + i * 46, cz + j * 46) - level).abs() <= 22
    }))).then_some(level);
    let mut w = cache.write();
    if w.len() > 512 {
        w.clear();
    }
    w.insert(key, site);
    site
}
