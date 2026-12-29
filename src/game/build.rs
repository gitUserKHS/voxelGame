//! Creative building tools: region shapes, copy and paste, ready-made stamps, mirroring
//! and undo. This module only decides which cells change; the frame loop applies them a
//! few thousand at a time so big edits never stall the window.

use crate::world::rail::Rail;
use crate::world::block::{block_id as b, shape_of, BedPart, Shape as Form};
use crate::world::types::{BlockId, IVec3};
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

/// Largest number of cells one operation may touch.
pub const MAX_CELLS: usize = 60_000;
const MAX_UNDO: usize = 40;

/// Tile only complete pairs inside a bulk selection. Unmatched edge cells stay untouched.
pub fn bed_tiles(cells: impl Iterator<Item = IVec3>, yaw: f64) -> FxHashMap<IVec3, BlockId> {
    let foot = BedPart::facing(yaw);
    let mut ordered: Vec<_> = cells.collect();
    ordered.sort_unstable();
    if foot.turns >= 2 { ordered.reverse(); }
    let mut free: rustc_hash::FxHashSet<_> = ordered.iter().copied().collect();
    let mut tiles = FxHashMap::default();
    for p in ordered {
        let (q, head) = foot.partner(p);
        if free.remove(&p) && free.remove(&q) {
            tiles.insert(p, foot.id());
            tiles.insert(q, head);
        }
    }
    tiles
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    Solid,
    Hollow,
    Walls,
    Floor,
    Frame,
    Sphere,
    Dome,
    Cylinder,
    Pyramid,
    Line,
}

impl Fill {
    pub const ALL: [Fill; 10] = [
        Fill::Solid, Fill::Hollow, Fill::Walls, Fill::Floor, Fill::Frame,
        Fill::Sphere, Fill::Dome, Fill::Cylinder, Fill::Pyramid, Fill::Line,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Fill::Solid => "가득 채우기",
            Fill::Hollow => "속 빈 상자",
            Fill::Walls => "벽만",
            Fill::Floor => "바닥만",
            Fill::Frame => "뼈대",
            Fill::Sphere => "구",
            Fill::Dome => "돔",
            Fill::Cylinder => "원기둥",
            Fill::Pyramid => "피라미드",
            Fill::Line => "직선",
        }
    }
}

/// A click in the building toolbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildCommand {
    Fill(Fill, BlockId),
    /// Turns every filled cell of the selection into one block.
    ReplaceAll(BlockId),
    Erase,
    Copy,
    Paste,
    Stamp(Stamp),
    Rotate,
    MirrorX,
    MirrorZ,
    /// Puts the mirror planes where the player stands.
    MirrorHere,
    Undo,
    Redo,
    Deselect,
    GiveRod,
}

/// Lower and upper corner of the box spanned by two cells.
pub fn bounds(a: IVec3, b: IVec3) -> (IVec3, IVec3) {
    (
        IVec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
        IVec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
    )
}

pub fn volume(a: IVec3, b: IVec3) -> usize {
    let (lo, hi) = bounds(a, b);
    [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z].iter().map(|d| *d as usize + 1).product()
}

