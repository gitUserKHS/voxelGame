use crate::world::block::{
    block_id, is_fluid, is_lava, is_water, is_water_or_waterlogged, BlockRegistry,
};
use crate::world::fluids::FluidSimulator;
use crate::world::types::{
    pos_mod, DVec3, IVec3, SectionCoord, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use crate::world::world::World;
use rustc_hash::FxHashSet;

#[inline]
fn mark_touched_with_borders(touched: &mut FxHashSet<SectionCoord>, p: IVec3, c: SectionCoord) {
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
}

/// Minecraft-inspired random-tick world simulation engine:
/// - Grass / Savanna Grass spreads onto lit adjacent Dirt (`dx,dz in -1..=1`, `dy in -3..=1`)
/// - Covered Grass decays to Dirt when opaque solid or fluid sits on top
/// - Ice melts near high-light heat sources (`AMBER_LANTERN`, `GLOW_CRYSTAL`, `LAVA`, `MAGMA`)
/// - Reeds, Cacti, and Kelp slowly grow upward when conditions match
/// - Wet Moss weathers Cobblestone into Moss Brick; Mud near Lava bakes into Clay
pub struct RandomTicker {
    accum: f32,
    rng: u64,
}

impl Default for RandomTicker {
    fn default() -> Self {
        Self::new()
    }
}

impl RandomTicker {
    pub fn new() -> Self {
        Self {
            accum: 0.0,
            rng: 0x243f6a8885a308d3,
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    #[inline]
    fn next_range(&mut self, bound: u32) -> u32 {
        (self.next_u64() % bound as u64) as u32
    }

    pub fn step(
        &mut self,
        dt: f32,
        player_pos: DVec3,
        random_tick_speed: u32,
        world: &World,
        blocks: &BlockRegistry,
        fluids: &mut FluidSimulator,
    ) -> Vec<SectionCoord> {
        if random_tick_speed == 0 {
            return Vec::new();
        }
        self.accum += dt.max(0.0);
        let tick_dt = 0.05_f32;
        if self.accum < tick_dt {
            return Vec::new();
        }
        let steps = ((self.accum / tick_dt).floor() as usize).min(2);
        self.accum -= steps as f32 * tick_dt;

        let center = SectionCoord::from_world_block(
            player_pos.x.floor() as i32,
            player_pos.y.floor() as i32,
            player_pos.z.floor() as i32,
        );

        let mut loaded = Vec::with_capacity(160);
        for dy in -2..=2_i32 {
            for dz in -4..=4_i32 {
                for dx in -4..=4_i32 {
                    let c = SectionCoord::new(center.x + dx, center.y + dy, center.z + dz);
                    let wy0 = c.y * SECTION_SIZE_I32;
                    if wy0 > WORLD_MAX_Y || wy0 + SECTION_SIZE_I32 - 1 < WORLD_MIN_Y {
                        continue;
                    }
                    if world.get_section(c).is_some() {
                        loaded.push(c);
                    }
                }
            }
        }
        if loaded.is_empty() {
            return Vec::new();
        }

        let per_section = (random_tick_speed * 2).clamp(1, 48) as usize;
        let max_total = (512 / steps.max(1)).max(16);
        let mut budget = max_total;
        let mut touched = FxHashSet::default();

        for _ in 0..steps {
            // Sample across sections in a randomized stride so every nearby chunk receives ticks smoothly
            let start = self.next_range(loaded.len() as u32) as usize;
            let count = (loaded.len()).min(24);
            for offset in 0..count {
                if budget == 0 {
                    break;
                }
                let sec_c = loaded[(start + offset * 7) % loaded.len()];
                let ox = sec_c.x * SECTION_SIZE_I32;
                let oy = sec_c.y * SECTION_SIZE_I32;
                let oz = sec_c.z * SECTION_SIZE_I32;
                let n = per_section.min(budget);
                for _ in 0..n {
                    let r = self.next_u64();
                    let lx = (r & 31) as i32;
                    let ly = ((r >> 5) & 31) as i32;
                    let lz = ((r >> 10) & 31) as i32;
                    let wp = IVec3::new(ox + lx, oy + ly, oz + lz);
                    self.tick_single_block(wp, world, blocks, fluids, &mut touched);
                }
                budget = budget.saturating_sub(n);
            }
        }

        touched.into_iter().collect()
    }

    /// Evaluates random-tick behavior for one voxel at `pos` and records modified sections.
    pub fn tick_single_block(
        &mut self,
        pos: IVec3,
        world: &World,
        blocks: &BlockRegistry,
        fluids: &mut FluidSimulator,
        touched: &mut FxHashSet<SectionCoord>,
    ) {
        if !(WORLD_MIN_Y + 1..WORLD_MAX_Y).contains(&pos.y) {
            return;
        }
        let id = world.get_block(pos.x, pos.y, pos.z, false);
        match id {
            block_id::GRASS | block_id::SAVANNA_GRASS => {
                let above = world.get_block(pos.x, pos.y + 1, pos.z, false);
                if blocks.get(above).opaque || is_fluid(above) {
                    if let Some(c) = world.set_block(pos.x, pos.y, pos.z, block_id::DIRT) {
                        mark_touched_with_borders(touched, pos, c);
                    }
                    return;
                }

                // Check light availability directly above (open skylight or nearby warm lantern/crystal)
                let open_sky = (1..=8).all(|dy| {
                    let b = world.get_block(pos.x, pos.y + dy, pos.z, false);
                    !blocks.get(b).opaque
                });
                let near_light = open_sky || has_nearby_light(world, blocks, IVec3::new(pos.x, pos.y + 1, pos.z), 4, 9);
                if !near_light {
                    return;
                }

                for _ in 0..4 {
                    let r = self.next_u64();
                    let dx = ((r % 3) as i32) - 1;
                    let dz = (((r >> 4) % 3) as i32) - 1;
                    let dy = (((r >> 8) % 5) as i32) - 3; // -3..=+1
                    let tp = IVec3::new(pos.x + dx, pos.y + dy, pos.z + dz);
                    if world.get_block(tp.x, tp.y, tp.z, false) == block_id::DIRT {
                        let t_above = world.get_block(tp.x, tp.y + 1, tp.z, false);
                        if !blocks.get(t_above).opaque && !is_fluid(t_above) {
                            if let Some(c) = world.set_block(tp.x, tp.y, tp.z, id) {
                                mark_touched_with_borders(touched, tp, c);
                            }
                        }
                    }
                }
            }

            block_id::ICE => {
                if has_nearby_light(world, blocks, pos, 3, 12) {
                    if let Some(c) = world.set_block(pos.x, pos.y, pos.z, block_id::WATER) {
                        mark_touched_with_borders(touched, pos, c);
                        fluids.notify_neighbors(pos, world);
                    }
                }
            }

            block_id::REED => {
                if world.get_block(pos.x, pos.y + 1, pos.z, false) == block_id::AIR
                    && self.next_range(8) == 0
                {
                    let mut height = 1;
                    while height < 3
                        && world.get_block(pos.x, pos.y - height, pos.z, false) == block_id::REED
                    {
                        height += 1;
                    }
                    if height < 3 {
                        let base_y = pos.y - height;
                        let near_water = (-2..=2_i32).any(|dz| {
                            (-2..=2_i32).any(|dx| is_water(world.get_block(pos.x + dx, base_y, pos.z + dz, false)))
                        });
                        if near_water {
                            let gp = IVec3::new(pos.x, pos.y + 1, pos.z);
                            if let Some(c) = world.set_block(gp.x, gp.y, gp.z, block_id::REED) {
                                mark_touched_with_borders(touched, gp, c);
                            }
                        }
                    }
                }
            }

            block_id::CACTUS => {
                if world.get_block(pos.x, pos.y + 1, pos.z, false) == block_id::AIR
                    && self.next_range(10) == 0
                {
                    let mut height = 1;
                    while height < 3
                        && world.get_block(pos.x, pos.y - height, pos.z, false) == block_id::CACTUS
                    {
                        height += 1;
                    }
                    if height < 3 {
                        let side_clear = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dz)| {
                            world.get_block(pos.x + dx, pos.y + 1, pos.z + dz, false) == block_id::AIR
                        });
                        if side_clear {
                            let gp = IVec3::new(pos.x, pos.y + 1, pos.z);
                            if let Some(c) = world.set_block(gp.x, gp.y, gp.z, block_id::CACTUS) {
                                mark_touched_with_borders(touched, gp, c);
                            }
                        }
                    }
                }
            }

            block_id::KELP => {
                if is_water(world.get_block(pos.x, pos.y + 1, pos.z, false))
                    && is_water_or_waterlogged(world.get_block(pos.x, pos.y + 2, pos.z, false))
                    && self.next_range(10) == 0
                {
                    let mut height = 1;
                    while height < 5
                        && world.get_block(pos.x, pos.y - height, pos.z, false) == block_id::KELP
                    {
                        height += 1;
                    }
                    if height < 5 {
                        let gp = IVec3::new(pos.x, pos.y + 1, pos.z);
                        if let Some(c) = world.set_block(gp.x, gp.y, gp.z, block_id::KELP) {
                            mark_touched_with_borders(touched, gp, c);
                        }
                    }
                }
            }

            block_id::MOSS_BLOCK => {
                if world.get_block(pos.x, pos.y + 1, pos.z, false) == block_id::AIR
                    && self.next_range(8) == 0
                {
                    let wet = (-2..=2_i32).any(|dz| {
                        (-2..=2_i32).any(|dx| is_water(world.get_block(pos.x + dx, pos.y, pos.z + dz, false)))
                    });
                    if wet {
                        let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                        let (dx, dz) = dirs[self.next_range(4) as usize];
                        let tp = IVec3::new(pos.x + dx, pos.y, pos.z + dz);
                        if world.get_block(tp.x, tp.y, tp.z, false) == block_id::COBBLESTONE {
                            if let Some(c) = world.set_block(tp.x, tp.y, tp.z, block_id::MOSS_BRICK) {
                                mark_touched_with_borders(touched, tp, c);
                            }
                        }
                    }
                }
            }

            block_id::MUD => {
                let hot = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                    .iter()
                    .any(|&(dx, dy, dz)| {
                        let b = world.get_block(pos.x + dx, pos.y + dy, pos.z + dz, false);
                        is_lava(b) || b == block_id::MAGMA
                    });
                if hot && self.next_range(4) == 0 {
                    if let Some(c) = world.set_block(pos.x, pos.y, pos.z, block_id::CLAY) {
                        mark_touched_with_borders(touched, pos, c);
                    }
                }
            }

            _ => {}
        }
    }
}

fn has_nearby_light(
    world: &World,
    blocks: &BlockRegistry,
    center: IVec3,
    radius: i32,
    min_level: u8,
) -> bool {
    for dy in -radius..=radius {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let dist = dx.abs() + dy.abs() + dz.abs();
                if dist > radius {
                    continue;
                }
                let b = world.get_block(center.x + dx, center.y + dy, center.z + dz, false);
                let lvl = blocks.get(b).light_level;
                if lvl > 0 && lvl.saturating_sub(dist as u8) >= min_level {
                    return true;
                }
            }
        }
    }
    false
}
