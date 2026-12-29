//! The metropolis of a City world: 21×21 lots, boulevards, a great river, an elevated
//! monorail ring and skyscrapers, all as pure functions of the world seed.
//!
//! Terrain generation and the runtime builder (construction, demolition and
//! redevelopment driven by the city simulation) share [`building_block`], so a lot
//! always looks the same whether it was generated or rebuilt.

use crate::world::block::{block_id, is_fluid};
use crate::world::city::{self, LotKind, LotState};
pub use crate::world::city::LOT_SIZE;
use crate::world::terrain::hash64;
use crate::world::types::{BlockId, IVec3, Section, SECTION_SIZE_I32, SEA_LEVEL, WORLD_MIN_Y};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use std::sync::{Arc, OnceLock};

pub const LOTS_PER_SIDE: i32 = 21;
pub const LOT_COUNT: usize = (LOTS_PER_SIDE * LOTS_PER_SIDE) as usize;
pub const STREET: i32 = 4;
pub const BOULEVARD: i32 = 10;
/// Gaps between lots that are wide boulevards instead of streets.
pub const WIDE_GAPS: [i32; 4] = [3, 8, 13, 18];
pub const SPAN: i32 = LOTS_PER_SIDE * LOT_SIZE + (LOTS_PER_SIDE + 1 - 4) * STREET + 4 * BOULEVARD;
pub const HALF: i32 = SPAN / 2;
/// Street level of the metropolis. The river surface lies five blocks lower.
pub const STREET_Y: i32 = SEA_LEVEL + 5;
pub const CENTER: IVec3 = IVec3::new(0, STREET_Y, 0);
/// Tallest ordinary building above the street, including its crown.
pub const MAX_BUILDING_HEIGHT: i32 = 190;
/// Highest generated block above the street (the spire of the grand tower).
pub const TOP: i32 = 236;
const CLEARED: i32 = 42;
const FOUNDATION: i32 = 26;
pub const CITY_HALL_LOT: usize = lot_index(10, 10);
/// Middle of the river in city coordinates.
pub const RIVER_Z: i32 = -106;
/// Lot rows given over to the river and its embankments.
const RIVER_ROWS: std::ops::RangeInclusive<i32> = 4..=6;

pub const fn lot_index(col: i32, row: i32) -> usize {
    (row * LOTS_PER_SIDE + col) as usize
}

pub fn lot_grid(index: usize) -> (i32, i32) {
    (index as i32 % LOTS_PER_SIDE, index as i32 / LOTS_PER_SIDE)
}

const fn wide(gap: i32) -> bool {
    gap == 3 || gap == 8 || gap == 13 || gap == 18
}

pub const fn gap_width(gap: i32) -> i32 {
    if wide(gap) { BOULEVARD } else { STREET }
}

/// Offset of gap `g`'s first block from the city's north-west corner.
pub const fn gap_start(g: i32) -> i32 {
    let mut at = g * LOT_SIZE;
    let mut i = 0;
    while i < g {
        at += gap_width(i);
        i += 1;
    }
    at
}

/// Offset of lot column (or row) `c`'s first block from the city's north-west corner.
pub const fn lot_start(c: i32) -> i32 {
    gap_start(c) + gap_width(c)
}

/// One step along a city axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    Lot(i32, i32),
    Gap(i32, i32),
}

const AXIS: [Axis; SPAN as usize] = {
    let mut table = [Axis::Gap(0, 0); SPAN as usize];
    let mut g = 0;
    while g <= LOTS_PER_SIDE {
        let mut u = 0;
        while u < gap_width(g) {
            table[(gap_start(g) + u) as usize] = Axis::Gap(g, u);
            u += 1;
        }
        if g < LOTS_PER_SIDE {
            let mut v = 0;
            while v < LOT_SIZE {
                table[(lot_start(g) + v) as usize] = Axis::Lot(g, v);
                v += 1;
            }
        }
        g += 1;
    }
    table
};

/// Classifies a city-relative coordinate (0 = city center).
pub fn axis(d: i32) -> Option<Axis> {
    let i = d + HALF;
    (0..SPAN).contains(&i).then(|| AXIS[i as usize])
}

/// City-relative coordinate of the middle of a gap.
pub fn gap_center(g: i32) -> f64 {
    f64::from(gap_start(g) - HALF) + f64::from(gap_width(g)) * 0.5
}

/// Special sites that join several lots and the streets between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    CentralPark,
    GrandTower,
    Plaza,
    Stadium,
    FunPark,
}

impl Site {
    pub const ALL: [Site; 5] = [Site::CentralPark, Site::GrandTower, Site::Plaza, Site::Stadium, Site::FunPark];

    pub const fn label(self) -> &'static str {
        match self {
            Site::CentralPark => "중앙공원",
            Site::GrandTower => "하늘탑",
            Site::Plaza => "시민광장",
            Site::Stadium => "별빛 경기장",
            Site::FunPark => "강변 관람차",
        }
    }

    /// Lot columns and rows it covers: first column, first row, last column, last row.
    pub const fn lots(self) -> (i32, i32, i32, i32) {
        match self {
            Site::CentralPark => (3, 8, 7, 12),
            Site::GrandTower => (11, 8, 12, 9),
            Site::Plaza => (9, 11, 11, 12),
            Site::Stadium => (14, 14, 16, 16),
            Site::FunPark => (9, 7, 11, 7),
        }
    }

    /// City-relative bounds, inclusive: x0, z0, x1, z1.
    pub const fn bounds(self) -> (i32, i32, i32, i32) {
        let (c0, r0, c1, r1) = self.lots();
        (lot_start(c0) - HALF, lot_start(r0) - HALF, lot_start(c1) - HALF + LOT_SIZE - 1, lot_start(r1) - HALF + LOT_SIZE - 1)
    }

    pub fn center(self) -> (i32, i32) {
        let (x0, z0, x1, z1) = self.bounds();
        ((x0 + x1 + 1) / 2, (z0 + z1 + 1) / 2)
    }

    const fn top(self) -> i32 {
        match self {
            Site::CentralPark => 16,
            Site::GrandTower => TOP,
            Site::Plaza => 14,
            Site::Stadium => 26,
            Site::FunPark => 32,
        }
    }
}

pub fn site_at(dx: i32, dz: i32) -> Option<Site> {
    Site::ALL.into_iter().find(|s| {
        let (x0, z0, x1, z1) = s.bounds();
        (x0..=x1).contains(&dx) && (z0..=z1).contains(&dz)
    })
}

pub fn site_of_lot(index: usize) -> Option<Site> {
    let (col, row) = lot_grid(index);
    Site::ALL.into_iter().find(|s| {
        let (c0, r0, c1, r1) = s.lots();
        (c0..=c1).contains(&col) && (r0..=r1).contains(&row)
    })
}

pub fn district(index: usize) -> &'static str {
    let (col, row) = lot_grid(index);
    let ring = (col - 10).abs().max((row - 10).abs());
    if let Some(site) = site_of_lot(index) {
        return site.label();
    }
    match (col, row) {
        (_, 4..=6) => "한물결 강변",
        (6..=14, 0..=3) => "강북 금융지구",
        (_, 0..=3) => "강북 연구단지",
        _ if ring <= 2 => "도심 업무지구",
        (15.., 12..) => "동남 산업단지",
        _ if ring <= 5 => "도심 주상복합",
        (..=8, 14..) => "남서 정원마을",
        _ => "주거지구",
    }
}