/// Cells of `fill` inside the box between two corners, or `None` when it is too large.
pub fn cells(fill: Fill, a: IVec3, c: IVec3) -> Option<Vec<IVec3>> {
    let (lo, hi) = bounds(a, c);
    if fill == Fill::Line {
        let steps = (hi.x - lo.x).max(hi.y - lo.y).max(hi.z - lo.z).max(1);
        let mut line: Vec<IVec3> = (0..=steps).map(|i| {
            let t = f64::from(i) / f64::from(steps);
            let at = |p: i32, q: i32| (f64::from(p) + f64::from(q - p) * t).round() as i32;
            IVec3::new(at(a.x, c.x), at(a.y, c.y), at(a.z, c.z))
        }).collect();
        line.dedup();
        return (line.len() <= MAX_CELLS).then_some(line);
    }
    if volume(a, c) > MAX_CELLS * 8 {
        return None;
    }
    let half = [f64::from(hi.x - lo.x + 1) * 0.5, f64::from(hi.y - lo.y + 1) * 0.5, f64::from(hi.z - lo.z + 1) * 0.5];
    let mut out = Vec::new();
    for y in lo.y..=hi.y {
        for z in lo.z..=hi.z {
            for x in lo.x..=hi.x {
                let edge = [x == lo.x || x == hi.x, y == lo.y || y == hi.y, z == lo.z || z == hi.z];
                let nx = (f64::from(x - lo.x) + 0.5 - half[0]) / half[0];
                let nz = (f64::from(z - lo.z) + 0.5 - half[2]) / half[2];
                let inside = match fill {
                    Fill::Solid => true,
                    Fill::Hollow => edge[0] || edge[1] || edge[2],
                    Fill::Walls => edge[0] || edge[2],
                    Fill::Floor => y == lo.y,
                    Fill::Frame => edge.iter().filter(|e| **e).count() >= 2,
                    Fill::Sphere => {
                        let ny = (f64::from(y - lo.y) + 0.5 - half[1]) / half[1];
                        nx * nx + ny * ny + nz * nz <= 1.0
                    }
                    Fill::Dome => {
                        // A shell standing on the floor of the box.
                        let ny = (f64::from(y - lo.y) + 0.5) / (half[1] * 2.0);
                        let r = nx * nx + ny * ny + nz * nz;
                        let shell = 1.0 - 1.4 / half[0].min(half[2]).max(1.5);
                        r <= 1.0 && r >= shell * shell
                    }
                    Fill::Cylinder => nx * nx + nz * nz <= 1.0,
                    Fill::Pyramid => {
                        let inset = y - lo.y;
                        x - lo.x >= inset && hi.x - x >= inset && z - lo.z >= inset && hi.z - z >= inset
                    }
                    Fill::Line => false,
                };
                if inside {
                    if out.len() >= MAX_CELLS {
                        return None;
                    }
                    out.push(IVec3::new(x, y, z));
                }
            }
        }
    }
    Some(out)
}

/// Quarter turns around +Y (x → z) of a cell offset.
pub fn turn_offset(p: IVec3, turns: u8) -> IVec3 {
    match turns % 4 {
        0 => p,
        1 => IVec3::new(-p.z, p.y, p.x),
        2 => IVec3::new(-p.x, p.y, -p.z),
        _ => IVec3::new(p.z, p.y, -p.x),
    }
}

/// The same block after `turns` quarter turns: stairs and road lines change direction.
pub fn turn_block(id: BlockId, turns: u8) -> BlockId {
    if let Some(mut bed) = BedPart::from_id(id) {
        bed.turns = (bed.turns + turns % 4) % 4;
        return bed.id();
    }
    if let Some(rail) = Rail::from_id(id) {
        return rail.map(|d| d + turns % 4).id();
    }
    if let Some((_, Form::Stairs(dir))) = shape_of(id) {
        // Climb directions in turning order: +X, +Z, -X, -Z.
        const RING: [u8; 4] = [0, 2, 1, 3];
        let at = RING.iter().position(|d| *d == dir).unwrap_or(0);
        let new = RING[(at + usize::from(turns)) % 4];
        return id - BlockId::from(dir) + BlockId::from(new);
    }
    match id {
        b::ROAD_LINE_X if turns % 2 == 1 => b::ROAD_LINE_Z,
        b::ROAD_LINE_Z if turns % 2 == 1 => b::ROAD_LINE_X,
        _ => id,
    }
}

/// Mirrored stairs climb the other way along the mirrored axis.
pub fn mirror_block(id: BlockId, x: bool, z: bool) -> BlockId {
    if let Some(mut bed) = BedPart::from_id(id) {
        let flip = if bed.turns % 2 == 0 { x } else { z };
        if flip { bed.turns ^= 2; }
        return bed.id();
    }
    if let Some(rail) = Rail::from_id(id) {
        return rail.map(|d| if if d % 2 == 0 { x } else { z } { d + 2 } else { d }).id();
    }
    if let Some((_, Form::Stairs(dir))) = shape_of(id) {
        let new = match dir {
            0 | 1 if x => 1 - dir,
            2 | 3 if z => 5 - dir,
            _ => dir,
        };
        return id - BlockId::from(dir) + BlockId::from(new);
    }
    id
}

