use crate::world::block::{
    block_id, fluid_level, is_flora, is_fluid, is_lava, is_lava_source, is_water,
    is_water_source, is_waterlogged, lava_block_for_level, water_block_for_level, BlockRegistry,
};
use crate::world::dimension::DimensionId;
use crate::world::types::{pos_mod, BlockId, IVec3, SectionCoord, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::World;
use rustc_hash::FxHashSet;
use std::collections::VecDeque;

const DIRS_4: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIRS_6: [IVec3; 6] = [
    IVec3::new(1, 0, 0),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(0, -1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(0, 0, -1),
];

#[inline]
const fn add_i(a: IVec3, b: IVec3) -> IVec3 {
    IVec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FluidKind {
    Water,
    Lava,
}

impl FluidKind {
    #[inline]
    fn matches(self, id: BlockId) -> bool {
        match self {
            FluidKind::Water => is_water(id),
            FluidKind::Lava => is_lava(id),
        }
    }

    #[inline]
    fn is_source(self, id: BlockId) -> bool {
        match self {
            FluidKind::Water => is_water_source(id),
            FluidKind::Lava => is_lava_source(id),
        }
    }

    #[inline]
    fn block_for_level(self, lvl: u8) -> BlockId {
        match self {
            FluidKind::Water => water_block_for_level(lvl),
            FluidKind::Lava => lava_block_for_level(lvl),
        }
    }
}

/// Cellular Minecraft-style fluid automaton supporting flowing water, lava, buckets,
/// infinite 2x2 water sources, steepest-descent flow, draining, and obsidian/cobblestone/stone reactions.
pub struct FluidSimulator {
    water_queue: VecDeque<IVec3>,
    water_set: FxHashSet<IVec3>,
    lava_queue: VecDeque<IVec3>,
    lava_set: FxHashSet<IVec3>,
    water_accum: f32,
    lava_accum: f32,
}

impl Default for FluidSimulator {
    fn default() -> Self {
        Self::new()
    }
}

impl FluidSimulator {
    pub fn new() -> Self {
        Self {
            water_queue: VecDeque::with_capacity(512),
            water_set: FxHashSet::default(),
            lava_queue: VecDeque::with_capacity(256),
            lava_set: FxHashSet::default(),
            water_accum: 0.0,
            lava_accum: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.water_queue.clear();
        self.water_set.clear();
        self.lava_queue.clear();
        self.lava_set.clear();
        self.water_accum = 0.0;
        self.lava_accum = 0.0;
    }

    #[inline]
    fn enqueue_water(&mut self, p: IVec3) {
        if (WORLD_MIN_Y + 1..WORLD_MAX_Y).contains(&p.y) && self.water_set.insert(p) {
            self.water_queue.push_back(p);
        }
    }

    #[inline]
    fn enqueue_lava(&mut self, p: IVec3) {
        if (WORLD_MIN_Y + 1..WORLD_MAX_Y).contains(&p.y) && self.lava_set.insert(p) {
            self.lava_queue.push_back(p);
        }
    }

    /// Wakes up `pos` and its 6 orthogonal neighbors whenever a block or fluid changes.
    pub fn notify_neighbors(&mut self, pos: IVec3, world: &World) {
        let mut pts = [pos; 7];
        for (i, d) in DIRS_6.iter().enumerate() {
            pts[i + 1] = add_i(pos, *d);
        }
        let mut has_water = false;
        let mut has_lava = false;
        for &p in &pts {
            let b = world.get_block(p.x, p.y, p.z, false);
            if is_water(b) {
                has_water = true;
            }
            if is_lava(b) {
                has_lava = true;
            }
            // Check 1 extra hop around orthogonal neighbors so breaking dam walls wakes liquids immediately
            for &d in &DIRS_6 {
                let nb = world.get_block(p.x + d.x, p.y + d.y, p.z + d.z, false);
                if is_water(nb) {
                    has_water = true;
                }
                if is_lava(nb) {
                    has_lava = true;
                }
            }
        }
        if has_water {
            for &p in &pts {
                self.enqueue_water(p);
            }
        }
        if has_lava {
            for &p in &pts {
                self.enqueue_lava(p);
            }
        }
    }

    fn set_and_track(
        &mut self,
        p: IVec3,
        new_id: BlockId,
        world: &World,
        touched: &mut FxHashSet<SectionCoord>,
    ) -> bool {
        let cur = world.get_block(p.x, p.y, p.z, false);
        if cur == new_id {
            return false;
        }
        if let Some(c) = world.set_block(p.x, p.y, p.z, new_id) {
            touched.insert(c);
            let lx = pos_mod(p.x, SECTION_SIZE_I32);
            let ly = pos_mod(p.y, SECTION_SIZE_I32);
            let lz = pos_mod(p.z, SECTION_SIZE_I32);
            if lx == 0 {
                touched.insert(SectionCoord::new(c.x - 1, c.y, c.z));
            } else if lx == SECTION_SIZE_I32 - 1 {
                touched.insert(SectionCoord::new(c.x + 1, c.y, c.z));
            }
            if ly == 0 {
                touched.insert(SectionCoord::new(c.x, c.y - 1, c.z));
            } else if ly == SECTION_SIZE_I32 - 1 {
                touched.insert(SectionCoord::new(c.x, c.y + 1, c.z));
            }
            if lz == 0 {
                touched.insert(SectionCoord::new(c.x, c.y, c.z - 1));
            } else if lz == SECTION_SIZE_I32 - 1 {
                touched.insert(SectionCoord::new(c.x, c.y, c.z + 1));
            }
            true
        } else {
            false
        }
    }

    pub fn step(&mut self, dt: f32, world: &World, blocks: &BlockRegistry) -> Vec<SectionCoord> {
        let mut touched = FxHashSet::default();
        self.water_accum += dt.max(0.0);
        self.lava_accum += dt.max(0.0);

        let water_interval = 0.20_f32;
        if self.water_accum >= water_interval {
            self.water_accum = (self.water_accum - water_interval).min(water_interval);
            self.tick_kind(FluidKind::Water, 7, world, blocks, &mut touched);
        }

        let is_ember = world.dimension() == DimensionId::EmberDepths;
        let lava_interval = if is_ember { 0.25 } else { 0.75 };
        let lava_max_dist = if is_ember { 7 } else { 3 };
        if self.lava_accum >= lava_interval {
            self.lava_accum = (self.lava_accum - lava_interval).min(lava_interval);
            self.tick_kind(FluidKind::Lava, lava_max_dist, world, blocks, &mut touched);
        }

        touched.into_iter().collect()
    }

    fn enqueue_kind(&mut self, kind: FluidKind, p: IVec3) {
        match kind {
            FluidKind::Water => self.enqueue_water(p),
            FluidKind::Lava => self.enqueue_lava(p),
        }
    }

    fn tick_kind(
        &mut self,
        kind: FluidKind,
        max_dist: u8,
        world: &World,
        blocks: &BlockRegistry,
        touched: &mut FxHashSet<SectionCoord>,
    ) {
        let count = match kind {
            FluidKind::Water => self.water_queue.len().min(256),
            FluidKind::Lava => self.lava_queue.len().min(256),
        };
        if count == 0 {
            return;
        }

        for _ in 0..count {
            let p = match kind {
                FluidKind::Water => {
                    let Some(p) = self.water_queue.pop_front() else {
                        break;
                    };
                    self.water_set.remove(&p);
                    p
                }
                FluidKind::Lava => {
                    let Some(p) = self.lava_queue.pop_front() else {
                        break;
                    };
                    self.lava_set.remove(&p);
                    p
                }
            };

            // Only tick loaded neighborhood
            if world.get_section(SectionCoord::from_world_block(p.x, p.y, p.z)).is_none() {
                continue;
            }

            let cur = world.get_block(p.x, p.y, p.z, false);

            // Infinite water source check on empty / flowing / falling water cells
            if kind == FluidKind::Water
                && (cur == block_id::AIR || (is_water(cur) && !is_water_source(cur)))
            {
                let below = world.get_block(p.x, p.y - 1, p.z, false);
                if blocks.get(below).collidable || is_water_source(below) {
                    let src_neighbors = DIRS_4
                        .iter()
                        .filter(|&&(dx, dz)| is_water_source(world.get_block(p.x + dx, p.y, p.z + dz, false)))
                        .count();
                    if src_neighbors >= 2
                        && self.set_and_track(p, block_id::WATER, world, touched)
                    {
                        for d in DIRS_6 {
                            self.enqueue_kind(kind, add_i(p, d));
                        }
                        self.enqueue_kind(kind, p);
                        continue;
                    }
                }
            }

            if !kind.matches(cur) {
                continue;
            }
            let Some(mut cur_level) = fluid_level(cur) else {
                continue;
            };

            // 1. Update / validate non-source cell against upstream neighbors (draining if cut off)
            if cur_level != 0 {
                let above = world.get_block(p.x, p.y + 1, p.z, false);
                if kind.matches(above) {
                    if cur_level != 8 {
                        cur_level = 8;
                        if self.set_and_track(p, kind.block_for_level(8), world, touched) {
                            for d in DIRS_6 {
                                self.enqueue_kind(kind, add_i(p, d));
                            }
                        }
                    }
                } else {
                    let mut best_in: Option<u8> = None;
                    for &(dx, dz) in &DIRS_4 {
                        let nb = world.get_block(p.x + dx, p.y, p.z + dz, false);
                        if kind.matches(nb) {
                            if let Some(nl) = fluid_level(nb) {
                                // Neighbor with level 0..max_dist feeds horizontally; falling (8) feeds out as level 1 if resting
                                let incoming = if nl == 8 { 1 } else { nl + 1 };
                                if incoming <= max_dist {
                                    best_in = Some(match best_in {
                                        None => incoming,
                                        Some(prev) => prev.min(incoming),
                                    });
                                }
                            }
                        }
                    }
                    let target_lvl = match best_in {
                        Some(b) if cur_level == 8 || b != cur_level => Some(b),
                        Some(_) => None,
                        None => {
                            // No upstream feed -> drain progressively
                            if cur_level == 8 || cur_level >= max_dist {
                                Some(255) // Remove to AIR
                            } else {
                                Some(cur_level + 1)
                            }
                        }
                    };
                    if let Some(tl) = target_lvl {
                        let next_blk = if tl > max_dist {
                            block_id::AIR
                        } else {
                            kind.block_for_level(tl)
                        };
                        if self.set_and_track(p, next_blk, world, touched) {
                            for d in DIRS_6 {
                                self.enqueue_kind(kind, add_i(p, d));
                            }
                            if next_blk != block_id::AIR {
                                self.enqueue_kind(kind, p);
                            }
                        }
                        if next_blk == block_id::AIR {
                            continue;
                        }
                        cur_level = tl;
                    }
                }
            }

            // 2. Downward flow & vertical fluid interactions
            let below_pos = IVec3::new(p.x, p.y - 1, p.z);
            let below = world.get_block(below_pos.x, below_pos.y, below_pos.z, false);
            let mut flowed_down = false;

            if p.y > WORLD_MIN_Y + 1 {
                if kind == FluidKind::Water && is_lava(below) {
                    let res = if is_lava_source(below) {
                        block_id::OBSIDIAN
                    } else {
                        block_id::COBBLESTONE
                    };
                    if self.set_and_track(below_pos, res, world, touched) {
                        self.enqueue_water(below_pos);
                        self.enqueue_lava(below_pos);
                        for d in DIRS_6 {
                            self.enqueue_water(add_i(below_pos, d));
                            self.enqueue_lava(add_i(below_pos, d));
                        }
                    }
                } else if kind == FluidKind::Lava && is_water(below) {
                    if self.set_and_track(below_pos, block_id::STONE, world, touched) {
                        self.enqueue_water(below_pos);
                        self.enqueue_lava(below_pos);
                        for d in DIRS_6 {
                            self.enqueue_water(add_i(below_pos, d));
                            self.enqueue_lava(add_i(below_pos, d));
                        }
                    }
                } else if below == block_id::AIR
                    || (is_flora(below) && !(kind == FluidKind::Water && is_waterlogged(below)))
                    || (kind.matches(below) && !kind.is_source(below) && fluid_level(below) != Some(8))
                {
                    let next_fall = kind.block_for_level(8);
                    if self.set_and_track(below_pos, next_fall, world, touched) {
                        self.enqueue_kind(kind, below_pos);
                        for d in DIRS_6 {
                            self.enqueue_kind(kind, add_i(below_pos, d));
                        }
                    }
                    flowed_down = true;
                } else if kind.matches(below) {
                    flowed_down = true;
                }
            }

            // 3. Horizontal spread
            // Spread horizontally when on solid/other-source ground, or when this cell is itself a source!
            let can_spread_sideways = cur_level == 0
                || (!flowed_down && blocks.get(below).collidable)
                || kind.is_source(below);
            let out_level = if cur_level == 8 { 1 } else { cur_level + 1 };

            if can_spread_sideways && out_level <= max_dist {
                let slope_mask = find_steepest_descent_mask(p, kind, world, blocks);
                for (di, &(dx, dz)) in DIRS_4.iter().enumerate() {
                    if slope_mask != 0 && (slope_mask & (1 << di)) == 0 {
                        continue;
                    }
                    let np = IVec3::new(p.x + dx, p.y, p.z + dz);
                    let nb = world.get_block(np.x, np.y, np.z, false);

                    if kind == FluidKind::Water && is_lava(nb) {
                        let res = if is_lava_source(nb) {
                            block_id::OBSIDIAN
                        } else {
                            block_id::COBBLESTONE
                        };
                        if self.set_and_track(np, res, world, touched) {
                            for d in DIRS_6 {
                                self.enqueue_water(add_i(np, d));
                                self.enqueue_lava(add_i(np, d));
                            }
                        }
                    } else if kind == FluidKind::Lava && is_water(nb) {
                        if self.set_and_track(np, block_id::COBBLESTONE, world, touched) {
                            for d in DIRS_6 {
                                self.enqueue_water(add_i(np, d));
                                self.enqueue_lava(add_i(np, d));
                            }
                        }
                    } else if can_fluid_replace(nb, kind, out_level, blocks) {
                        let next_blk = kind.block_for_level(out_level);
                        if self.set_and_track(np, next_blk, world, touched) {
                            self.enqueue_kind(kind, np);
                            for d in DIRS_6 {
                                self.enqueue_kind(kind, add_i(np, d));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[inline]
fn can_fluid_replace(
    target: BlockId,
    kind: FluidKind,
    incoming_lvl: u8,
    blocks: &BlockRegistry,
) -> bool {
    if target == block_id::AIR {
        return true;
    }
    if is_flora(target) {
        return !(kind == FluidKind::Water && is_waterlogged(target));
    }
    if blocks.get(target).collidable || is_fluid(target) {
        if kind.matches(target) && !kind.is_source(target) {
            let cur = fluid_level(target).unwrap_or(8);
            return incoming_lvl < cur && cur != 8;
        }
        return false;
    }
    false
}

/// Checks 1..=4 blocks horizontally to prefer directions leading to an open dropoff (`slope_mask`), matching Minecraft.
fn find_steepest_descent_mask(
    origin: IVec3,
    kind: FluidKind,
    world: &World,
    blocks: &BlockRegistry,
) -> u8 {
    let mut best_dist = 5_u8;
    let mut best_mask = 0_u8;

    for (di, &(dx, dz)) in DIRS_4.iter().enumerate() {
        let sx = origin.x + dx;
        let sz = origin.z + dz;
        let sb = world.get_block(sx, origin.y, sz, false);
        if sb != block_id::AIR && !kind.matches(sb) && blocks.get(sb).collidable {
            continue;
        }
        let s_below = world.get_block(sx, origin.y - 1, sz, false);
        if s_below == block_id::AIR || kind.matches(s_below) {
            if 1 < best_dist {
                best_dist = 1;
                best_mask = 1 << di;
            } else if 1 == best_dist {
                best_mask |= 1 << di;
            }
            continue;
        }

        // Shallow BFS up to distance 4 from `(sx, origin.y, sz)`
        let mut q: VecDeque<(i32, i32, u8)> = VecDeque::with_capacity(16);
        q.push_back((sx, sz, 2));
        'bfs: while let Some((cx, cz, d)) = q.pop_front() {
            if d >= best_dist || d > 4 {
                continue;
            }
            for &(nx_off, nz_off) in &DIRS_4 {
                let nx = cx + nx_off;
                let nz = cz + nz_off;
                let nb = world.get_block(nx, origin.y, nz, false);
                if nb != block_id::AIR && !kind.matches(nb) && blocks.get(nb).collidable {
                    continue;
                }
                let n_below = world.get_block(nx, origin.y - 1, nz, false);
                if n_below == block_id::AIR || kind.matches(n_below) {
                    if d < best_dist {
                        best_dist = d;
                        best_mask = 1 << di;
                    } else if d == best_dist {
                        best_mask |= 1 << di;
                    }
                    break 'bfs;
                }
                if d < 4 {
                    q.push_back((nx, nz, d + 1));
                }
            }
        }
    }

    if best_dist <= 4 {
        best_mask
    } else {
        0
    }
}