fn mix(seed: u64, a: i32, b: i32) -> u64 {
    hash64(seed ^ (a as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u32 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
}

/// Lot layout the generator stamps.
pub fn initial_lots(seed: u64) -> Arc<Vec<LotState>> {
    static CACHE: OnceLock<RwLock<FxHashMap<u64, Arc<Vec<LotState>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(lots) = cache.read().get(&seed) {
        return Arc::clone(lots);
    }
    let lots = Arc::new(plan_lots(seed));
    let mut w = cache.write();
    if w.len() > 8 {
        w.clear();
    }
    Arc::clone(w.entry(seed).or_insert(lots))
}

fn plan_lots(seed: u64) -> Vec<LotState> {
    use LotKind::*;
    let mut lots = Vec::with_capacity(LOT_COUNT);
    for i in 0..LOT_COUNT {
        let (col, row) = lot_grid(i);
        let h = mix(seed, col, row);
        let roll = (h % 100) as i32;
        let vary = (h >> 20) as i32 & 1;
        let (cx, cz) = (lot_start(col) + 8 - HALF, lot_start(row) + 8 - HALF);
        let corner = cx.abs() + cz.abs() + (h >> 40) as i32 % 18;
        let ring = (col - 10).abs().max((row - 10).abs());
        let (kind, level) = if site_of_lot(i).is_some() {
            (Landmark, 1)
        } else if RIVER_ROWS.contains(&row) {
            (Waterfront, 1)
        } else if corner > 345 {
            (Wild, 1)
        } else if ring <= 2 {
            if roll < 62 { (Office, 4) } else if roll < 86 { (Office, 3) } else { (Shop, 4) }
        } else if row <= 3 {
            if (6..=14).contains(&col) {
                if roll < 30 { (Office, 4) } else if roll < 62 { (Office, 3) } else if roll < 78 { (TechLab, 4) } else { (Housing, 4) }
            } else if roll < 34 { (TechLab, 2 + vary as u8) } else if roll < 76 { (Housing, 2 + vary as u8) } else if roll < 88 { (Park, 1) } else { (Shop, 2) }
        } else if col >= 15 && row >= 12 {
            if roll < 44 { (Factory, 2 + vary as u8) } else if roll < 54 { (PowerPlant, 3) } else if roll < 64 { (Vacant, 1) } else if roll < 88 { (Housing, 2) } else { (Shop, 2) }
        } else if ring <= 5 {
            if roll < 26 { (Office, 3) } else if roll < 40 { (Office, 2) } else if roll < 62 { (Housing, 4) } else if roll < 78 { (Housing, 3) } else if roll < 92 { (Shop, 3) } else { (Park, 1) }
        } else if ring <= 7 {
            if roll < 44 { (Housing, 3) } else if roll < 66 { (Housing, 2) } else if roll < 78 { (Shop, 2) } else if roll < 86 { (Office, 2) } else if roll < 94 { (Park, 1) } else { (Vacant, 1) }
        } else if roll < 66 { (Housing, 1) } else if roll < 78 { (Housing, 2) } else if roll < 86 { (Shop, 1) } else if roll < 94 { (Park, 1) } else { (Vacant, 1) };
        lots.push(LotState::new(kind, level, (h >> 32) as u32));
    }
    // Institutions and utilities every metropolis starts with.
    for (col, row, kind, level) in [
        (10, 10, CityHall, 1), (17, 8, Observatory, 1),
        (2, 9, Barracks, 3), (18, 9, Barracks, 3), (10, 18, Barracks, 2), (5, 3, Barracks, 2),
        (18, 13, PowerPlant, 4), (19, 12, PowerPlant, 4), (17, 14, PowerPlant, 4), (2, 15, PowerPlant, 2), (15, 2, PowerPlant, 3),
        (13, 9, Vacant, 1), (7, 14, Vacant, 1), (14, 18, Vacant, 1), (17, 11, Vacant, 1), (4, 15, Vacant, 1),
        (18, 15, Factory, 3), (17, 16, Factory, 3), (15, 13, Factory, 2), (16, 12, Factory, 2),
    ] {
        let i = lot_index(col, row);
        let mut style = lots[i].style;
        // Alternate steelworks and cement works.
        if kind == Factory { style = style & !1 | (col & 1) as u32; }
        lots[i] = LotState::new(kind, level, style);
    }
    lots
}

/// World coordinates of lot `index`'s corner (lot-local 0,0) at street level.
pub fn lot_origin(center: IVec3, index: usize) -> IVec3 {
    let (col, row) = lot_grid(index);
    IVec3::new(center.x - HALF + lot_start(col), center.y, center.z - HALF + lot_start(row))
}

/// Lot index containing a world column, if it is inside a lot (not a street).
pub fn lot_at(center: IVec3, x: i32, z: i32) -> Option<usize> {
    match (axis(x - center.x)?, axis(z - center.z)?) {
        (Axis::Lot(col, _), Axis::Lot(row, _)) => Some(lot_index(col, row)),
        _ => None,
    }
}

pub fn inside_city(center: IVec3, x: i32, z: i32, margin: i32) -> bool {
    (x - center.x).abs() < HALF + margin && (z - center.z).abs() < HALF + margin
}

/// Middle and half-width of the river at city-relative `dx`.
pub fn river(seed: u64, dx: f64) -> (f64, f64) {
    let phase = (seed % 628) as f64 * 0.01;
    // Bends stay gentle inside the city and swing wide in the countryside.
    let far = ((dx.abs() - 300.0) / 500.0).clamp(0.0, 1.0);
    let bend = (dx * 0.021 + phase).sin() * 5.0 + (dx * 0.0052 + phase * 2.0).sin() * 90.0 * far;
    let half = 14.0 + (dx * 0.031 - phase).cos() * 1.6 + 8.0 * far;
    (f64::from(RIVER_Z) + bend, half)
}

/// Half of the world height field near the metropolis: flat in the city, natural far out.
pub fn shape_terrain(seed: u64, x: i32, z: i32, natural: i32) -> (i32, f64) {
    let (dx, dz) = (f64::from(x - CENTER.x), f64::from(z - CENTER.z));
    let edge = f64::from(HALF) - 40.0;
    let (ax, az) = ((dx.abs() - edge).max(0.0), (dz.abs() - edge).max(0.0));
    let out = ((ax * ax + az * az).sqrt() - 58.0).max(0.0);
    let t = (out / 210.0).clamp(0.0, 1.0);
    let wild = t * t * (3.0 - 2.0 * t);
    let mut height = f64::from(STREET_Y) + (f64::from(natural) - f64::from(STREET_Y)) * wild;
    if dx.abs() < 2600.0 {
        let (mid, half) = river(seed, dx);
        let from_bank = (dz - mid).abs() - half;
        let bed = f64::from(SEA_LEVEL) - 7.0 + (from_bank / half + 1.0).clamp(0.0, 1.0) * 4.5;
        let slope = if dx.abs() < f64::from(HALF) { 7.0 } else { 34.0 };
        let k = (1.0 - from_bank / slope).clamp(0.0, 1.0);
        if from_bank <= 0.0 { height = bed.min(height); }
        else { height += (bed - height).min(0.0) * k * k * (3.0 - 2.0 * k); }
    }
    (height.round() as i32, wild)
}

/// Whether the city has built on a column (anything except wild corners).
fn built(lots: &[LotState], ax: Axis, az: Axis) -> bool {
    let open = |c: i32, r: i32| {
        (0..LOTS_PER_SIDE).contains(&c) && (0..LOTS_PER_SIDE).contains(&r) && lots[lot_index(c, r)].kind != LotKind::Wild
    };
    match (ax, az) {
        (Axis::Lot(c, _), Axis::Lot(r, _)) => open(c, r),
        (Axis::Gap(c, _), Axis::Lot(r, _)) => open(c - 1, r) || open(c, r),
        (Axis::Lot(c, _), Axis::Gap(r, _)) => open(c, r - 1) || open(c, r),
        (Axis::Gap(c, _), Axis::Gap(r, _)) => open(c - 1, r - 1) || open(c, r - 1) || open(c - 1, r) || open(c, r),
    }
}

/// True where natural trees must not grow: the city and a clear strip around it.
pub fn clears_nature(seed: u64, x: i32, z: i32, margin: i32) -> bool {
    let (dx, dz) = (x - CENTER.x, z - CENTER.z);
    if dx.abs() > HALF + margin || dz.abs() > HALF + margin {
        return false;
    }
    let lots = initial_lots(seed);
    [(0, 0), (margin, 0), (-margin, 0), (0, margin), (0, -margin), (margin, margin), (-margin, -margin), (margin, -margin), (-margin, margin)]
        .into_iter()
        .any(|(ox, oz)| match (axis(dx + ox), axis(dz + oz)) {
            (Some(a), Some(b)) => built(&lots, a, b),
            _ => false,
        })
}

// ---- Buildings ------------------------------------------------------------------

fn office_floors(state: LotState) -> i32 {
    let l = usize::from(state.level.clamp(1, 4)) - 1;
    [7, 14, 24, 37][l] + (state.style >> 4) as i32 % [3, 4, 6, 7][l]
}

fn housing_top(state: LotState) -> i32 {
    match state.level.clamp(1, 4) {
        1 => 9,
        2 => 18 + (state.style >> 4) as i32 % 3 * 3,
        3 => 39 + (state.style >> 4) as i32 % 4 * 3,
        _ => 75 + (state.style >> 4) as i32 % 6 * 3,
    }
}

/// Highest built layer above the street (0 for open lots).
pub fn height(state: LotState) -> i32 {
    match state.kind {
        LotKind::Office => office_floors(state) * 4 + 16,
        LotKind::Housing => housing_top(state) + 6,
        LotKind::Landmark => 0,
        _ => state.height(),
    }
}

fn glass(style: u32) -> BlockId {
    use block_id::*;
    [CURTAIN_WALL, GLASS_DARK, GLASS_TEAL, GLASS_BRONZE, CURTAIN_WALL][(style >> 8) as usize % 5]
}

fn frame(style: u32) -> BlockId {
    use block_id::*;
    [PANEL_WHITE, STEEL_FRAME, PANEL_DARK, LIMESTONE][(style >> 12) as usize % 4]
}

/// The block a finished building puts at lot-local (x, y, z); y = 0 is street level.
pub fn building_block(state: LotState, x: i32, y: i32, z: i32) -> BlockId {
    if !(0..LOT_SIZE).contains(&x) || !(0..LOT_SIZE).contains(&z) || y < 0 || y > height(state).max(5) {
        return block_id::AIR;
    }
    if y > 0 && x == 0 && z == 0 && !matches!(state.kind, LotKind::Wild | LotKind::Landmark) {
        return match y {
            1..=4 => block_id::PANEL_DARK,
            5 => block_id::AMBER_LANTERN,
            _ => block_id::AIR,
        };
    }
    match state.kind {
        LotKind::Office => office(state, x, y, z),
        LotKind::Housing => housing(state, x, y, z),
        _ => city::building_block(state, x, y, z),
    }
}

/// Outline of an office tower at height `y`, in half-block units from the lot's middle.
fn office_plan(style: u32, top: i32, a: i32, y: i32, b: i32) -> bool {
    if y < 1 || y > top {
        return false;
    }
    let (aa, bb) = (a.abs(), b.abs());
    let podium = y <= 8 && aa <= 13 && bb <= 13;
    match style % 8 {
        // Setback tower.
        0 => {
            let r = if y * 100 < top * 45 { 13 } else if y * 100 < top * 70 { 11 } else if y * 100 < top * 88 { 9 } else { 7 };
            aa <= r && bb <= r
        }
        // Thin glass slab with a slanted crown.
        1 => podium || aa <= 13 && bb <= 9 && y <= top - (a + 13) / 2,
        // Chamfered art-deco tower with a stepped crown.
        2 => {
            let left = top - y;
            let r = if left < 5 { 5 } else if left < 10 { 7 } else if left < 16 { 9 } else if left < 24 { 11 } else { 13 };
            aa <= r && bb <= r && aa + bb <= r * 2 - 4
        }
        // Twisting square.
        3 => {
            let t = y as f32 * 0.0135;
            let (s, c) = t.sin_cos();
            let (u, v) = (a as f32 * c - b as f32 * s, a as f32 * s + b as f32 * c);
            podium || u.abs() <= 10.4 && v.abs() <= 10.4
        }
        // Notched monolith with light seams.
        4 => aa <= 11 && bb <= 11 && !(aa == 11 && bb == 11) || podium,
        // Cylinder.
        5 => a * a + b * b <= 180,
        // Twin blades joined by sky bridges.
        6 => {
            let bridge = matches!(y % 32, 25..=29) && y < top - 8 && aa < 5 && bb <= 3;
            podium || (5..=13).contains(&aa) && bb <= 11 && (a < 0 || y <= top - 12) || bridge
        }
        // Tapered, cross-braced tower.
        _ => {
            let r = 13 - 6 * y / top;
            aa <= r && bb <= r
        }
    }
}

fn office(state: LotState, x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    if y == 0 {
        return if (x + z) % 4 == 0 { LIMESTONE } else { CONCRETE };
    }
    let s = state.style;
    let top = office_floors(state) * 4;
    let (a, b) = (2 * x - 15, 2 * z - 15);
    let shape = s % 8;
    let lift = if shape == 6 { 3 } else { 7 };
    let inside = |dx: i32, dy: i32, dz: i32| office_plan(s, top, a + 2 * dx, y + dy, b + 2 * dz);
    if !inside(0, 0, 0) {
        // Crowns, masts and entrance canopies.
        if y > top {
            let over = y - top;
            return match shape {
                2 if a.abs() <= 1 && b.abs() <= 1 => if over < 12 { SUN_TILE } else { GLOW_CRYSTAL },
                2 if a.abs() <= 3 && b.abs() <= 3 && over <= 4 => SUN_TILE,
                1 | 3 | 6 => AIR,
                _ if (x, z) == (8, 8) && over < 14 => STEEL_FRAME,
                _ if (x, z) == (8, 8) && over == 14 => NEON_SIGN,
                4 if over <= 2 && a.abs().max(b.abs()) == 9 => NEON_CYAN,
                5 if over == 1 && a * a + b * b > 110 && a * a + b * b <= 180 => PANEL_WHITE,
                _ if over <= 2 && (3..=5).contains(&x) && (4..=6).contains(&z) => MACHINE_BLOCK,
                _ => AIR,
            };
        }
        if y == 5 && b == 15 && a.abs() <= 5 {
            return if a.abs() == 5 { PANEL_DARK } else { [NEON_CYAN, NEON_SIGN, NEON_AMBER][s as usize / 7 % 3] };
        }
        if y == 1 && x > 0 && x < 15 && z > 0 && (x + z) % 5 == 0 && a.abs() > 5 {
            return LEAVES;
        }
        return AIR;
    }
    // One lift shaft serves every floor.
    if (x, z) == (lift, 7) && y < top && inside(0, 1, 0) {
        return LIFT;
    }
    let edge = !inside(1, 0, 0) || !inside(-1, 0, 0) || !inside(0, 0, 1) || !inside(0, 0, -1);
    let roof = !inside(0, 1, 0);
    if edge {
        if y <= 3 && (x == 7 || x == 8) {
            return AIR;
        }
        let (g, f) = (glass(s), frame(s));
        let floor = y % 4 == 0;
        // Along the wall this block belongs to.
        let along = if !inside(1, 0, 0) || !inside(-1, 0, 0) { b } else { a };
        return match shape {
            0 => if (along.rem_euclid(6) == 1) || roof { LIMESTONE } else if floor { STEEL_FRAME } else { g },
            1 => if b.abs() == 9 && along.rem_euclid(4) == 1 && y > 8 { f } else if floor && a.abs() >= 13 { f } else { g },
            2 => if roof && y > top / 2 { SUN_TILE } else if along.rem_euclid(4) == 1 { if s & 0x400 == 0 { LIMESTONE } else { BRICKS } } else if floor { TERRACOTTA_OCHRE } else { g },
            3 => if floor { f } else { g },
            4 => if along.abs() == 1 { NEON_CYAN } else if y % 16 == 0 { NEON_AMBER } else if floor { PANEL_DARK } else { GLASS_DARK },
            5 => if y % 4 <= 1 { PANEL_WHITE } else { g },
            6 => if along.abs() >= 11 && floor { f } else if y % 8 == 0 { f } else { g },
            _ => {
                let phase = (y + along).rem_euclid(28);
                let other = (y - along).rem_euclid(28);
                if phase <= 1 || other <= 1 { PANEL_DARK } else if floor && y % 28 == 0 { PANEL_DARK } else { g }
            }
        };
    }
    if roof {
        return CONCRETE;
    }
    if y % 4 == 0 {
        // Keep the landing beside the shaft open only for the shaft itself.
        return CONCRETE;
    }
    if y == 1 && b == 5 && a.abs() <= 3 {
        return PRISM_TILE;
    }
    if y % 4 == 1 && y > 8 && x % 4 == 1 && z % 4 == 1 && (x - lift).abs() > 1 {
        return if (x + z + y / 4) % 3 == 0 { SERVER_RACK } else { BOOKSHELF };
    }
    if y % 4 == 3 && x % 5 == 2 && z % 5 == 2 {
        return LIT_WINDOW;
    }
    AIR
}

fn housing(state: LotState, x: i32, y: i32, z: i32) -> BlockId {
    if state.level <= 1 { villa(state.style, x, y, z) } else { apartments(state, x, y, z) }
}

/// A detached house with a garden.
fn villa(s: u32, x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    let drive = (12..=13).contains(&x) && z >= 9;
    let path = (6..=7).contains(&x) && z >= 11;
    if y == 0 {
        return if x == 0 || z == 0 || x == 15 || z == 15 { CONCRETE } else if drive { ASPHALT } else if path { SANDSTONE } else { GRASS };
    }
    // Hedges and a garden tree.
    if (x == 1 || x == 14 || z == 1 || z == 14) && x > 0 && z > 0 && x < 15 && z < 15 {
        return if y == 1 && !drive && !path { LEAVES } else { AIR };
    }
    let (tx, tz) = if s & 2 == 0 { (3, 12) } else { (12, 3) };
    let (dx, dz) = (x - tx, z - tz);
    if dx == 0 && dz == 0 && y <= 4 { return if s & 4 == 0 { CHERRY_LOG } else { BIRCH_LOG }; }
    if (3..=6).contains(&y) && dx * dx + dz * dz + (y - 5) * (y - 5) <= 4 {
        return if s & 4 == 0 { CHERRY_LEAVES } else { AUTUMN_LEAVES_GOLD };
    }
    let (x0, x1, z0, z1) = (3, 11, 3, 10);
    let wall = [TERRACOTTA_CREAM, LIMESTONE, PANEL_WHITE, BRICKS][(s >> 6) as usize % 4];
    let roof = [TERRACOTTA_RED, BASALT, DEEPSLATE, TERRACOTTA_OCHRE][(s >> 9) as usize % 4];
    // Gable roof running along x.
    if y >= 6 {
        let mid = (2 * z - 13).abs();
        let ridge = 10 - (mid + 1) / 2;
        if (x0 - 1..=x1 + 1).contains(&x) && (z0 - 1..=z1 + 1).contains(&z) {
            if y == ridge { return roof; }
            if y < ridge && (x == x0 || x == x1) && (z0..=z1).contains(&z) { return wall; }
        }
        if (x, z) == (10, 5) && y <= 10 { return BRICKS; }
        return AIR;
    }
    if !(x0..=x1).contains(&x) || !(z0..=z1).contains(&z) {
        return if y == 1 && z == 12 && x % 2 == 1 && x < 6 { WILDFLOWER_CORAL } else { AIR };
    }
    let edge = x == x0 || x == x1 || z == z0 || z == z1;
    if y == 3 && !edge { return if (x, z) == (4, 4) || (x, z) == (4, 5) { AIR } else { OAK_PLANKS }; }
    if edge {
        if z == z1 && x == 6 && y == 1 { return DOOR_CLOSED; }
        if z == z1 && x == 6 && y == 2 { return DOOR_CLOSED; }
        let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
        let w = if x == x0 || x == x1 { z } else { x };
        if !corner && (y == 2 || y == 5) && w % 3 != 0 { return CLEAR_GLASS; }
        return wall;
    }
    match (x, y, z) {
        (4, 1..=2, 4) => LADDER,
        (9..=10, 1, 4) => WORKBENCH,
        (9, 1, 8) => BED_HEAD + 1,
        (9, 1, 7) => BED_FOOT + 1,
        (5, 1, 8) => BOOKSHELF,
        (7, 5, 6) => AMBER_LANTERN,
        _ => AIR,
    }
}

/// Mid-rise and high-rise apartments with balconies.
fn apartments(state: LotState, x: i32, y: i32, z: i32) -> BlockId {
    use block_id::*;
    let s = state.style;
    let top = housing_top(state);
    if y == 0 {
        return if x == 0 || z == 0 || x == 15 || z == 15 || (6..=9).contains(&x) { CONCRETE } else { GRASS };
    }
    let (a, b) = (2 * x - 15, 2 * z - 15);
    let (aa, bb) = (a.abs(), b.abs());
    let cross = s % 3 == 1 && state.level >= 3;
    let plan = |a: i32, b: i32| {
        let (aa, bb) = (a.abs(), b.abs());
        if cross { aa <= 11 && bb <= 5 || aa <= 5 && bb <= 11 } else { aa <= 11 && bb <= 9 }
    };
    let wall = [PANEL_WHITE, TERRACOTTA_CREAM, BRICKS, CONCRETE, LIMESTONE][(s >> 7) as usize % 5];
    let accent = [TERRACOTTA_OCHRE, PANEL_DARK, SUN_TILE, STEEL_FRAME][(s >> 11) as usize % 4];
    if !plan(a, b) {
        if y == 1 && (x + 2 * z) % 6 == 0 && aa <= 13 && bb <= 13 && aa > 4 { return LEAVES; }
        // Balconies on the long faces.
        let face = bb == 11 && !cross && aa <= 11 || cross && bb == 7 && (7..=11).contains(&aa) || cross && aa == 7 && (7..=11).contains(&bb);
        if face && y > 3 && y < top {
            let w = a.rem_euclid(12);
            if w < 8 {
                if y % 3 == 0 { return PANEL_WHITE; }
                if y % 3 == 1 && (w == 1 || w == 7) && (x + y) % 2 == 0 { return LEAVES; }
            }
        }
        return AIR;
    }
    if y > top {
        let over = y - top;
        let rim = !plan(a + 2, b) || !plan(a - 2, b) || !plan(a, b + 2) || !plan(a, b - 2);
        return match over {
            1 if rim => accent,
            1..=4 if (5..=6).contains(&x) && (6..=9).contains(&z) => STEEL_FRAME,
            1 if (x + z) % 3 == 0 && state.level < 4 => LEAVES,
            5..=6 if state.level >= 4 && (x, z) == (8, 8) => STEEL_FRAME,
            _ => AIR,
        };
    }
    if (x, z) == (7, 7) && y < top { return LIFT; }
    if y == top { return CONCRETE; }
    let edge = !plan(a + 2, b) || !plan(a - 2, b) || !plan(a, b + 2) || !plan(a, b - 2);
    if edge {
        if (x == 7 || x == 8) && y <= 2 { return AIR; }
        if y % 3 == 0 { return if y % 9 == 0 { accent } else { wall }; }
        let along = if !plan(a + 2, b) || !plan(a - 2, b) { b } else { a };
        if along.rem_euclid(8) == 1 || along.abs() >= 11 { return wall; }
        return if y <= 3 { CLEAR_GLASS } else { HOME_WINDOW };
    }
    if y % 3 == 0 { return CONCRETE; }
    if y % 3 == 1 && (x, z) == (4, 6) { return BOOKSHELF; }
    if y % 3 == 1 && (x, z) == (11, 8) { return WOOL; }
    AIR
}

// ---- Landmarks -------------------------------------------------------------------

fn tree(seed: u64, dx: i32, dz: i32, spacing: i32, y: i32, base: impl Fn(i32, i32) -> Option<i32>) -> Option<BlockId> {
    use block_id::*;
    for cz in (dz - 3).div_euclid(spacing)..=(dz + 3).div_euclid(spacing) {
        for cx in (dx - 3).div_euclid(spacing)..=(dx + 3).div_euclid(spacing) {
            let h = mix(seed, cx, cz);
            if h % 5 == 0 { continue; }
            let reach = (spacing - 3).max(1) as u64;
            let (tx, tz) = (cx * spacing + 1 + (h >> 8) as i32 % reach as i32, cz * spacing + 1 + (h >> 20) as i32 % reach as i32);
            let Some(ground) = base(tx, tz) else { continue };
            let trunk = 4 + (h >> 30) as i32 % 3;
            let (ox, oz, oy) = (dx - tx, dz - tz, y - ground);
            let kinds = [(LOG, LEAVES), (CHERRY_LOG, CHERRY_LEAVES), (BIRCH_LOG, BIRCH_LEAVES), (LOG, AUTUMN_LEAVES_RED), (LOG, LEAVES), (BIRCH_LOG, AUTUMN_LEAVES_GOLD)];
            let (log, leaves) = kinds[(h >> 40) as usize % kinds.len()];
            if ox == 0 && oz == 0 && (1..=trunk).contains(&oy) { return Some(log); }
            let up = oy - trunk;
            if up >= -1 && ox * ox + oz * oz + up * up <= 8 { return Some(leaves); }
        }
    }
    None
}

fn park_ground(seed: u64, dx: i32, dz: i32) -> i32 {
    let (x, z) = (dx as f32, dz as f32);
    let phase = (seed % 100) as f32;
    let hill = (x * 0.09 + phase).sin() * (z * 0.075 + phase * 0.7).cos();
    (hill * 2.6 - 0.4).max(0.0).round() as i32
}

/// Path width test and pond shape of the central park.
fn park_feature(dx: i32, dz: i32) -> (bool, f32) {
    let (cx, cz) = Site::CentralPark.center();
    let (x, z) = ((dx - cx) as f32, (dz - cz) as f32);
    let lake = ((x + 8.0) / 25.0).powi(2) + ((z - 7.0) / 17.0).powi(2) + (x * 0.21).sin() * 0.09;
    let loop_path = ((x / 40.0).powi(2) + (z / 38.0).powi(2)).sqrt();
    let cross = (z + (x * 0.07).sin() * 6.0 + 18.0).abs();
    let spine = (x - 23.0 + (z * 0.08).cos() * 5.0).abs();
    ((loop_path - 1.0).abs() < 0.045 || cross < 1.6 || spine < 1.6, lake)
}

fn central_park(seed: u64, dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (x0, z0, x1, z1) = Site::CentralPark.bounds();
    let border = (dx - x0).min(x1 - dx).min(dz - z0).min(z1 - dz);
    let (cx, cz) = Site::CentralPark.center();
    let (path, lake) = park_feature(dx, dz);
    let gate = (dx - cx).abs() <= 3 || (dz - cz).abs() <= 3;
    let level = |x: i32, z: i32| {
        let (p, l) = park_feature(x, z);
        if p || l < 1.35 || (x - x0).min(x1 - x).min(z - z0).min(z1 - z) < 4 { 0 } else { park_ground(seed, x, z) }
    };
    if lake < 1.0 && border > 2 {
        return match y {
            0 if path => OAK_PLANKS,
            1 if path && (dx + dz) % 6 == 0 && !park_feature(dx + 2, dz + 2).0 => OAK_PLANKS,
            1 => if mix(seed, dx, dz) % 31 == 0 && lake > 0.55 && !path { LILY_PAD } else { AIR },
            -2..=0 => WATER,
            -3 => SAND,
            _ if y < -3 => STONE,
            _ => AIR,
        };
    }
    if y < 0 { return if y == -1 { DIRT } else { STONE }; }
    if border == 0 {
        return if y == 0 { LIMESTONE } else if y == 1 && !gate { if (dx + dz) % 4 == 0 { LIMESTONE } else { LEAVES } } else if y == 2 && !gate && (dx + dz) % 12 == 0 { AMBER_LANTERN } else { AIR };
    }
    if border == 1 || border == 2 { return if y == 0 { SANDSTONE } else { AIR }; }
    // Glasshouse on the north lawn.
    let (gx, gz) = (dx - cx - 32, dz - cz + 32);
    if gx.abs() <= 7 && gz.abs() <= 7 {
        let r2 = gx * gx + gz * gz + y * y * 4 / 5;
        if y == 0 { return if gx.abs() < 2 || gz.abs() < 2 { LIMESTONE } else { MOSS_BLOCK }; }
        if (38..=52).contains(&r2) { return if y <= 3 && gx.abs() <= 1 { AIR } else if (gx + gz) % 4 == 0 { PANEL_WHITE } else { CLEAR_GLASS }; }
        if r2 < 38 && y == 1 && gx.abs() >= 2 && gz.abs() >= 2 { return [WILDFLOWER_CORAL, WILDFLOWER_BLUE, FOREST_FERN, WILDFLOWER_GOLD][(gx + gz).rem_euclid(4) as usize]; }
        if r2 < 38 && (gx, gz) == (0, 0) && y <= 3 { return if y == 3 { GLOW_CRYSTAL } else { LIMESTONE }; }
        return AIR;
    }
    let ground = level(dx, dz);
    if y == ground {
        return if path { SANDSTONE } else if lake < 1.18 { SAND } else { GRASS };
    }
    if y < ground { return DIRT; }
    if path {
        return if y <= 3 && (dx * 3 + dz * 5).rem_euclid(37) == 0 && !park_feature(dx + 1, dz).0 { if y == 3 { AMBER_LANTERN } else { PANEL_DARK } } else { AIR };
    }
    if let Some(id) = tree(seed ^ 0x9A, dx, dz, 8, y, |x, z| {
        let (p, l) = park_feature(x, z);
        let inner = (x - x0).min(x1 - x).min(z - z0).min(z1 - z);
        let glass = (x - cx - 32).abs() <= 10 && (z - cz + 32).abs() <= 10;
        (!p && l > 1.3 && inner > 5 && !glass && !park_feature(x + 1, z).0 && !park_feature(x, z + 1).0).then(|| level(x, z))
    }) {
        return id;
    }
    if y == ground + 1 {
        let h = mix(seed ^ 77, dx, dz) % 100;
        let bed = ((dx as f32 * 0.17).sin() + (dz as f32 * 0.15).cos()) > 1.15;
        if bed { return [WILDFLOWER_CORAL, WILDFLOWER_GOLD, WILDFLOWER_BLUE][(dx.div_euclid(3) + dz.div_euclid(3)).rem_euclid(3) as usize]; }
        if h < 9 { return TALL_GRASS; }
        if h == 9 { return WILDFLOWER_GOLD; }
    }
    AIR
}

/// Radius (in half blocks) of the grand tower at height `y`.
fn tower_radius(y: i32) -> i32 {
    if y <= 10 { return 35; }
    let t = y as f32 / 208.0;
    (27.0 - 17.0 * t.powf(1.25)) as i32
}

fn grand_tower(dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (x0, z0, x1, z1) = Site::GrandTower.bounds();
    let (a, b) = (2 * dx - x0 - x1, 2 * dz - z0 - z1);
    let (aa, bb) = (a.abs(), b.abs());
    let shape = |a: i32, y: i32, b: i32| {
        let (aa, bb) = (a.abs(), b.abs());
        let r = tower_radius(y);
        if y < 1 || y > 208 { false }
        else if y <= 10 { aa <= 33 && bb <= 33 && aa + bb <= 54 }
        else { aa <= r && bb <= r && aa + bb <= r * 3 / 2 }
    };
    if y == 0 { return if (aa / 4 + bb / 4) % 2 == 0 { LIMESTONE } else { CLOUDSTONE }; }
    // Observation decks flare out of the shaft.
    for (deck, extra) in [(104, 7), (164, 9)] {
        let r = tower_radius(deck) + extra;
        let m = aa.max(bb).max((aa + bb) * 2 / 3);
        if (deck - 3..=deck).contains(&y) && m <= r - (deck - y) * 3 && !shape(a, y, b) {
            return if y == deck { if m >= r - 2 { NEON_CYAN } else { STAR_GLASS } } else { PANEL_WHITE };
        }
        if (deck + 1..=deck + 2).contains(&y) && (r - 1..=r).contains(&m) { return CLEAR_GLASS; }
        if y == deck + 6 && m <= r && !shape(a, y, b) { return PANEL_WHITE; }
    }
    if y > 208 {
        let left = TOP - y;
        if aa.max(bb) <= (left / 6).clamp(1, 5) { return if y == TOP { GLOW_CRYSTAL } else if y % 7 == 0 { NEON_CYAN } else { PANEL_WHITE }; }
        return AIR;
    }
    if !shape(a, y, b) {
        if y == 11 && aa <= 33 && bb <= 33 && aa + bb <= 54 && (aa / 2 + bb / 2) % 4 == 0 { return LEAVES; }
        return AIR;
    }
    let shaft = aa <= 1 && bb <= 1;
    if shaft && y < 207 { return LIFT; }
    let edge = !shape(a + 2, y, b) || !shape(a - 2, y, b) || !shape(a, y, b + 2) || !shape(a, y, b - 2);
    if edge {
        if y <= 5 && (aa <= 3 || bb <= 3) { return AIR; }
        if (105..=107).contains(&y) || (165..=167).contains(&y) { if aa <= 3 || bb <= 3 { return AIR; } }
        if y % 26 == 0 { return NEON_AMBER; }
        if aa == bb || (aa - bb).abs() <= 2 { return PANEL_WHITE; }
        return if y % 4 == 0 { PANEL_WHITE } else if (aa.min(bb)) % 6 == 1 && y > 10 { STEEL_FRAME } else { CURTAIN_WALL };
    }
    if y == 10 { return CONCRETE; }
    if y > 10 && y % 4 == 0 { return CONCRETE; }
    if y == 1 && (aa == 15 && bb == 15) { return LIMESTONE; }
    if y <= 8 && aa == 15 && bb == 15 { return SUN_TILE; }
    if y == 9 && aa % 6 == 1 && bb % 6 == 1 { return GLOW_CRYSTAL; }
    if y > 12 && y % 4 == 3 && aa % 10 == 5 && bb % 10 == 5 { return LIT_WINDOW; }
    if (y == 165 || y == 105) && aa == 5 && bb == 5 { return AMBER_LANTERN; }
    if y == 165 && a == 7 && b == 7 { return TREASURE_CHEST; }
    AIR
}

fn plaza(dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (cx, cz) = Site::Plaza.center();
    let (x, z) = (dx - cx, dz - cz);
    let d2 = x * x + z * z;
    if y < 0 { return if d2 <= 49 && y >= -1 { LIMESTONE } else { STONE }; }
    // Tiered fountain with a crystal finial.
    if d2 <= 64 {
        return match y {
            0 if d2 <= 49 => LIMESTONE,
            1 if (43..=64).contains(&d2) => LIMESTONE,
            1 if d2 > 4 => WATER,
            1..=3 if d2 <= 1 => LIMESTONE,
            1..=2 if d2 <= 4 => LIMESTONE,
            4 if d2 <= 9 && d2 > 4 => LIMESTONE,
            4 if d2 <= 4 => WATER,
            5..=6 if d2 == 0 => SUN_TILE,
            7 if d2 == 0 => GLOW_CRYSTAL,
            0 => LIMESTONE,
            _ => AIR,
        };
    }
    if y == 0 {
        let ring = ((d2 as f32).sqrt() as i32) % 5 == 0;
        return if ring { SUN_TILE } else if (dx + dz) % 2 == 0 { LIMESTONE } else { CLOUDSTONE };
    }
    // Tree planters, benches, banners and lamps.
    for (px, pz) in [(-20, -10), (20, -10), (-20, 10), (20, 10), (-20, 0), (20, 0)] {
        let (ox, oz) = (x - px, z - pz);
        if ox.abs() <= 2 && oz.abs() <= 2 {
            if y == 1 { return if ox.abs() == 2 || oz.abs() == 2 { LIMESTONE } else { GRASS }; }
            if ox == 0 && oz == 0 && y <= 6 { return CHERRY_LOG; }
        }
        let up = y - 7;
        if ox * ox + oz * oz + up * up <= 9 && y >= 5 { return CHERRY_LEAVES; }
        if (ox.abs() == 4) && oz.abs() <= 1 && y == 1 { return OAK_PLANKS; }
    }
    if (x.abs() == 13) && z.abs() == 14 {
        return match y { 1..=9 => PANEL_DARK, 10 => AMBER_LANTERN, _ => AIR };
    }
    if (x.abs() == 14) && z.abs() == 14 && (6..=9).contains(&y) { return if y % 2 == 0 { WOOL } else { NEON_SIGN }; }
    AIR
}

fn stadium(dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (cx, cz) = Site::Stadium.center();
    let (x, z) = ((dx - cx) as f32 + 0.5, (dz - cz) as f32 + 0.5);
    let d = (x * x / 1.0 + z * z / 0.86).sqrt();
    if y < 0 { return STONE; }
    // Floodlight masts.
    if x.abs().max(z.abs()) > 25.0 && (x.abs() - z.abs()).abs() < 1.5 {
        return match y { 1..=21 => STEEL_FRAME, 22..=24 => LIT_WINDOW, 0 => CONCRETE, _ => AIR };
    }
    if d > 27.6 { return if y == 0 { CONCRETE } else { AIR }; }
    let gate = x.abs() < 2.0 || z.abs() < 2.0;
    if d < 16.0 {
        if y > 0 {
            let goal = x.abs() > 11.4 && x.abs() < 12.6 && z.abs() < 3.0;
            return if goal && y <= 3 && (z.abs() > 2.0 || y == 3) { PANEL_WHITE } else { AIR };
        }
        let line = d > 14.8 || (x.abs() < 0.6) || (3.0..3.9).contains(&(x * x + z * z).sqrt());
        return if line { PANEL_WHITE } else if (dx.div_euclid(3)) % 2 == 0 { GRASS } else { MOSS_BLOCK };
    }
    if d < 18.0 { return if y == 0 { TERRACOTTA_RED } else { AIR }; }
    let row = ((d - 18.0) * 1.25) as i32 + 1;
    if gate && y > 0 && y <= 4 { return if y == 4 && d < 26.5 { CONCRETE } else { AIR }; }
    if d < 26.4 {
        if y == row { return [PANEL_WHITE, TIDEGLASS, TERRACOTTA_OCHRE, CONCRETE][(row % 4) as usize]; }
        if y < row { return if y == 0 || y == row - 1 { CONCRETE } else { AIR }; }
        if y == 16 && d > 21.0 { return if (dx + dz) % 5 == 0 { STEEL_FRAME } else { PANEL_WHITE }; }
        return AIR;
    }
    match y {
        0 => CONCRETE,
        16 => NEON_CYAN,
        1..=15 if y % 5 == 0 => PANEL_WHITE,
        1..=15 => if (dx * 7 + dz * 3).rem_euclid(4) == 0 { STEEL_FRAME } else { GLASS_TEAL },
        _ => AIR,
    }
}

/// Hub of the ferris wheel in city coordinates and its radius. The wheel itself turns
/// and is drawn by `game::traffic`.
pub fn wheel() -> ((f64, f64, f64), f64) {
    let (cx, cz) = Site::FunPark.center();
    ((f64::from(cx), 26.0, f64::from(cz)), 22.0)
}

fn fun_park(dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (cx, cz) = Site::FunPark.center();
    let (x, z) = (dx - cx, dz - cz);
    if y < 0 { return STONE; }
    if y == 0 { return if (dx.div_euclid(2) + dz.div_euclid(2)) % 2 == 0 { PRISM_TILE } else { LIMESTONE }; }
    // Two A-frames carry the wheel hub.
    if z == 4 || z == -5 {
        let reach = 26 - y;
        if reach >= 0 && (x.abs() * 2 - reach).abs() <= 1 { return PANEL_WHITE; }
        if y == 26 && x.abs() <= 1 { return SUN_TILE; }
    }
    if y == 26 && x == 0 && z.abs() <= 5 { return STEEL_FRAME; }
    // Ticket booths and a striped market.
    for side in [-22, 22] {
        let ox = x - side;
        if ox.abs() <= 3 && z.abs() <= 3 {
            if y == 4 { return if ox % 2 == 0 { NEON_SIGN } else { WOOL }; }
            if y < 4 && ox.abs() == 3 && z.abs() == 3 { return OAK_PLANKS; }
            if y == 1 && z.abs() == 3 && ox.abs() < 3 { return CRATE; }
            if y == 3 && ox == 0 && z == 0 { return AMBER_LANTERN; }
        }
    }
    if z.abs() == 7 && x % 6 == 0 && x.abs() < 27 { return match y { 1..=2 => PANEL_DARK, 3 => AMBER_LANTERN, _ => AIR }; }
    AIR
}

// ---- River, streets and rail -------------------------------------------------------

const RIVER_NORTH: i32 = lot_start(4) - HALF;
const RIVER_SOUTH: i32 = lot_start(6) - HALF + LOT_SIZE - 1;

/// Whether a city row belongs to the river and its embankments.
pub fn in_river_rows(dz: i32) -> bool {
    (RIVER_NORTH..=RIVER_SOUTH).contains(&dz)
}

fn bridge_at(dx: i32) -> Option<(i32, i32)> {
    match axis(dx) {
        Some(Axis::Gap(g, u)) if wide(g) => Some((g, u)),
        _ => None,
    }
}

fn riverside(seed: u64, dx: i32, y: i32, dz: i32) -> BlockId {
    use block_id::*;
    let (mid, half) = river(seed, f64::from(dx));
    let (north, south) = ((mid - half).round() as i32, (mid + half).round() as i32);
    let water = dz > north && dz < south;
    if let Some((g, u)) = bridge_at(dx) {
        let grand = g == 8 || g == 13;
        let over = dz - mid.round() as i32;
        let reach = half as i32 + 5;
        let along = over.abs();
        if along <= reach + 3 {
            // Cable-stayed bridges downtown, arched bridges under the monorail outside.
            if grand && (u == 0 || u == 9) {
                if along <= 1 && (1..=46).contains(&y) { return if y == 46 { NEON_CYAN } else if y % 9 == 0 { NEON_AMBER } else { PANEL_WHITE }; }
                if along > 1 && y > 1 && (y - 44 + along * 2).abs() <= 1 { return PANEL_WHITE; }
                if along > 4 && y > 1 && y == 28 - along * 3 / 2 { return PANEL_WHITE; }
            }
            if grand && along <= 1 && (y == 24 || y == 46) { return PANEL_WHITE; }
            if y == 1 && (u == 0 || u == 9) { return if along % 6 == 0 { AMBER_LANTERN } else { STEEL_FRAME }; }
            if y == 0 { return boulevard_deck(u, dz, true); }
            if y == -1 { return if grand { PANEL_WHITE } else { LIMESTONE }; }
            if !grand && (-6..-1).contains(&y) {
                let arch = (along % 11 - 5).abs();
                if arch >= 3 + (y + 6) / 2 || along % 11 == 0 { return LIMESTONE; }
            }
            if grand && along <= 1 && y < 0 && y > -12 && (u == 0 || u == 9) { return CONCRETE; }
            if y > 0 { return AIR; }
        } else if y == 0 {
            return boulevard_deck(u, dz, false);
        }
    }
    let surface = SEA_LEVEL - STREET_Y;
    if water {
        return match y {
            _ if y > surface => AIR,
            _ if y > surface - 7 => WATER,
            _ if y > surface - 9 => if (dx + dz) % 5 == 0 { CLAY } else { GRAVEL },
            _ => STONE,
        };
    }
    let from_bank = if dz <= north { north - dz } else { dz - south };
    if y < 0 { return if from_bank == 0 { LIMESTONE } else { STONE }; }
    // A lower quay with boardwalk, then lawns and trees up to the street.
    if y == 0 {
        return match from_bank {
            0 => LIMESTONE,
            1..=3 => OAK_PLANKS,
            4 => LIMESTONE,
            _ if dz == RIVER_NORTH || dz == RIVER_SOUTH => CONCRETE,
            _ => GRASS,
        };
    }
    if from_bank == 0 {
        return if y == 1 { if dx.rem_euclid(3) == 0 { PANEL_DARK } else { AIR } } else { AIR };
    }
    if from_bank == 4 && dx.rem_euclid(11) == 0 { return match y { 1..=3 => PANEL_DARK, 4 => AMBER_LANTERN, _ => AIR }; }
    if from_bank == 3 && y == 1 && matches!(dx.rem_euclid(11), 4..=6) { return OAK_PLANKS; }
    if bridge_at(dx).is_none() && from_bank > 4 {
        let clear = |x: i32| (-3..=3).all(|o| bridge_at(x + o).is_none());
        if let Some(id) = tree(seed ^ 0x51, dx, dz, 7, y, |x, z| {
            let (m, h) = river(seed, f64::from(x));
            let off = (f64::from(z) - m).abs() - h;
            (off > 7.0 && z > RIVER_NORTH + 1 && z < RIVER_SOUTH - 1 && clear(x)).then_some(0)
        }) {
            return id;
        }
        if y == 1 && mix(seed, dx, dz) % 9 == 0 { return if dx % 3 == 0 { WILDFLOWER_BLUE } else { TALL_GRASS }; }
    }
    AIR
}

fn boulevard_deck(u: i32, along: i32, bridge: bool) -> BlockId {
    use block_id::*;
    match u {
        4 | 5 => if bridge { CONCRETE } else { LIMESTONE },
        2 | 8 if along.rem_euclid(6) < 3 => ROAD_LINE_Z,
        _ => ASPHALT,
    }
}

/// Elevated monorail: deck, piers and the four stations of the ring.
pub const RAIL_Y: i32 = 9;
const RING: [i32; 2] = [3, 18];
const STATION_HALF: i32 = 17;

fn rail(dx: i32, y: i32, dz: i32, ax: Axis, az: Axis) -> Option<BlockId> {
    use block_id::*;
    if !(1..=15).contains(&y) { return None; }
    let limit = gap_start(18) + 5 - HALF;
    let on_z = matches!(ax, Axis::Gap(g, _) if RING.contains(&g)) && dz.abs() <= limit;
    let on_x = matches!(az, Axis::Gap(g, _) if RING.contains(&g)) && dx.abs() <= limit;
    for (on, u, along, crossing) in [
        (on_z, if let Axis::Gap(_, u) = ax { u } else { 0 }, dz, az),
        (on_x, if let Axis::Gap(_, u) = az { u } else { 0 }, dx, ax),
    ] {
        if !on { continue; }
        let beam = u == 4 || u == 5;
        if beam && (y == RAIL_Y - 1 || y == RAIL_Y) { return Some(if y == RAIL_Y { PANEL_WHITE } else { CONCRETE }); }
        let street = matches!(crossing, Axis::Gap(..));
        if beam && y < RAIL_Y - 1 && !street && along.rem_euclid(13) == 6 { return Some(CONCRETE); }
        if along.abs() <= STATION_HALF + 9 {
            // Island stations: platforms on both sides, glass roof, stairs at the ends.
            let platform = u <= 2 || u >= 7;
            if along.abs() <= STATION_HALF {
                if platform && y == RAIL_Y - 1 { return Some(if u == 2 || u == 7 { SUN_TILE } else { LIMESTONE }); }
                if y == RAIL_Y && (u == 0 || u == 9) { return Some(CLEAR_GLASS); }
                if y == RAIL_Y + 1 && (u == 0 || u == 9) && along % 8 != 0 { return Some(CLEAR_GLASS); }
                if along.rem_euclid(8) == 0 && (u == 0 || u == 9) && y < 14 { return Some(PANEL_WHITE); }
                if y == 14 { return Some(if along % 4 == 0 { PANEL_WHITE } else if beam { NEON_CYAN } else { TIDEGLASS }); }
                if y == RAIL_Y && (u == 1 || u == 8) && along.abs() % 9 == 4 { return Some(OAK_PLANKS); }
                if y == RAIL_Y && (u == 1 || u == 8) && along == 0 { return Some(SERVER_RACK); }
            } else if u == 0 || u == 9 {
                let step = RAIL_Y - 1 - (along.abs() - STATION_HALF);
                if y == step { return Some(LIMESTONE); }
                if y < step { return Some(if y == step - 1 { CONCRETE } else { AIR }); }
            }
        }
    }
    None
}

fn street(y: i32, ax: Axis, az: Axis) -> BlockId {
    use block_id::*;
    if y > 0 {
        // Boulevard medians carry trees and lamps between intersections.
        let median = |u: i32, span: Axis| -> BlockId {
            let Axis::Lot(_, v) = span else { return AIR };
            if !(u == 4 || u == 5) { return AIR; }
            if v == 3 && u == 4 { return match y { 1..=5 => PANEL_DARK, 6 => AMBER_LANTERN, _ => AIR }; }
            if v == 11 && u == 5 && y <= 4 { return LOG; }
            if y == 1 && (1..15).contains(&v) { return if v % 5 == 1 { WILDFLOWER_CORAL } else { AIR }; }
            AIR
        };
        let canopy = |u: i32, span: Axis| {
            let Axis::Lot(_, v) = span else { return false };
            let (p, q, r) = (u - 5, v - 11, y - 6);
            p * p + q * q + r * r <= 6
        };
        return match (ax, az) {
            (Axis::Gap(g, u), span @ Axis::Lot(..)) if wide(g) => {
                if !RING.contains(&g) && canopy(u, span) { LEAVES } else if RING.contains(&g) && y > 1 { AIR } else { median(u, span) }
            }
            (span @ Axis::Lot(..), Axis::Gap(g, u)) if wide(g) => {
                if !RING.contains(&g) && canopy(u, span) { LEAVES } else if RING.contains(&g) && y > 1 { AIR } else { median(u, span) }
            }
            _ => AIR,
        };
    }
    match (ax, az) {
        (Axis::Gap(..), Axis::Gap(..)) => ASPHALT,
        (Axis::Gap(g, u), Axis::Lot(_, v)) | (Axis::Lot(_, v), Axis::Gap(g, u)) => {
            let along_z = matches!(ax, Axis::Gap(..));
            let line = if along_z { ROAD_LINE_Z } else { ROAD_LINE_X };
            if wide(g) {
                if u == 4 || u == 5 { return if (1..15).contains(&v) { GRASS } else { LIMESTONE }; }
                if v == 0 || v == 15 { return if u % 2 == 0 { PANEL_WHITE } else { ASPHALT }; }
                if (u == 2 || u == 8) && v % 6 < 3 { return line; }
                return ASPHALT;
            }
            if v == 0 || v == 15 { return if u % 2 == 0 { PANEL_WHITE } else { ASPHALT }; }
            if u == 2 && v % 5 < 3 { return line; }
            ASPHALT
        }
        _ => CONCRETE,
    }
}

/// What the generated city puts at a cell above or below the street.
fn city_cell(seed: u64, lots: &[LotState], dx: i32, y: i32, dz: i32, ax: Axis, az: Axis) -> BlockId {
    if let Some(id) = rail(dx, y, dz, ax, az) {
        return id;
    }
    if (RIVER_NORTH..=RIVER_SOUTH).contains(&dz) {
        return riverside(seed, dx, y, dz);
    }
    if let Some(site) = site_at(dx, dz) {
        return match site {
            Site::CentralPark => central_park(seed, dx, y, dz),
            _ if y < 0 && site != Site::Plaza => if y == -1 { block_id::DIRT } else { block_id::STONE },
            Site::GrandTower => grand_tower(dx, y, dz),
            Site::Plaza => plaza(dx, y, dz),
            Site::Stadium => stadium(dx, y, dz),
            Site::FunPark => fun_park(dx, y, dz),
        };
    }
    if y < 0 {
        return if y == -1 { block_id::DIRT } else { block_id::STONE };
    }
    match (ax, az) {
        (Axis::Lot(col, u), Axis::Lot(row, v)) => building_block(lots[lot_index(col, row)], u, y, v),
        _ => street(y, ax, az),
    }
}

/// Highest layer above the street a column may hold.
fn column_top(lots: &[LotState], dx: i32, dz: i32, ax: Axis, az: Axis) -> i32 {
    if (RIVER_NORTH..=RIVER_SOUTH).contains(&dz) { return 48; }
    if let Some(site) = site_at(dx, dz) { return site.top(); }
    match (ax, az) {
        (Axis::Lot(c, _), Axis::Lot(r, _)) => height(lots[lot_index(c, r)]).max(5),
        _ => 15,
    }
}

/// Highest world block the city may place over a 32×32 column, for mesh streaming.
pub fn skyline_top(seed: u64, ox: i32, oz: i32) -> i32 {
    let (dx, dz) = (ox - CENTER.x, oz - CENTER.z);
    if dx > HALF || dz > HALF || dx + SECTION_SIZE_I32 < -HALF || dz + SECTION_SIZE_I32 < -HALF {
        return SEA_LEVEL;
    }
    let lots = initial_lots(seed);
    let mut top = 0;
    for z in (dz..dz + SECTION_SIZE_I32).step_by(4) {
        for x in (dx..dx + SECTION_SIZE_I32).step_by(4) {
            if let (Some(a), Some(b)) = (axis(x), axis(z)) {
                if built(&lots, a, b) { top = top.max(column_top(&lots, x, z, a, b)); }
            }
        }
    }
    STREET_Y + top
}

/// Stamps the metropolis into one section.
pub fn stamp(section: &mut Section, seed: u64) {
    let ox = section.coord.x * SECTION_SIZE_I32 - CENTER.x;
    let oy = section.coord.y * SECTION_SIZE_I32 - STREET_Y;
    let oz = section.coord.z * SECTION_SIZE_I32 - CENTER.z;
    if ox + SECTION_SIZE_I32 <= -HALF || ox >= HALF || oz + SECTION_SIZE_I32 <= -HALF || oz >= HALF
        || oy + SECTION_SIZE_I32 <= -FOUNDATION || oy > TOP
    {
        return;
    }
    let lots = initial_lots(seed);
    for lz in 0..SECTION_SIZE_I32 {
        for lx in 0..SECTION_SIZE_I32 {
            let (dx, dz) = (ox + lx, oz + lz);
            let (Some(ax), Some(az)) = (axis(dx), axis(dz)) else { continue };
            if !built(&lots, ax, az) { continue; }
            let top = column_top(&lots, dx, dz, ax, az);
            let deep = if (RIVER_NORTH..=RIVER_SOUTH).contains(&dz) { -15 } else { -4 };
            for ly in 0..SECTION_SIZE_I32 {
                let y = oy + ly;
                if y > top.max(CLEARED) { break; }
                if y < -FOUNDATION || y + STREET_Y <= WORLD_MIN_Y { continue; }
                let (xu, yu, zu) = (lx as usize, ly as usize, lz as usize);
                if y < deep {
                    let cur = section.get(xu, yu, zu);
                    if cur == block_id::AIR || is_fluid(cur) { section.set(xu, yu, zu, block_id::STONE); }
                    continue;
                }
                let id = if y > top { block_id::AIR } else { city_cell(seed, &lots, dx, y, dz, ax, az) };
                section.set(xu, yu, zu, id);
            }
        }
    }
}

/// Where a new mayor arrives: the south edge of the civic plaza, facing city hall.
pub fn spawn() -> ([f64; 3], f64, f64) {
    let (cx, _) = Site::Plaza.center();
    let (_, _, _, z1) = Site::Plaza.bounds();
    ([f64::from(CENTER.x + cx) + 0.5, f64::from(STREET_Y) + 1.0 + 1.62, f64::from(CENTER.z + z1) - 3.5], -std::f64::consts::FRAC_PI_2, 0.24)
}

/// Routes a pedestrian over the river: the nearest bridge approach, then its far end.
/// Coordinates are relative to the city center.
pub fn crossing_waypoint(x: f64, z: f64, goal_z: f64) -> Option<(f64, f64)> {
    let mid = f64::from(RIVER_Z);
    if (z < mid) == (goal_z < mid) { return None; }
    let (near, far) = if z > mid { (f64::from(RIVER_SOUTH) + 2.0, f64::from(RIVER_NORTH) - 2.0) } else { (f64::from(RIVER_NORTH) - 2.0, f64::from(RIVER_SOUTH) + 2.0) };
    // Walk on the inner lane edge beside the median.
    let bridge = WIDE_GAPS.into_iter().map(gap_center).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))?;
    if (x - bridge).abs() > 5.0 { Some((bridge, near)) } else { Some((bridge, far)) }
}