/// Ready-made buildings to drop into the world and rework.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    Cottage,
    Watchtower,
    Fountain,
    Bridge,
    Windmill,
    Greenhouse,
    CastleWall,
    Highrise,
    StageLights,
    Airship,
}

impl Stamp {
    pub const ALL: [Stamp; 10] = [
        Stamp::Cottage, Stamp::Watchtower, Stamp::Fountain, Stamp::Bridge, Stamp::Windmill,
        Stamp::Greenhouse, Stamp::CastleWall, Stamp::Highrise, Stamp::StageLights, Stamp::Airship,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Stamp::Cottage => "오두막",
            Stamp::Watchtower => "망루",
            Stamp::Fountain => "분수",
            Stamp::Bridge => "아치 다리",
            Stamp::Windmill => "풍차",
            Stamp::Greenhouse => "온실",
            Stamp::CastleWall => "성벽과 문",
            Stamp::Highrise => "고층 빌딩",
            Stamp::StageLights => "네온 무대",
            Stamp::Airship => "비행선",
        }
    }

    /// Offsets from the clicked ground cell, `y = 0` being the first layer above it.
    pub fn blocks(self) -> Vec<(IVec3, BlockId)> {
        let mut m = Model::default();
        match self {
            Stamp::Cottage => {
                m.fill([-4, -1, -3], [4, -1, 3], b::COBBLESTONE);
                m.walls([-4, 0, -3], [4, 3, 3], b::OAK_PLANKS);
                for (x, z) in [(-4, -3), (4, -3), (-4, 3), (4, 3)] {
                    m.fill([x, 0, z], [x, 3, z], b::LOG);
                }
                for x in [-2, 2] {
                    m.fill([x, 1, -3], [x, 2, -3], b::CLEAR_GLASS);
                    m.fill([x, 1, 3], [x, 2, 3], b::CLEAR_GLASS);
                }
                m.fill([-4, 1, 0], [-4, 2, 0], b::CLEAR_GLASS);
                m.fill([4, 1, -1], [4, 2, 1], b::CLEAR_GLASS);
                m.set([0, 0, 3], b::DOOR_CLOSED);
                m.set([0, 1, 3], b::DOOR_CLOSED);
                // Gabled stair roof with an overhang.
                let stairs = b::SHAPED + 2 * 6;
                for i in 0..5 {
                    for x in -5..=5 {
                        m.set([x, 3 + i, -4 + i], stairs + 4);
                        m.set([x, 3 + i, 4 - i], stairs + 5);
                    }
                }
                for x in -5..=5 {
                    m.set([x, 7, 0], b::BRICKS);
                }
                for x in [-4, 4] {
                    m.fill([x, 4, -2], [x, 4, 2], b::OAK_PLANKS);
                    m.fill([x, 5, -1], [x, 5, 1], b::OAK_PLANKS);
                    m.set([x, 6, 0], b::OAK_PLANKS);
                }
                m.fill([3, 0, -2], [3, 9, -2], b::BRICKS);
                m.set([-3, 0, -2], b::BED_HEAD + 3);
                m.set([-3, 0, -1], b::BED_FOOT + 3);
                m.set([2, 0, -2], b::KILN);
                m.set([1, 0, -2], b::WORKBENCH);
                m.set([-3, 0, 2], b::BOOKSHELF);
                m.set([0, 2, 0], b::AMBER_LANTERN);
            }
            Stamp::Watchtower => {
                m.fill([-3, -1, -3], [3, -1, 3], b::MOSS_BRICK);
                m.walls([-3, 0, -3], [3, 13, 3], b::COBBLESTONE);
                for y in [4, 9] {
                    m.fill([-2, y, -2], [2, y, 2], b::OAK_PLANKS);
                }
                m.fill([-4, 14, -4], [4, 14, 4], b::MOSS_BRICK);
                m.walls([-4, 15, -4], [4, 15, 4], b::MOSS_BRICK);
                for i in -4..=4_i32 {
                    if i % 2 == 0 {
                        for (x, z) in [(i, -4), (i, 4), (-4, i), (4, i)] {
                            m.set([x, 16, z], b::MOSS_BRICK);
                        }
                    }
                }
                m.fill([0, 0, 3], [0, 1, 3], b::DOOR_CLOSED);
                m.fill([2, 0, -2], [2, 14, -2], b::LADDER);
                for y in [6, 11] {
                    for (x, z) in [(0, -3), (0, 3), (-3, 0), (3, 0)] {
                        m.set([x, y, z], b::CLEAR_GLASS);
                    }
                }
                for (x, z) in [(-3, -3), (3, 3)] {
                    m.set([x, 15, z], b::AMBER_LANTERN);
                }
            }
            Stamp::Fountain => {
                m.disc(6, -1, b::LIMESTONE);
                m.ring(6, 0, b::LIMESTONE);
                m.disc(5, 0, b::WATER);
                m.disc(2, 0, b::LIMESTONE);
                m.fill([0, 1, 0], [0, 4, 0], b::LIMESTONE);
                m.disc(2, 3, b::LIMESTONE);
                m.set([0, 5, 0], b::WATER);
                for (x, z) in [(4, 4), (-4, 4), (4, -4), (-4, -4)] {
                    m.fill([x, 0, z], [x, 1, z], b::LIMESTONE);
                    m.set([x, 2, z], b::AMBER_LANTERN);
                }
            }
            Stamp::Bridge => {
                for x in -9..=9_i32 {
                    let y = ((1.0 - (f64::from(x) / 9.5).powi(2)) * 4.0).round() as i32;
                    m.fill([x, y, -2], [x, y, 2], b::LIMESTONE);
                    m.fill([x, (y - 2).max(0), -2], [x, y - 1, -2], b::LIMESTONE);
                    m.fill([x, (y - 2).max(0), 2], [x, y - 1, 2], b::LIMESTONE);
                    m.set([x, y + 1, -2], b::FENCE);
                    m.set([x, y + 1, 2], b::FENCE);
                    if x % 6 == 0 {
                        m.set([x, y + 2, -2], b::AMBER_LANTERN);
                        m.set([x, y + 2, 2], b::AMBER_LANTERN);
                    }
                }
            }
            Stamp::Windmill => {
                for y in 0..=11 {
                    m.ring(4 - y / 4, y, if y < 3 { b::COBBLESTONE } else { b::LIMESTONE });
                }
                for i in 0..=3 {
                    m.disc(3 - i, 12 + i, b::BRICKS);
                }
                m.fill([0, 0, 4], [0, 1, 4], b::DOOR_CLOSED);
                m.set([0, 10, 3], b::LOG);
                m.set([0, 10, 4], b::LOG);
                for i in 1..=7 {
                    for (x, y, sx, sy) in [(i, 0, 0, 1), (-i, 0, 0, -1), (0, i, -1, 0), (0, -i, 1, 0)] {
                        m.set([x, 10 + y, 4], b::FENCE);
                        if i > 1 {
                            m.set([x + sx, 10 + y + sy, 4], b::WOOL);
                        }
                    }
                }
            }
            Stamp::Greenhouse => {
                m.fill([-5, -1, -4], [5, -1, 4], b::LIMESTONE);
                for (x0, x1) in [(-4, -2), (2, 4)] {
                    m.fill([x0, -1, -3], [x1, -1, 3], b::DIRT);
                }
                m.walls([-5, 0, -4], [5, 3, 4], b::CLEAR_GLASS);
                for (x, z) in [(-5, -4), (5, -4), (-5, 4), (5, 4), (0, -4)] {
                    m.fill([x, 0, z], [x, 3, z], b::PANEL_WHITE);
                }
                for i in 0..=4 {
                    m.fill([-5, 4 + i, -4 + i], [5, 4 + i, -4 + i], b::CLEAR_GLASS);
                    m.fill([-5, 4 + i, 4 - i], [5, 4 + i, 4 - i], b::CLEAR_GLASS);
                    for x in [-5, 5] {
                        m.fill([x, 4 + i, -4 + i], [x, 4 + i, 4 - i], b::CLEAR_GLASS);
                    }
                }
                m.fill([0, 0, 4], [0, 1, 4], b::DOOR_CLOSED);
                let flowers = [b::WILDFLOWER_GOLD, b::WILDFLOWER_BLUE, b::WILDFLOWER_CORAL];
                for z in -3..=3_i32 {
                    for x in [-4, -3, -2, 2, 3, 4_i32] {
                        m.set([x, 0, z], flowers[(x + z).rem_euclid(3) as usize]);
                    }
                }
                m.set([0, 6, 0], b::AMBER_LANTERN);
                m.fill([0, 7, 0], [0, 7, 0], b::FENCE);
            }
            Stamp::CastleWall => {
                m.fill([-12, 0, -1], [12, 7, 1], b::COBBLESTONE);
                m.fill([-12, 8, -2], [12, 8, 2], b::MOSS_BRICK);
                for x in -12..=12_i32 {
                    if x % 2 == 0 {
                        m.fill([x, 9, -2], [x, 10, -2], b::MOSS_BRICK);
                        m.fill([x, 9, 2], [x, 10, 2], b::MOSS_BRICK);
                    }
                }
                for cx in [-12, 12] {
                    for y in 0..=12 {
                        for z in -3..=3_i32 {
                            for x in -3..=3_i32 {
                                if x * x + z * z <= 10 && (x * x + z * z > 4 || y == 12) {
                                    m.set([cx + x, y, z], b::COBBLESTONE);
                                }
                            }
                        }
                    }
                    m.set([cx, 13, 0], b::AMBER_LANTERN);
                }
                m.fill([-2, 0, -1], [2, 4, 1], b::AIR);
                m.fill([-1, 5, -1], [1, 5, 1], b::AIR);
                m.set([-3, 3, 2], b::AMBER_LANTERN);
                m.set([3, 3, 2], b::AMBER_LANTERN);
            }
            Stamp::Highrise => {
                m.fill([-6, -1, -6], [6, -1, 6], b::CONCRETE);
                for y in 0..42 {
                    let wall = if y % 5 == 4 { b::PANEL_DARK } else { b::GLASS_TEAL };
                    m.walls([-6, y, -6], [6, y, 6], wall);
                    for (x, z) in [(-6, -6), (6, -6), (-6, 6), (6, 6)] {
                        m.set([x, y, z], b::PANEL_WHITE);
                    }
                    if y % 5 == 4 {
                        m.fill([-5, y, -5], [5, y, 5], b::CONCRETE);
                    }
                    m.set([0, y, 0], b::LIFT);
                }
                m.fill([-6, 42, -6], [6, 42, 6], b::CONCRETE);
                m.walls([-6, 43, -6], [6, 43, 6], b::NEON_CYAN);
                m.fill([0, 43, 0], [0, 50, 0], b::STEEL_FRAME);
                m.set([0, 51, 0], b::NEON_AMBER);
                m.fill([-1, 0, 6], [1, 2, 6], b::AIR);
                m.fill([-2, 3, 6], [2, 3, 7], b::NEON_AMBER);
            }
            Stamp::StageLights => {
                m.fill([-7, 0, -4], [7, 0, 4], b::PANEL_DARK);
                m.walls([-7, 0, -4], [7, 0, 4], b::NEON_CYAN);
                for x in [-7, 7] {
                    m.fill([x, 1, -4], [x, 7, -4], b::STEEL_FRAME);
                }
                m.fill([-7, 8, -4], [7, 8, -4], b::STEEL_FRAME);
                for x in (-6..=6).step_by(3) {
                    m.set([x, 7, -4], b::NEON_AMBER);
                }
                for (i, x) in (-5..=5).enumerate() {
                    m.fill([x, 1, -4], [x, 6, -4], b::PAINT + (i as u16 + 3) % 12);
                }
            }
            Stamp::Airship => {
                for x in -10..=10_i32 {
                    let r = (1.0 - (f64::from(x) / 10.8).powi(2)).max(0.0).sqrt() * 4.4;
                    for y in -5..=5_i32 {
                        for z in -5..=5_i32 {
                            let d = (f64::from(y * y + z * z)).sqrt();
                            if d <= r && d > r - 1.3 {
                                m.set([x, 14 + y, z], if (x + 100) % 5 == 0 { b::PAINT + 3 } else { b::WOOL });
                            }
                        }
                    }
                }
                m.fill([-4, 6, -1], [4, 6, 1], b::OAK_PLANKS);
                m.walls([-4, 7, -1], [4, 7, 1], b::FENCE);
                m.fill([0, 8, 0], [0, 9, 0], b::FENCE);
                m.fill([-3, 8, 0], [-3, 9, 0], b::FENCE);
                m.fill([3, 8, 0], [3, 9, 0], b::FENCE);
                m.set([0, 5, 0], b::AMBER_LANTERN);
                m.fill([-13, 14, 0], [-11, 17, 0], b::PAINT + 3);
                m.fill([-13, 14, -2], [-11, 14, 2], b::PAINT + 3);
            }
        }
        m.finish()
    }
}

