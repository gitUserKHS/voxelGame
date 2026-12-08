use crate::world::block::{block_id, is_waterlogged, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::terrain::TerrainGenerator;
use crate::world::types::{SECTION_SIZE, SECTION_SIZE_I32, WORLD_MAX_Y};
use crate::world::world::ChunkNeighborhood;
use std::collections::VecDeque;

/// Padded 34x34x34 light grid (indices 0..=33, where 1..=32 are the center section).
pub const PAD_SIZE: usize = SECTION_SIZE + 2;
pub const PAD_VOL: usize = PAD_SIZE * PAD_SIZE * PAD_SIZE;

#[inline]
const fn pad_idx(x: usize, y: usize, z: usize) -> usize {
    x + PAD_SIZE * (z + PAD_SIZE * y)
}

pub struct ChunkLight {
    /// Packed light byte: lower 4 bits = skylight (0..15), upper 4 bits = blocklight (0..15).
    pub data: Vec<u8>,
}

impl ChunkLight {
    #[inline]
    pub fn sky(&self, px: usize, py: usize, pz: usize) -> u8 {
        self.data[pad_idx(px, py, pz)] & 0x0F
    }

    #[inline]
    pub fn block(&self, px: usize, py: usize, pz: usize) -> u8 {
        (self.data[pad_idx(px, py, pz)] >> 4) & 0x0F
    }

    /// Samples light in center-section coordinates `[-1..=32]`.
    #[inline]
    pub fn sample_local(&self, lx: i32, ly: i32, lz: i32) -> (u8, u8) {
        let px = (lx + 1).clamp(0, PAD_SIZE as i32 - 1) as usize;
        let py = (ly + 1).clamp(0, PAD_SIZE as i32 - 1) as usize;
        let pz = (lz + 1).clamp(0, PAD_SIZE as i32 - 1) as usize;
        let b = self.data[pad_idx(px, py, pz)];
        (b & 0x0F, (b >> 4) & 0x0F)
    }
}

/// Computes padded 34^3 skylight + warm emissive blocklight using column sky-penetration + BFS flood-fill.
pub fn compute_chunk_light(nb: &ChunkNeighborhood, blocks: &BlockRegistry) -> ChunkLight {
    compute_chunk_light_with_gen(nb, blocks, None)
}

pub fn compute_chunk_light_with_gen(
    nb: &ChunkNeighborhood,
    blocks: &BlockRegistry,
    gen: Option<&TerrainGenerator>,
) -> ChunkLight {
    let mut sky = vec![0u8; PAD_VOL];
    let mut blk = vec![0u8; PAD_VOL];
    let mut sky_q: VecDeque<u32> = VecDeque::with_capacity(2048);
    let mut blk_q: VecDeque<u32> = VecDeque::with_capacity(512);

    let center_wx = nb.center.x * SECTION_SIZE_I32;
    let center_wy = nb.center.y * SECTION_SIZE_I32;
    let center_wz = nb.center.z * SECTION_SIZE_I32;

    // 1. Seed skylight from top of padded volume and check up to +32 blocks above in upper neighbor
    //    so overhangs, canopies, and deep caves cast accurate sky occlusion!
    for pz in 0..PAD_SIZE {
        for px in 0..PAD_SIZE {
            let lx = px as i32 - 1;
            let lz = pz as i32 - 1;

            let mut column_sky: u8 = if let Some(g) = gen {
                match g.dimension() {
                    DimensionId::EmberDepths => 0,
                    DimensionId::AetherIsles => 15,
                    DimensionId::Overworld => {
                        let surf = g.generated_column(center_wx + lx, center_wz + lz).surface;
                        if center_wy + 63 < surf - 6 {
                            0
                        } else {
                            15
                        }
                    }
                }
            } else {
                15
            };

            if column_sky > 0 && center_wy + 32 <= WORLD_MAX_Y {
                for above_y in (33..64_i32).rev() {
                    let id = nb.get_local(lx, above_y, lz);
                    if id != block_id::AIR {
                        let def = blocks.get(id);
                        if def.opaque {
                            column_sky = 0;
                            break;
                        } else if def.liquid || def.is_leaf || is_waterlogged(id) {
                            column_sky = column_sky.saturating_sub(2);
                        }
                    }
                }
            }

            let mut cur_sky = column_sky;
            for py in (0..PAD_SIZE).rev() {
                let ly = py as i32 - 1;
                let id = nb.get_local(lx, ly, lz);
                let def = blocks.get(id);

                if def.opaque {
                    cur_sky = 0;
                } else if def.liquid || def.is_leaf || is_waterlogged(id) {
                    cur_sky = cur_sky.saturating_sub(2);
                }

                let idx = pad_idx(px, py, pz);
                sky[idx] = cur_sky;
                if cur_sky > 1 {
                    sky_q.push_back(idx as u32);
                }

                if def.light_level > 0 {
                    blk[idx] = def.light_level;
                    blk_q.push_back(idx as u32);
                }
            }

            // Also seed emissive lights from a 6-block margin outside the padded volume if any
            // (already covered at py = 0..33; checking 1 extra layer at boundaries handles neighbors)
        }
    }

    // Seed emissive blocks from 8 blocks outside center section so cave lanterns near chunk seams shine across!
    for dy in -6..=37_i32 {
        for dz in -6..=37_i32 {
            for dx in -6..=37_i32 {
                if (-1..=32).contains(&dx) && (-1..=32).contains(&dy) && (-1..=32).contains(&dz) {
                    continue;
                }
                let id = nb.get_local(dx, dy, dz);
                if id == block_id::AIR {
                    continue;
                }
                let lvl = blocks.get(id).light_level;
                if lvl > 0 {
                    let dist = (dx - dx.clamp(-1, 32)).abs()
                        + (dy - dy.clamp(-1, 32)).abs()
                        + (dz - dz.clamp(-1, 32)).abs();
                    if dist < lvl as i32 {
                        let c_lvl = lvl - dist as u8;
                        let px = (dx.clamp(-1, 32) + 1) as usize;
                        let py = (dy.clamp(-1, 32) + 1) as usize;
                        let pz = (dz.clamp(-1, 32) + 1) as usize;
                        let idx = pad_idx(px, py, pz);
                        if c_lvl > blk[idx] {
                            let target_id = nb.get_local(px as i32 - 1, py as i32 - 1, pz as i32 - 1);
                            if !blocks.get(target_id).opaque {
                                blk[idx] = c_lvl;
                                blk_q.push_back(idx as u32);
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. BFS Skylight propagation (horizontal/up attenuates by 1; downward from 15 stays 15 in air)
    let dirs: [(isize, isize, isize); 6] = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];

    while let Some(idx_u) = sky_q.pop_front() {
        let idx = idx_u as usize;
        let val = sky[idx];
        if val <= 1 {
            continue;
        }
        let py = idx / (PAD_SIZE * PAD_SIZE);
        let rem = idx % (PAD_SIZE * PAD_SIZE);
        let pz = rem / PAD_SIZE;
        let px = rem % PAD_SIZE;

        for &(dx, dy, dz) in &dirs {
            let nx = px as isize + dx;
            let ny = py as isize + dy;
            let nz = pz as isize + dz;
            if nx < 0
                || ny < 0
                || nz < 0
                || nx >= PAD_SIZE as isize
                || ny >= PAD_SIZE as isize
                || nz >= PAD_SIZE as isize
            {
                continue;
            }
            let n_idx = pad_idx(nx as usize, ny as usize, nz as usize);
            let nid = nb.get_local(nx as i32 - 1, ny as i32 - 1, nz as i32 - 1);
            let def = blocks.get(nid);
            if def.opaque {
                continue;
            }
            let atten = if dy == -1 && val == 15 && !def.liquid && !def.is_leaf && !is_waterlogged(nid) {
                0
            } else if def.liquid || def.is_leaf || is_waterlogged(nid) {
                2
            } else {
                1
            };
            let new_val = val.saturating_sub(atten);
            if new_val > sky[n_idx] {
                sky[n_idx] = new_val;
                if new_val > 1 {
                    sky_q.push_back(n_idx as u32);
                }
            }
        }
    }

    // 3. BFS Blocklight propagation
    while let Some(idx_u) = blk_q.pop_front() {
        let idx = idx_u as usize;
        let val = blk[idx];
        if val <= 1 {
            continue;
        }
        let py = idx / (PAD_SIZE * PAD_SIZE);
        let rem = idx % (PAD_SIZE * PAD_SIZE);
        let pz = rem / PAD_SIZE;
        let px = rem % PAD_SIZE;

        for &(dx, dy, dz) in &dirs {
            let nx = px as isize + dx;
            let ny = py as isize + dy;
            let nz = pz as isize + dz;
            if nx < 0
                || ny < 0
                || nz < 0
                || nx >= PAD_SIZE as isize
                || ny >= PAD_SIZE as isize
                || nz >= PAD_SIZE as isize
            {
                continue;
            }
            let n_idx = pad_idx(nx as usize, ny as usize, nz as usize);
            let nid = nb.get_local(nx as i32 - 1, ny as i32 - 1, nz as i32 - 1);
            let def = blocks.get(nid);
            if def.opaque {
                continue;
            }
            let new_val = val.saturating_sub(if def.liquid || is_waterlogged(nid) { 2 } else { 1 });
            if new_val > blk[n_idx] {
                blk[n_idx] = new_val;
                if new_val > 1 {
                    blk_q.push_back(n_idx as u32);
                }
            }
        }
    }

    let mut data = Vec::with_capacity(PAD_VOL);
    for i in 0..PAD_VOL {
        data.push((sky[i] & 0x0F) | ((blk[i] & 0x0F) << 4));
    }
    ChunkLight { data }
}