/// Later writes replace earlier ones, so stamps can carve into themselves.
#[derive(Default)]
struct Model(FxHashMap<IVec3, BlockId>);

impl Model {
    fn set(&mut self, p: [i32; 3], id: BlockId) {
        self.0.insert(IVec3::new(p[0], p[1], p[2]), id);
    }

    fn fill(&mut self, a: [i32; 3], c: [i32; 3], id: BlockId) {
        for y in a[1]..=c[1] {
            for z in a[2]..=c[2] {
                for x in a[0]..=c[0] {
                    self.set([x, y, z], id);
                }
            }
        }
    }

    fn walls(&mut self, a: [i32; 3], c: [i32; 3], id: BlockId) {
        self.fill([a[0], a[1], a[2]], [c[0], c[1], a[2]], id);
        self.fill([a[0], a[1], c[2]], [c[0], c[1], c[2]], id);
        self.fill([a[0], a[1], a[2]], [a[0], c[1], c[2]], id);
        self.fill([c[0], a[1], a[2]], [c[0], c[1], c[2]], id);
    }

    fn disc(&mut self, r: i32, y: i32, id: BlockId) {
        for z in -r..=r {
            for x in -r..=r {
                if x * x + z * z <= r * r + r / 2 {
                    self.set([x, y, z], id);
                }
            }
        }
    }

    fn ring(&mut self, r: i32, y: i32, id: BlockId) {
        for z in -r..=r {
            for x in -r..=r {
                let d = x * x + z * z;
                if d <= r * r + r / 2 && d > (r - 1) * (r - 1) + (r - 1) / 2 {
                    self.set([x, y, z], id);
                }
            }
        }
    }

    /// Bottom-up, supported blocks last, so nothing is placed before what holds it.
    fn finish(self) -> Vec<(IVec3, BlockId)> {
        let mut out: Vec<_> = self.0.into_iter().collect();
        out.sort_by_key(|(p, id)| (crate::world::block::needs_support(*id), p.y, p.z, p.x));
        out
    }
}

/// One undoable change: cell, block before and block after.
pub type Change = (IVec3, BlockId, BlockId);

#[derive(Default)]
pub struct BuildTools {
    pub corner_a: Option<IVec3>,
    pub corner_b: Option<IVec3>,
    clipboard: Vec<(IVec3, BlockId)>,
    /// Stamp ready to be dropped; `None` pastes the clipboard.
    pub stamp: Option<Stamp>,
    /// Whether the next right click drops the stamp or clipboard.
    pub pasting: bool,
    pub turns: u8,
    pub mirror_x: bool,
    pub mirror_z: bool,
    pub mirror_center: IVec3,
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    pending: VecDeque<(IVec3, BlockId)>,
    recording: Option<Vec<Change>>,
}

impl BuildTools {
    pub fn clear(&mut self) {
        let clipboard = std::mem::take(&mut self.clipboard);
        *self = Self { clipboard, ..Default::default() };
    }

    pub fn selection(&self) -> Option<(IVec3, IVec3)> {
        Some(bounds(self.corner_a?, self.corner_b?))
    }

    pub fn undo_depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    pub fn clipboard_len(&self) -> usize {
        self.clipboard.len()
    }

    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn remaining(&self) -> usize {
        self.pending.len()
    }

    pub fn copy(&mut self, origin: IVec3, blocks: impl Iterator<Item = (IVec3, BlockId)>) {
        self.clipboard = blocks
            .map(|(p, id)| (IVec3::new(p.x - origin.x, p.y - origin.y, p.z - origin.z), id))
            .collect();
        self.clipboard.sort_by_key(|(p, id)| (crate::world::block::needs_support(*id), p.y));
    }

    /// Turned blocks of the current stamp or clipboard, relative to the paste point.
    pub fn ghost(&self) -> Vec<(IVec3, BlockId)> {
        let source = match self.stamp {
            Some(stamp) => stamp.blocks(),
            None => self.clipboard.clone(),
        };
        source.into_iter().map(|(p, id)| (turn_offset(p, self.turns), turn_block(id, self.turns))).collect()
    }

    /// Bounding box of [`Self::ghost`].
    pub fn ghost_bounds(&self) -> Option<(IVec3, IVec3)> {
        let ghost = self.ghost();
        let first = ghost.first()?.0;
        Some(ghost.iter().fold((first, first), |(lo, hi), (p, _)| {
            (bounds(lo, *p).0, bounds(hi, *p).1)
        }))
    }

    /// Mirror images of one edit (without the edit itself).
    pub fn mirrored(&self, p: IVec3, id: BlockId) -> Vec<(IVec3, BlockId)> {
        let c = self.mirror_center;
        let mut out = Vec::new();
        for (x, z) in [(true, false), (false, true), (true, true)] {
            if (x && !self.mirror_x) || (z && !self.mirror_z) {
                continue;
            }
            let q = IVec3::new(if x { 2 * c.x - p.x } else { p.x }, p.y, if z { 2 * c.z - p.z } else { p.z });
            if q != p && !out.iter().any(|(o, _)| *o == q) {
                out.push((q, mirror_block(id, x, z)));
            }
        }
        out
    }

    /// Queues a new operation; the caller drains it with [`Self::next_edits`].
    pub fn begin(&mut self, edits: impl IntoIterator<Item = (IVec3, BlockId)>) {
        self.finish_recording();
        self.pending.extend(edits);
        self.recording = Some(Vec::new());
        self.redo.clear();
    }

    pub fn next_edits(&mut self, budget: usize) -> Vec<(IVec3, BlockId)> {
        let n = budget.min(self.pending.len());
        self.pending.drain(..n).collect()
    }

    /// Reports an applied change of the running operation.
    pub fn record(&mut self, change: Change) {
        if let Some(r) = &mut self.recording {
            r.push(change);
        }
    }

    /// Closes the running operation once its queue is empty.
    pub fn finish_recording(&mut self) {
        if let Some(changes) = self.recording.take() {
            self.push_undo(changes);
        }
    }

    fn push_undo(&mut self, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        if self.undo.len() >= MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(changes);
    }

    /// Records a hand-made edit as its own step.
    pub fn record_single(&mut self, changes: Vec<Change>) {
        self.redo.clear();
        self.push_undo(changes);
    }

    /// Starts taking back (or repeating) the latest step. False when there is nothing to do.
    pub fn step_history(&mut self, back: bool) -> bool {
        if self.busy() {
            return false;
        }
        self.finish_recording();
        let Some(changes) = (if back { self.undo.pop() } else { self.redo.pop() }) else { return false };
        if back {
            // Reverse order restores cells written twice to their first state.
            self.pending.extend(changes.iter().rev().map(|&(p, old, _)| (p, old)));
            self.redo.push(changes);
        } else {
            self.pending.extend(changes.iter().map(|&(p, _, new)| (p, new)));
            self.undo.push(changes);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32, z: i32) -> IVec3 {
        IVec3::new(x, y, z)
    }

    #[test]
    fn shapes_stay_inside_their_box() {
        let (a, c) = (at(-4, 10, 3), at(6, 18, 13));
        for fill in Fill::ALL {
            let cells = cells(fill, a, c).unwrap();
            assert!(!cells.is_empty(), "{fill:?}");
            assert!(cells.iter().all(|p| (-4..=6).contains(&p.x) && (10..=18).contains(&p.y) && (3..=13).contains(&p.z)));
        }
        assert_eq!(cells(Fill::Solid, a, c).unwrap().len(), volume(a, c));
        assert_eq!(cells(Fill::Hollow, at(0, 0, 0), at(2, 2, 2)).unwrap().len(), 26);
        assert!(cells(Fill::Solid, at(0, 0, 0), at(300, 200, 300)).is_none());
    }

    #[test]
    fn four_quarter_turns_restore_everything() {
        for id in b::SHAPED..b::SHAPED + 12 {
            let mut turned = id;
            for _ in 0..4 {
                turned = turn_block(turned, 1);
            }
            assert_eq!(turned, id);
            assert_eq!(turn_block(turn_block(id, 1), 1), turn_block(id, 2));
            assert_eq!(mirror_block(mirror_block(id, true, true), true, true), id);
        }
        let p = at(3, 1, -7);
        assert_eq!(turn_offset(turn_offset(p, 3), 1), p);
        // +X climbs toward +Z after a quarter turn, exactly like the offset does.
        assert_eq!(turn_offset(at(1, 0, 0), 1), at(0, 0, 1));
        assert_eq!(turn_block(b::SHAPED + 2, 1), b::SHAPED + 4);
    }

    #[test]
    fn stamps_are_valid_and_compact() {
        for stamp in Stamp::ALL {
            let blocks = stamp.blocks();
            assert!(blocks.len() > 60 && blocks.len() < MAX_CELLS, "{stamp:?} {}", blocks.len());
            assert!(blocks.iter().all(|(_, id)| (*id as usize) < b::BLOCK_COUNT));
        }
    }

    #[test]
    fn undo_and_redo_replay_changes() {
        let mut tools = BuildTools::default();
        let mut world: FxHashMap<IVec3, BlockId> = FxHashMap::default();
        let run = |tools: &mut BuildTools, world: &mut FxHashMap<IVec3, BlockId>| {
            while tools.busy() {
                for (p, id) in tools.next_edits(7) {
                    let old = world.insert(p, id).unwrap_or(b::AIR);
                    tools.record((p, old, id));
                }
            }
            tools.finish_recording();
        };
        let cells = cells(Fill::Solid, at(0, 0, 0), at(3, 3, 3)).unwrap();
        tools.begin(cells.iter().map(|&p| (p, b::STONE)));
        run(&mut tools, &mut world);
        tools.begin(cells.iter().map(|&p| (p, b::BRICKS)));
        run(&mut tools, &mut world);
        assert!(world.values().all(|id| *id == b::BRICKS));
        assert!(tools.step_history(true));
        run(&mut tools, &mut world);
        assert!(world.values().all(|id| *id == b::STONE));
        assert!(tools.step_history(true));
        run(&mut tools, &mut world);
        assert!(world.values().all(|id| *id == b::AIR));
        assert!(!tools.step_history(true));
        assert!(tools.step_history(false));
        run(&mut tools, &mut world);
        assert!(world.values().all(|id| *id == b::STONE));
        assert_eq!(tools.undo_depth(), (1, 1));
    }
}
