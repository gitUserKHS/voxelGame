use crate::world::block::{
    block_id, fluid_level, is_circuit, is_flora, is_lava, is_shaped, is_water, shape_of, Shape, is_water_or_waterlogged, tex_layer,
    BlockRegistry,
};
use crate::world::lighting::{compute_chunk_light_with_gen, ChunkLight};
use crate::world::rail::{self, Form, Rail};
use crate::world::terrain::{hash64, TerrainGenerator};
use crate::world::types::{BlockId, DVec3, IVec3, SectionCoord, SECTION_SIZE, SECTION_SIZE_I32};
use crate::world::world::ChunkNeighborhood;
use bytemuck::{Pod, Zeroable};

/// Compact 24-byte vertex shared by opaque, cutout (leaves/flora), and water submeshes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct VoxelVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// Bits:
    /// - 0..3   (3b): normal_idx (0:+X, 1:-X, 2:+Y, 3:-Y, 4:+Z, 5:-Z)
    /// - 3..5   (2b): ao (0..3)
    /// - 5..9   (4b): skylight (0..15)
    /// - 9..13  (4b): blocklight (0..15)
    /// - 13..21 (8b): block_id (0..255)
    /// - 21..30 (9b): tex_layer (0..511)
    /// - 30     (1b): sway_flag (leaves / flora)
    /// - 31     (1b): flora_top (1 = top vertex of swaying flora, 0 = root/normal)
    pub packed: u32,
}

impl VoxelVertex {
    #[inline]
    pub const fn pack(
        normal_idx: u32,
        ao: u32,
        sky: u32,
        block_light: u32,
        block_id: u32,
        tex_layer: u32,
        sway: bool,
        flora_top: bool,
    ) -> u32 {
        (normal_idx & 0x7)
            | ((ao & 0x3) << 3)
            | ((sky & 0xF) << 5)
            | ((block_light & 0xF) << 9)
            | ((block_id & 0xFF) << 13)
            | ((tex_layer & 0x1FF) << 21)
            | ((sway as u32) << 30)
            | ((flora_top as u32) << 31)
    }
}

#[derive(Clone, Default)]
pub struct SubMesh {
    pub vertices: Vec<VoxelVertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct SectionMesh {
    pub coord: SectionCoord,
    pub revision: u64,
    pub opaque: SubMesh,
    pub cutout: SubMesh,
    pub water: SubMesh,
}

impl SectionMesh {
    pub fn is_empty(&self) -> bool {
        self.opaque.indices.is_empty()
            && self.cutout.indices.is_empty()
            && self.water.indices.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CellMask {
    block_id: BlockId,
    tex_layer: u16,
    top_h_q: u8,
    ao: [u8; 4],
    sky: [u8; 4],
    blk: [u8; 4],
}

impl Default for CellMask {
    #[inline]
    fn default() -> Self {
        Self {
            block_id: block_id::AIR,
            tex_layer: 0,
            top_h_q: 16,
            ao: [3; 4],
            sky: [15; 4],
            blk: [0; 4],
        }
    }
}

#[inline]
fn same_fluid_family(a: BlockId, b: BlockId) -> bool {
    (is_water_or_waterlogged(a) && is_water_or_waterlogged(b)) || (is_lava(a) && is_lava(b))
}

#[inline]
fn fluid_top_height(nb: &ChunkNeighborhood, lx: i32, ly: i32, lz: i32, id: BlockId) -> f32 {
    if !is_water_or_waterlogged(id) && !is_lava(id) {
        return 1.0;
    }
    let above = nb.get_local(lx, ly + 1, lz);
    if same_fluid_family(id, above) {
        return 1.0;
    }
    if id == block_id::KELP {
        return 0.88;
    }
    match fluid_level(id) {
        Some(0) => 0.88,
        Some(l @ 1..=7) => (0.88 - (l as f32) * 0.105).max(0.14),
        Some(_) | None => 1.0,
    }
}

#[inline]
fn is_occluding_for_ao(blocks: &BlockRegistry, id: BlockId) -> bool {
    id != block_id::AIR && blocks.get(id).opaque
}

#[inline]
fn vertex_ao(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        0
    } else {
        3 - (side1 as u8 + side2 as u8 + corner as u8)
    }
}

#[inline]
fn face_visible(
    nb: &ChunkNeighborhood,
    blocks: &BlockRegistry,
    id: BlockId,
    neighbor: BlockId,
    dir: u32,
    lx: i32,
    ly: i32,
    lz: i32,
    n_vec: [i32; 3],
    self_top: f32,
) -> bool {
    if id == block_id::AIR {
        return false;
    }
    if neighbor == block_id::AIR {
        return true;
    }
    if same_fluid_family(id, neighbor) {
        if dir == 2 || dir == 3 {
            return false;
        }
        let nb_top = fluid_top_height(nb, lx + n_vec[0], ly + n_vec[1], lz + n_vec[2], neighbor);
        return self_top > nb_top + 0.01;
    }
    let def = blocks.get(id);
    let other = blocks.get(neighbor);
    if def.opaque {
        !other.opaque
    } else if def.liquid {
        !other.opaque
    } else {
        !other.opaque && neighbor != id
    }
}

/// Ground whose top cover hangs over its sides.
#[inline]
const fn is_turf(id: BlockId) -> bool {
    matches!(id, block_id::GRASS | block_id::SAVANNA_GRASS | block_id::SNOWY_GRASS | block_id::FOREST_FLOOR)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MeshBucket {
    Opaque,
    Cutout,
    Water,
}

#[inline]
fn bucket_for(blocks: &BlockRegistry, id: BlockId) -> MeshBucket {
    let def = blocks.get(id);
    if def.liquid || def.is_glass {
        MeshBucket::Water
    } else if def.is_leaf {
        MeshBucket::Cutout
    } else {
        MeshBucket::Opaque
    }
}

pub fn build_section_mesh(nb: &ChunkNeighborhood, blocks: &BlockRegistry) -> SectionMesh {
    build_section_mesh_with_world(nb, blocks, None)
}

/// Builds a neighbor-aware greedy mesh with smooth 4-corner voxel AO, sky/block light,
/// stepped flowing fluid heights, and decorative swaying meadow flora.
pub fn build_section_mesh_with_world(
    nb: &ChunkNeighborhood,
    blocks: &BlockRegistry,
    gen: Option<&TerrainGenerator>,
) -> SectionMesh {
    let Some(center) = nb.center_section() else {
        return SectionMesh::default();
    };
    if center.blocks.iter().all(|&id| id == block_id::AIR) {
        return SectionMesh {
            coord: center.coord,
            revision: center.revision,
            ..SectionMesh::default()
        };
    }
    let light: ChunkLight = compute_chunk_light_with_gen(nb, blocks, gen);

    let mut mesh = SectionMesh {
        coord: center.coord,
        revision: center.revision,
        opaque: SubMesh {
            vertices: Vec::with_capacity(2048),
            indices: Vec::with_capacity(3072),
        },
        cutout: SubMesh {
            vertices: Vec::with_capacity(512),
            indices: Vec::with_capacity(768),
        },
        water: SubMesh {
            vertices: Vec::with_capacity(256),
            indices: Vec::with_capacity(384),
        },
    };

    let ox = (center.coord.x * SECTION_SIZE_I32) as f32;
    let oy = (center.coord.y * SECTION_SIZE_I32) as f32;
    let oz = (center.coord.z * SECTION_SIZE_I32) as f32;

    let mut mask = vec![CellMask::default(); SECTION_SIZE * SECTION_SIZE];

    // Helper to sample AO + smooth 4-corner skylight & blocklight for a vertex corner
    // on face normal (nx,ny,nz) with tangent offsets su, sv in {-1, +1}.
    let sample_corner = |lx: i32,
                         ly: i32,
                         lz: i32,
                         n: [i32; 3],
                         u_axis: [i32; 3],
                         v_axis: [i32; 3],
                         su: i32,
                         sv: i32,
                         compute_ao: bool|
     -> (u8, u8, u8) {
        let fx = lx + n[0];
        let fy = ly + n[1];
        let fz = lz + n[2];

        let p1 = [fx + u_axis[0] * su, fy + u_axis[1] * su, fz + u_axis[2] * su];
        let p2 = [fx + v_axis[0] * sv, fy + v_axis[1] * sv, fz + v_axis[2] * sv];
        let pc = [
            fx + u_axis[0] * su + v_axis[0] * sv,
            fy + u_axis[1] * su + v_axis[1] * sv,
            fz + u_axis[2] * su + v_axis[2] * sv,
        ];

        let o_s1 = is_occluding_for_ao(blocks, nb.get_local(p1[0], p1[1], p1[2]));
        let o_s2 = is_occluding_for_ao(blocks, nb.get_local(p2[0], p2[1], p2[2]));
        let o_c = is_occluding_for_ao(blocks, nb.get_local(pc[0], pc[1], pc[2]));
        let ao = if compute_ao {
            vertex_ao(o_s1, o_s2, o_c)
        } else {
            3
        };

        let (f_sky, f_blk) = light.sample_local(fx, fy, fz);
        let mut sky_sum = f_sky as u32;
        let mut blk_sum = f_blk as u32;
        let mut cnt = 1u32;

        if !o_s1 {
            let (s, b) = light.sample_local(p1[0], p1[1], p1[2]);
            sky_sum += s as u32;
            blk_sum += b as u32;
            cnt += 1;
        }
        if !o_s2 {
            let (s, b) = light.sample_local(p2[0], p2[1], p2[2]);
            sky_sum += s as u32;
            blk_sum += b as u32;
            cnt += 1;
        }
        // Prevent diagonal light leaks through two adjacent opaque corner blocks
        if !(o_s1 && o_s2) && !o_c {
            let (s, b) = light.sample_local(pc[0], pc[1], pc[2]);
            sky_sum += s as u32;
            blk_sum += b as u32;
            cnt += 1;
        }

        let sky_avg = ((sky_sum + cnt / 2) / cnt).min(15) as u8;
        let blk_avg = ((blk_sum + cnt / 2) / cnt).min(15) as u8;
        (ao, sky_avg, blk_avg)
    };

    // Process 6 directions: 0:+X, 1:-X, 2:+Y, 3:-Y, 4:+Z, 5:-Z
    for dir in 0..6u32 {
        let (n_vec, u_vec, v_vec) = match dir {
            0 => ([1, 0, 0], [0, 0, 1], [0, 1, 0]),  // +X: u=z, v=y
            1 => ([-1, 0, 0], [0, 0, 1], [0, 1, 0]), // -X: u=z, v=y
            2 => ([0, 1, 0], [1, 0, 0], [0, 0, 1]),  // +Y: u=x, v=z
            3 => ([0, -1, 0], [1, 0, 0], [0, 0, 1]), // -Y: u=x, v=z
            4 => ([0, 0, 1], [1, 0, 0], [0, 1, 0]),  // +Z: u=x, v=y
            _ => ([0, 0, -1], [1, 0, 0], [0, 1, 0]), // -Z: u=x, v=y
        };

        for slice in 0..SECTION_SIZE {
            mask.fill(CellMask::default());

            for v in 0..SECTION_SIZE {
                for u in 0..SECTION_SIZE {
                    let (lx, ly, lz) = match dir {
                        0 | 1 => (slice as i32, v as i32, u as i32),
                        2 | 3 => (u as i32, slice as i32, v as i32),
                        _ => (u as i32, v as i32, slice as i32),
                    };

                    let id = center.get(lx as usize, ly as usize, lz as usize);
                    if id == block_id::AIR || is_flora(id) || is_shaped(id) {
                        continue;
                    }
                    let n_id = nb.get_local(lx + n_vec[0], ly + n_vec[1], lz + n_vec[2]);
                    let top_h = fluid_top_height(nb, lx, ly, lz, id);
                    if !face_visible(nb, blocks, id, n_id, dir, lx, ly, lz, n_vec, top_h) {
                        continue;
                    }

                    let def = blocks.get(id);
                    let mut layer = def.layer_for_face(dir);
                    // Turf runs on over one-block steps, so hills read as slopes instead of dirt stairs.
                    if n_vec[1] == 0 && is_turf(id) && is_turf(nb.get_local(lx + n_vec[0], ly - 1, lz + n_vec[2]))
                        && !blocks.get(nb.get_local(lx, ly + 1, lz)).opaque
                    {
                        layer = def.top_layer;
                    }
                    let compute_ao = def.opaque;
                    let top_h_q = if is_water(id) || is_lava(id) {
                        (top_h * 16.0).round().clamp(2.0, 16.0) as u8
                    } else {
                        16
                    };

                    let c0 = sample_corner(lx, ly, lz, n_vec, u_vec, v_vec, -1, -1, compute_ao);
                    let c1 = sample_corner(lx, ly, lz, n_vec, u_vec, v_vec, 1, -1, compute_ao);
                    let c2 = sample_corner(lx, ly, lz, n_vec, u_vec, v_vec, 1, 1, compute_ao);
                    let c3 = sample_corner(lx, ly, lz, n_vec, u_vec, v_vec, -1, 1, compute_ao);

                    mask[u + v * SECTION_SIZE] = CellMask {
                        block_id: id,
                        tex_layer: layer,
                        top_h_q,
                        ao: [c0.0, c1.0, c2.0, c3.0],
                        sky: [c0.1, c1.1, c2.1, c3.1],
                        blk: [c0.2, c1.2, c2.2, c3.2],
                    };
                }
            }

            // Greedy merge over 2D mask
            for v in 0..SECTION_SIZE {
                let mut u = 0;
                while u < SECTION_SIZE {
                    let cell = mask[u + v * SECTION_SIZE];
                    if cell.block_id == block_id::AIR {
                        u += 1;
                        continue;
                    }

                    let mut w = 1;
                    while u + w < SECTION_SIZE && mask[u + w + v * SECTION_SIZE] == cell {
                        w += 1;
                    }

                    let mut h = 1;
                    'outer: while v + h < SECTION_SIZE {
                        for du in 0..w {
                            if mask[u + du + (v + h) * SECTION_SIZE] != cell {
                                break 'outer;
                            }
                        }
                        h += 1;
                    }

                    // Emit merged quad
                    let def = blocks.get(cell.block_id);
                    let sway = def.is_leaf;
                    let bucket = bucket_for(blocks, cell.block_id);
                    let target = match bucket {
                        MeshBucket::Opaque => &mut mesh.opaque,
                        MeshBucket::Cutout => &mut mesh.cutout,
                        MeshBucket::Water => &mut mesh.water,
                    };

                    let s_f = slice as f32;
                    let u_f = u as f32;
                    let v_f = v as f32;
                    let wf = w as f32;
                    let hf = h as f32;
                    let top_frac = cell.top_h_q as f32 / 16.0;
                    let hf_side = if is_water(cell.block_id) || is_lava(cell.block_id) {
                        (hf - (1.0 - top_frac)).max(0.1)
                    } else {
                        hf
                    };

                    // Corner positions matching outward CCW winding for each face direction
                    // Corners are mapped to their corresponding AO indices (c0=(u-,v-), c1=(u+,v-), c2=(u+,v+), c3=(u-,v+))
                    let (p0, p1, p2, p3, ao_idx, uv0, uv1, uv2, uv3) = match dir {
                        0 => {
                            // +X: (s+1, v, u) -> +Y (v+), +Z (u+)
                            let x = ox + s_f + 1.0;
                            let y0 = oy + v_f;
                            let y1 = y0 + hf_side;
                            let z0 = oz + u_f;
                            let z1 = z0 + wf;
                            (
                                [x, y0, z0],
                                [x, y1, z0],
                                [x, y1, z1],
                                [x, y0, z1],
                                [0usize, 3, 2, 1],
                                [0.0, hf_side],
                                [0.0, 0.0],
                                [wf, 0.0],
                                [wf, hf_side],
                            )
                        }
                        1 => {
                            // -X: (s, v, u+w) -> +Y, -Z
                            let x = ox + s_f;
                            let y0 = oy + v_f;
                            let y1 = y0 + hf_side;
                            let z0 = oz + u_f;
                            let z1 = z0 + wf;
                            (
                                [x, y0, z1],
                                [x, y1, z1],
                                [x, y1, z0],
                                [x, y0, z0],
                                [1usize, 2, 3, 0],
                                [0.0, hf_side],
                                [0.0, 0.0],
                                [wf, 0.0],
                                [wf, hf_side],
                            )
                        }
                        2 => {
                            // +Y: (u, s+top_frac, v+h) -> +X, -Z
                            let y = oy + s_f + top_frac;
                            let x0 = ox + u_f;
                            let x1 = x0 + wf;
                            let z0 = oz + v_f;
                            let z1 = z0 + hf;
                            (
                                [x0, y, z1],
                                [x1, y, z1],
                                [x1, y, z0],
                                [x0, y, z0],
                                [3usize, 2, 1, 0],
                                [0.0, hf],
                                [wf, hf],
                                [wf, 0.0],
                                [0.0, 0.0],
                            )
                        }
                        3 => {
                            // -Y: (u, s, v) -> +X, +Z
                            let y = oy + s_f;
                            let x0 = ox + u_f;
                            let x1 = x0 + wf;
                            let z0 = oz + v_f;
                            let z1 = z0 + hf;
                            (
                                [x0, y, z0],
                                [x1, y, z0],
                                [x1, y, z1],
                                [x0, y, z1],
                                [0usize, 1, 2, 3],
                                [0.0, 0.0],
                                [wf, 0.0],
                                [wf, hf],
                                [0.0, hf],
                            )
                        }
                        4 => {
                            // +Z: (u+w, v, s+1) -> +Y, -X
                            let z = oz + s_f + 1.0;
                            let x0 = ox + u_f;
                            let x1 = x0 + wf;
                            let y0 = oy + v_f;
                            let y1 = y0 + hf_side;
                            (
                                [x1, y0, z],
                                [x1, y1, z],
                                [x0, y1, z],
                                [x0, y0, z],
                                [1usize, 2, 3, 0],
                                [0.0, hf_side],
                                [0.0, 0.0],
                                [wf, 0.0],
                                [wf, hf_side],
                            )
                        }
                        _ => {
                            // -Z: (u, v, s) -> +Y, +X
                            let z = oz + s_f;
                            let x0 = ox + u_f;
                            let x1 = x0 + wf;
                            let y0 = oy + v_f;
                            let y1 = y0 + hf_side;
                            (
                                [x0, y0, z],
                                [x0, y1, z],
                                [x1, y1, z],
                                [x1, y0, z],
                                [0usize, 3, 2, 1],
                                [0.0, hf_side],
                                [0.0, 0.0],
                                [wf, 0.0],
                                [wf, hf_side],
                            )
                        }
                    };

                    let base = target.vertices.len() as u32;
                    let a0 = cell.ao[ao_idx[0]] as u32;
                    let a1 = cell.ao[ao_idx[1]] as u32;
                    let a2 = cell.ao[ao_idx[2]] as u32;
                    let a3 = cell.ao[ao_idx[3]] as u32;
                    let s0 = cell.sky[ao_idx[0]] as u32;
                    let s1 = cell.sky[ao_idx[1]] as u32;
                    let s2 = cell.sky[ao_idx[2]] as u32;
                    let s3 = cell.sky[ao_idx[3]] as u32;
                    let b0 = cell.blk[ao_idx[0]] as u32;
                    let b1 = cell.blk[ao_idx[1]] as u32;
                    let b2 = cell.blk[ao_idx[2]] as u32;
                    let b3 = cell.blk[ao_idx[3]] as u32;

                    let pack_v = |ao_val: u32, sky_val: u32, blk_val: u32| {
                        VoxelVertex::pack(
                            dir,
                            ao_val,
                            sky_val,
                            blk_val,
                            cell.block_id as u32,
                            cell.tex_layer as u32,
                            sway,
                            false,
                        )
                    };

                    target.vertices.push(VoxelVertex { pos: p0, uv: uv0, packed: pack_v(a0, s0, b0) });
                    target.vertices.push(VoxelVertex { pos: p1, uv: uv1, packed: pack_v(a1, s1, b1) });
                    target.vertices.push(VoxelVertex { pos: p2, uv: uv2, packed: pack_v(a2, s2, b2) });
                    target.vertices.push(VoxelVertex { pos: p3, uv: uv3, packed: pack_v(a3, s3, b3) });

                    // Flip diagonal smoothly based on AO + corner illumination
                    let d02 = a0 * 4 + s0 + b0 + a2 * 4 + s2 + b2;
                    let d13 = a1 * 4 + s1 + b1 + a3 * 4 + s3 + b3;
                    if d02 >= d13 {
                        target.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                    } else {
                        target.indices.extend_from_slice(&[base + 1, base + 2, base + 3, base + 1, base + 3, base]);
                    }

                    // Clear merged area
                    for dv in 0..h {
                        for du in 0..w {
                            mask[u + du + (v + dv) * SECTION_SIZE] = CellMask::default();
                        }
                    }
                    u += w;
                }
            }
        }
    }

    // Render ONLY real breakable flora voxels stored inside this section (no phantom flora)
    for z in 0..SECTION_SIZE {
        for x in 0..SECTION_SIZE {
            for y in 0..SECTION_SIZE {
                let id = center.get(x, y, z);
                if is_shaped(id) {
                    let (sky, blk) = light.sample_local(x as i32, y as i32, z as i32);
                    let origin = [ox + x as f32, oy + y as f32, oz + z as f32];
                    if let Some(rail) = Rail::from_id(id) {
                        let ways = junction_ways(nb, rail, x as i32, y as i32, z as i32);
                        emit_rail(&mut mesh.cutout, origin, rail, &ways, id, sky, blk);
                        continue;
                    }
                    for (lo, hi, layer) in shaped_boxes(nb, blocks, id, x as i32, y as i32, z as i32) {
                        emit_box(&mut mesh.cutout, origin, lo, hi, layer, id, sky, blk);
                    }
                    continue;
                }
                if !is_flora(id) {
                    continue;
                }

                let wx = center.coord.x * SECTION_SIZE_I32 + x as i32;
                let wy = center.coord.y * SECTION_SIZE_I32 + y as i32;
                let wz = center.coord.z * SECTION_SIZE_I32 + z as i32;
                let h = hash64(
                    (wx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
                        ^ (wz as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f)
                        ^ (wy as u32 as u64).wrapping_mul(0x165667b19e3779f9),
                );
                let def = blocks.get(id);
                let f_layer = def.side_layer;
                let (sky, blk) = light.sample_local(x as i32, y as i32, z as i32);

                if id == block_id::LILY_PAD {
                    let px0 = ox + x as f32 + 0.08;
                    let px1 = ox + x as f32 + 0.92;
                    let py = oy + y as f32 - 0.08;
                    let pz0 = oz + z as f32 + 0.08;
                    let pz1 = oz + z as f32 + 0.92;
                    let pack = VoxelVertex::pack(2, 3, sky as u32, blk as u32, id as u32, f_layer as u32, false, false);
                    let base = mesh.cutout.vertices.len() as u32;
                    mesh.cutout.vertices.push(VoxelVertex { pos: [px0, py, pz1], uv: [0.0, 1.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: [px1, py, pz1], uv: [1.0, 1.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: [px1, py, pz0], uv: [1.0, 0.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: [px0, py, pz0], uv: [0.0, 0.0], packed: pack });
                    mesh.cutout.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                    continue;
                }

                if id == block_id::KELP {
                    // Emit water surface above if kelp sits at the top of a water pool
                    let above = nb.get_local(x as i32, y as i32 + 1, z as i32);
                    if !same_fluid_family(block_id::WATER, above) && !blocks.get(above).opaque {
                        let wpack = VoxelVertex::pack(2, 3, sky as u32, blk as u32, block_id::WATER as u32, block_id::WATER as u32, false, false);
                        let wy_f = oy + y as f32 + 0.88;
                        let wx0 = ox + x as f32;
                        let wx1 = wx0 + 1.0;
                        let wz0 = oz + z as f32;
                        let wz1 = wz0 + 1.0;
                        let wbase = mesh.water.vertices.len() as u32;
                        mesh.water.vertices.push(VoxelVertex { pos: [wx0, wy_f, wz1], uv: [0.0, 1.0], packed: wpack });
                        mesh.water.vertices.push(VoxelVertex { pos: [wx1, wy_f, wz1], uv: [1.0, 1.0], packed: wpack });
                        mesh.water.vertices.push(VoxelVertex { pos: [wx1, wy_f, wz0], uv: [1.0, 0.0], packed: wpack });
                        mesh.water.vertices.push(VoxelVertex { pos: [wx0, wy_f, wz0], uv: [0.0, 0.0], packed: wpack });
                        mesh.water.indices.extend_from_slice(&[wbase, wbase + 1, wbase + 2, wbase, wbase + 2, wbase + 3]);
                    }
                    let cx = ox + x as f32 + 0.5;
                    let cy = oy + y as f32;
                    let cz = oz + z as f32 + 0.5;
                    let fh = 0.94 + (((h >> 48) & 0xFF) as f32 / 255.0) * 0.14;
                    let r = 0.36_f32;
                    let bot_pack = VoxelVertex::pack(2, 2, sky as u32, blk as u32, id as u32, tex_layer::FLORA_KELP as u32, true, false);
                    let top_pack = VoxelVertex::pack(2, 3, sky as u32, blk as u32, id as u32, tex_layer::FLORA_KELP as u32, true, true);
                    for (a, b) in [([cx - r, cy, cz - r], [cx + r, cy, cz + r]), ([cx - r, cy, cz + r], [cx + r, cy, cz - r])] {
                        let base = mesh.cutout.vertices.len() as u32;
                        mesh.cutout.vertices.push(VoxelVertex { pos: a, uv: [0.0, 1.0], packed: bot_pack });
                        mesh.cutout.vertices.push(VoxelVertex { pos: b, uv: [1.0, 1.0], packed: bot_pack });
                        mesh.cutout.vertices.push(VoxelVertex { pos: [b[0], cy + fh, b[2]], uv: [1.0, 0.0], packed: top_pack });
                        mesh.cutout.vertices.push(VoxelVertex { pos: [a[0], cy + fh, a[2]], uv: [0.0, 0.0], packed: top_pack });
                        mesh.cutout.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                    }
                    continue;
                }

                let jx = ((((h >> 32) & 0xFF) as f32 / 255.0) - 0.5) * 0.22;
                let jz = ((((h >> 40) & 0xFF) as f32 / 255.0) - 0.5) * 0.22;
                let fh = match id {
                    block_id::SUNGRAIN_SEEDLING => 0.30,
                    block_id::SUNGRAIN_GREEN => 0.58,
                    block_id::SUNGRAIN_RIPE => 0.92,
                    block_id::REED => 0.98,
                    block_id::TALL_GRASS | block_id::SAVANNA_TALL_GRASS => {
                        0.72 + (((h >> 48) & 0xFF) as f32 / 255.0) * 0.22
                    }
                    block_id::PETAL_CARPET => 0.22,
                    block_id::MUSHROOM => 0.44,
                    _ => 0.68,
                };

                let cx = ox + x as f32 + 0.5 + jx;
                let cy = oy + y as f32;
                let cz = oz + z as f32 + 0.5 + jz;
                let r = 0.36_f32;
                let sway_top = id != block_id::MUSHROOM && id != block_id::PETAL_CARPET;

                if id == block_id::PETAL_CARPET {
                    let p0 = [ox + x as f32 + 0.06, cy + 0.025, oz + z as f32 + 0.94];
                    let p1 = [ox + x as f32 + 0.94, cy + 0.025, oz + z as f32 + 0.94];
                    let p2 = [ox + x as f32 + 0.94, cy + 0.025, oz + z as f32 + 0.06];
                    let p3 = [ox + x as f32 + 0.06, cy + 0.025, oz + z as f32 + 0.06];
                    let pack = VoxelVertex::pack(2, 3, sky as u32, blk as u32, id as u32, f_layer as u32, false, false);
                    let base = mesh.cutout.vertices.len() as u32;
                    mesh.cutout.vertices.push(VoxelVertex { pos: p0, uv: [0.0, 1.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: p1, uv: [1.0, 1.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: p2, uv: [1.0, 0.0], packed: pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: p3, uv: [0.0, 0.0], packed: pack });
                    mesh.cutout.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                    continue;
                }

                let bot_pack = VoxelVertex::pack(2, 2, sky as u32, blk as u32, id as u32, f_layer as u32, sway_top, false);
                let top_pack = VoxelVertex::pack(2, 3, sky as u32, blk as u32, id as u32, f_layer as u32, sway_top, sway_top);

                let quads = [
                    ([cx - r, cy, cz - r], [cx + r, cy, cz + r]),
                    ([cx - r, cy, cz + r], [cx + r, cy, cz - r]),
                ];
                for (a, b) in quads {
                    let base = mesh.cutout.vertices.len() as u32;
                    mesh.cutout.vertices.push(VoxelVertex { pos: a, uv: [0.0, 1.0], packed: bot_pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: b, uv: [1.0, 1.0], packed: bot_pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: [b[0], cy + fh, b[2]], uv: [1.0, 0.0], packed: top_pack });
                    mesh.cutout.vertices.push(VoxelVertex { pos: [a[0], cy + fh, a[2]], uv: [0.0, 0.0], packed: top_pack });
                    mesh.cutout.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }

    mesh
}


/// Boxes (min, max in block-local units, texture layer) that make up a shaped block.
/// Doors, ladders and wires look at their neighbours to pick an orientation.
pub fn shaped_boxes(
    nb: &ChunkNeighborhood,
    blocks: &BlockRegistry,
    id: BlockId,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<([f32; 3], [f32; 3], u16)> {
    let at = |dx: i32, dy: i32, dz: i32| nb.get_local(x + dx, y + dy, z + dz);
    let wall = |dx: i32, dz: i32| {
        let n = at(dx, 0, dz);
        blocks.get(n).opaque || matches!(n, block_id::DOOR_CLOSED | block_id::DOOR_OPEN)
    };
    let layer = blocks.get(id).side_layer;
    if super::block::is_bed(id) {
        // Local +X points toward the headboard. Rotate both corners around the cell center.
        let part = super::block::BedPart::from_id(id);
        let head = part.is_none_or(|b| b.head);
        let foot = part.is_none_or(|b| !b.head);
        let mut boxes = Vec::with_capacity(9);
        let mut piece = |x0: f32, x1: f32, y0, y1, z0: f32, z1: f32, tex| {
            let (a, b, c, d) = match part.map_or(0, |b| b.turns) {
                1 => (1.0-z1, 1.0-z0, x0, x1),
                2 => (1.0-x1, 1.0-x0, 1.0-z1, 1.0-z0),
                3 => (z0, z1, 1.0-x1, 1.0-x0),
                _ => (x0, x1, z0, z1),
            };
            boxes.push(([a, y0, c], [b, y1, d], tex));
        };
        let wood = block_id::OAK_PLANKS;
        let wool = tex_layer::WOOL_FIBER;
        let start = if foot { 0.035 } else { 0.0 };
        let end = if head { 0.92 } else { 1.0 };
        piece(start, end, 0.16, 0.27, 0.025, 0.975, wood);
        piece(start, end, 0.27, 0.37, 0.055, 0.945, wool);
        piece(start, if head { 0.49 } else { 1.0 }, 0.34, 0.50, 0.04, 0.96, tex_layer::BEDROLL_TOP);
        for z in [0.05, 0.82] {
            if foot { piece(0.06, 0.19, 0.0, 0.16, z, z+0.13, wood); }
            if head { piece(0.82, 0.95, 0.0, 0.16, z, z+0.13, wood); }
        }
        if head {
            piece(0.92, 0.99, 0.16, 0.61, 0.025, 0.975, wood);
            piece(0.55, 0.88, 0.37, 0.53, 0.13, 0.87, wool);
            piece(0.425, 0.50, 0.49, 0.51, 0.045, 0.955, wool);
        }
        return boxes;
    }
    match id {
        block_id::DOOR_CLOSED | block_id::DOOR_OPEN => {
            // A closed door spans the gap between its walls; an open one swings against the hinge side.
            // Both halves read the walls beside the whole door so they always face the same way.
            let is_door = |n: BlockId| matches!(n, block_id::DOOR_CLOSED | block_id::DOOR_OPEN);
            let base = if is_door(at(0, -1, 0)) { -1 } else { 0 };
            let side = |dx: i32, dz: i32| {
                (base..base + 2).any(|dy| {
                    let n = at(dx, dy, dz);
                    blocks.get(n).opaque || is_door(n)
                })
            };
            let along_x = (side(1, 0) || side(-1, 0)) || !(side(0, 1) || side(0, -1));
            let closed = id == block_id::DOOR_CLOSED;
            let b = match (along_x, closed) {
                (true, true) => ([0.0, 0.0, 0.42], [1.0, 1.0, 0.58]),
                (false, true) => ([0.42, 0.0, 0.0], [0.58, 1.0, 1.0]),
                (true, false) => ([0.0, 0.0, 0.0], [0.16, 1.0, 1.0]),
                (false, false) => ([0.0, 0.0, 0.0], [1.0, 1.0, 0.16]),
            };
            vec![(b.0, b.1, layer)]
        }
        block_id::LADDER => {
            let b = if wall(1, 0) {
                ([0.88, 0.0, 0.0], [0.94, 1.0, 1.0])
            } else if wall(-1, 0) {
                ([0.06, 0.0, 0.0], [0.12, 1.0, 1.0])
            } else if wall(0, 1) {
                ([0.0, 0.0, 0.88], [1.0, 1.0, 0.94])
            } else if wall(0, -1) {
                ([0.0, 0.0, 0.06], [1.0, 1.0, 0.12])
            } else {
                ([0.0, 0.0, 0.47], [1.0, 1.0, 0.53])
            };
            vec![(b.0, b.1, layer)]
        }
        block_id::LEVER_OFF | block_id::LEVER_ON => {
            let on = id == block_id::LEVER_ON;
            let (z0, tip) = if on { (0.56, tex_layer::WIRE_ON) } else { (0.30, tex_layer::WIRE_OFF) };
            vec![
                ([0.28, 0.0, 0.28], [0.72, 0.12, 0.72], block_id::COBBLESTONE as u16),
                ([0.45, 0.12, z0], [0.55, 0.60, z0 + 0.14], layer),
                ([0.42, 0.56, z0 - 0.01], [0.58, 0.70, z0 + 0.15], tip),
            ]
        }
        block_id::PLATE_OFF | block_id::PLATE_ON => {
            let h = if id == block_id::PLATE_ON { 0.03 } else { 0.07 };
            vec![([0.08, 0.0, 0.08], [0.92, h, 0.92], layer)]
        }
        block_id::WIRE_OFF | block_id::WIRE_ON => {
            let h = 0.05;
            let links = |dx: i32, dz: i32| {
                is_circuit(at(dx, 0, dz))
                    || matches!(at(dx, 1, dz), block_id::WIRE_OFF | block_id::WIRE_ON)
                    || matches!(at(dx, -1, dz), block_id::WIRE_OFF | block_id::WIRE_ON)
            };
            let (px, nx, pz, nz) = (links(1, 0), links(-1, 0), links(0, 1), links(0, -1));
            let mut out = vec![([0.36, 0.0, 0.36], [0.64, h, 0.64], layer)];
            let lone = !(px || nx || pz || nz);
            if px || lone { out.push(([0.64, 0.0, 0.43], [1.0, h, 0.57], layer)); }
            if nx || lone { out.push(([0.0, 0.0, 0.43], [0.36, h, 0.57], layer)); }
            if pz || lone { out.push(([0.43, 0.0, 0.64], [0.57, h, 1.0], layer)); }
            if nz || lone { out.push(([0.43, 0.0, 0.0], [0.57, h, 0.36], layer)); }
            // Climb onto the block beside it when the wire steps up.
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if matches!(at(dx, 1, dz), block_id::WIRE_OFF | block_id::WIRE_ON) {
                    let (lo, hi) = match (dx, dz) {
                        (1, 0) => ([0.94, 0.0, 0.43], [1.0, 1.0, 0.57]),
                        (-1, 0) => ([0.0, 0.0, 0.43], [0.06, 1.0, 0.57]),
                        (0, 1) => ([0.43, 0.0, 0.94], [0.57, 1.0, 1.0]),
                        _ => ([0.43, 0.0, 0.0], [0.57, 1.0, 0.06]),
                    };
                    out.push((lo, hi, layer));
                }
            }
            out
        }
        block_id::LIFT => {
            // Glass posts with a glowing rail, and a landing ring at every floor slab.
            let mut out: Vec<_> = [(0.0, 0.0), (0.93, 0.0), (0.0, 0.93), (0.93, 0.93)]
                .into_iter()
                .map(|(px, pz)| ([px, 0.0, pz], [px + 0.07, 1.0, pz + 0.07], layer))
                .collect();
            if blocks.get(at(1, 0, 0)).opaque || blocks.get(at(-1, 0, 0)).opaque {
                out.push(([0.07, 0.94, 0.0], [0.93, 1.0, 0.07], layer));
                out.push(([0.07, 0.94, 0.93], [0.93, 1.0, 1.0], layer));
            }
            out
        }
        block_id::TORCH => vec![
            ([0.44, 0.0, 0.44], [0.56, 0.52, 0.56], block_id::LOG as u16),
            ([0.41, 0.50, 0.41], [0.59, 0.70, 0.59], layer),
        ],
        block_id::FENCE => {
            let joins = |dx: i32, dz: i32| {
                let n = at(dx, 0, dz);
                n == block_id::FENCE || blocks.get(n).opaque || matches!(n, block_id::DOOR_CLOSED | block_id::DOOR_OPEN)
            };
            let mut out = vec![([0.38, 0.0, 0.38], [0.62, 1.0, 0.62], layer)];
            for y in [0.36, 0.74] {
                if joins(1, 0) { out.push(([0.62, y, 0.44], [1.0, y + 0.16, 0.56], layer)); }
                if joins(-1, 0) { out.push(([0.0, y, 0.44], [0.38, y + 0.16, 0.56], layer)); }
                if joins(0, 1) { out.push(([0.44, y, 0.62], [0.56, y + 0.16, 1.0], layer)); }
                if joins(0, -1) { out.push(([0.44, y, 0.0], [0.56, y + 0.16, 0.38], layer)); }
            }
            out
        }
        _ => match shape_of(id) {
            Some((_, Shape::LowSlab)) => vec![([0.0; 3], [1.0, 0.5, 1.0], layer)],
            Some((_, Shape::HighSlab)) => vec![([0.0, 0.5, 0.0], [1.0; 3], layer)],
            Some((_, Shape::Stairs(dir))) => {
                let back = match dir {
                    0 => ([0.5, 0.5, 0.0], [1.0, 1.0, 1.0]),
                    1 => ([0.0, 0.5, 0.0], [0.5, 1.0, 1.0]),
                    2 => ([0.0, 0.5, 0.5], [1.0, 1.0, 1.0]),
                    _ => ([0.0, 0.5, 0.0], [1.0, 1.0, 0.5]),
                };
                vec![([0.0; 3], [1.0, 0.5, 1.0], layer), (back.0, back.1, layer)]
            }
            None => vec![([0.0; 3], [1.0; 3], layer)],
        },
    }
}

/// Tracks a cart can take through a junction besides the piece's own.
fn junction_ways(nb: &ChunkNeighborhood, rail: Rail, x: i32, y: i32, z: i32) -> Vec<Form> {
    if rail.booster || matches!(rail.form, Form::Rise(_)) { return Vec::new(); }
    let arms = rail::arms(&|p: IVec3| nb.get_local(p.x, p.y, p.z), IVec3::new(x, y, z));
    if arms.into_iter().filter(|&a| a).count() < 3 { return Vec::new(); }
    (0..4u8).flat_map(|a| (a + 1..4).map(move |b| (a, b)))
        .filter(|&(a, b)| arms[usize::from(a)] && arms[usize::from(b)])
        .map(|(a, b)| rail::between(a, b)).filter(|&f| f != rail.form).collect()
}

/// Sleepers, two rails and the booster strip of one piece, along its real slope or bend.
/// `ways` are the other tracks crossing a junction; only their rails are added.
#[allow(clippy::too_many_arguments)]
fn emit_rail(sub: &mut SubMesh, o: [f32; 3], rail: Rail, ways: &[Form], id: BlockId, sky: u8, blk: u8) {
    let wood = (block_id::OAK_PLANKS, block_id::OAK_PLANKS as u16);
    let length = rail.length();
    let curved = matches!(rail.form, Form::Curve(_));
    let mut bar = |a, b, side, y, size, part| rail_bar(sub, o, rail, [a, b], side, y, size, part, sky, blk);
    let ties = match rail.form { Form::Flat(_) => 4, Form::Rise(_) => 5, Form::Curve(_) => 3 };
    for i in 0..ties {
        let s = length * (f64::from(i) + 0.5) / f64::from(ties);
        bar(s - 0.065, s + 0.065, 0.0, 0.035, [0.90, 0.07], wood);
    }
    let metal = if rail.booster { tex_layer::RAIL_GOLD } else { tex_layer::RAIL_STEEL };
    let pieces = if curved { 6 } else { 1 };
    for side in [-0.34, 0.34] {
        for i in 0..pieces {
            let s = |i: i32| length * f64::from(i) / f64::from(pieces);
            bar(s(i), s(i + 1), side, 0.085, [0.13, 0.03], (id, metal));
            bar(s(i), s(i + 1), side, 0.125, [0.075, 0.06], (id, metal));
        }
    }
    for (n, &form) in ways.iter().enumerate() {
        // A hair lower than the piece itself, so crossing tops never flicker.
        let way = Rail { form, ..rail };
        let y = 0.121 - 0.003 * n as f64;
        let pieces = if matches!(form, Form::Curve(_)) { 6 } else { 1 };
        for side in [-0.34, 0.34] {
            for i in 0..pieces {
                let s = |i: i32| way.length() * f64::from(i) / f64::from(pieces);
                rail_bar(sub, o, way, [s(i), s(i + 1)], side, y, [0.075, 0.06], (id, metal), sky, blk);
            }
        }
    }
    if rail.booster {
        let mut bar = |a, b, side, y, size, part| rail_bar(sub, o, rail, [a, b], side, y, size, part, sky, blk);
        let glow = if rail.on { (block_id::WIRE_ON, tex_layer::WIRE_ON) } else { (block_id::WIRE_OFF, tex_layer::WIRE_OFF) };
        bar(0.0, length, 0.0, 0.08, [0.12, 0.04], glow);
        for i in 0..3 {
            let s = length * (f64::from(i) + 0.5) / 3.0;
            bar(s - 0.04, s + 0.04, 0.0, 0.085, [0.42, 0.045], glow);
        }
    }
    if matches!(rail.form, Form::Rise(_)) {
        // Trestle posts carry the slope.
        for s in [length * 0.5, length * 0.88] {
            let (p, t) = rail.at(s);
            let r = DVec3::new(-t.z, 0.0, t.x).normalized();
            for side in [-0.3, 0.3] {
                let top = p + r * side;
                let half = top.y * 0.5;
                emit_beam(sub, o, DVec3::new(top.x, half, top.z), [DVec3::new(r.z, 0.0, -r.x), DVec3::new(0.0, 1.0, 0.0), r],
                    [0.05, half, 0.05], wood.1, wood.0, sky, blk);
            }
        }
    }
}

/// A bar between two distances along a piece, `side` off its middle, `y` above the bed.
#[allow(clippy::too_many_arguments)]
fn rail_bar(sub: &mut SubMesh, o: [f32; 3], rail: Rail, ends: [f64; 2], side: f64, y: f64, size: [f64; 2],
    (id, layer): (BlockId, u16), sky: u8, blk: u8)
{
    let frame = |s: f64| {
        let (p, t) = rail.at(s);
        let r = DVec3::new(-t.z, 0.0, t.x).normalized();
        (p + r * side + r.cross(t) * y, r)
    };
    let ((from, _), (to, _), (_, right)) = (frame(ends[0]), frame(ends[1]), frame((ends[0] + ends[1]) * 0.5));
    let span = to - from;
    let ahead = span.normalized();
    emit_beam(sub, o, (from + to) * 0.5, [ahead, right.cross(ahead), right], [span.length() * 0.5, size[1] * 0.5, size[0] * 0.5], layer, id, sky, blk);
}

/// Appends a box turned to the right-handed `axes`, centred at `c` from the middle of the cell
/// floor. Its underside is left out.
#[allow(clippy::too_many_arguments)]
fn emit_beam(sub: &mut SubMesh, o: [f32; 3], c: DVec3, axes: [DVec3; 3], half: [f64; 3], layer: u16, id: BlockId, sky: u8, blk: u8) {
    for (n, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (2, 1.0), (2, -1.0)] {
        let (a, b) = if sign > 0.0 { ((n + 1) % 3, (n + 2) % 3) } else { ((n + 2) % 3, (n + 1) % 3) };
        let out = axes[n] * sign;
        let (x, y, z) = (out.x.abs(), out.y.abs(), out.z.abs());
        let normal = if y >= x.max(z) { if out.y > 0.0 { 2 } else { 3 } } else if x >= z {
            if out.x > 0.0 { 0 } else { 1 }
        } else if out.z > 0.0 { 4 } else { 5 };
        let pack = VoxelVertex::pack(normal, 3, u32::from(sky), u32::from(blk), u32::from(id), u32::from(layer), false, false);
        let base = sub.vertices.len() as u32;
        for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + out * half[n] + axes[a] * (half[a] * u) + axes[b] * (half[b] * v);
            sub.vertices.push(VoxelVertex {
                pos: [o[0] + 0.5 + p.x as f32, o[1] + p.y as f32, o[2] + 0.5 + p.z as f32],
                uv: [(half[a] * (u + 1.0)) as f32, (half[b] * (v + 1.0)) as f32],
                packed: pack,
            });
        }
        sub.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Appends an axis-aligned box with all six faces (counter-clockwise from outside).
#[allow(clippy::too_many_arguments)]
fn emit_box(sub: &mut SubMesh, o: [f32; 3], lo: [f32; 3], hi: [f32; 3], layer: u16, id: BlockId, sky: u8, blk: u8) {
    let p = |a: [f32; 3]| [o[0] + a[0], o[1] + a[1], o[2] + a[2]];
    let (x0, y0, z0, x1, y1, z1) = (lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]);
    // (normal, corners bl, br, tr, tl, uv of each corner)
    let faces: [(u32, [[f32; 3]; 4], [[f32; 2]; 4]); 6] = [
        (0, [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]], [[1.0 - z1, 1.0 - y0], [1.0 - z0, 1.0 - y0], [1.0 - z0, 1.0 - y1], [1.0 - z1, 1.0 - y1]]),
        (1, [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], [[z0, 1.0 - y0], [z1, 1.0 - y0], [z1, 1.0 - y1], [z0, 1.0 - y1]]),
        (2, [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [[x0, z1], [x1, z1], [x1, z0], [x0, z0]]),
        (3, [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [[x0, z0], [x1, z0], [x1, z1], [x0, z1]]),
        (4, [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [[x0, 1.0 - y0], [x1, 1.0 - y0], [x1, 1.0 - y1], [x0, 1.0 - y1]]),
        (5, [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]], [[1.0 - x1, 1.0 - y0], [1.0 - x0, 1.0 - y0], [1.0 - x0, 1.0 - y1], [1.0 - x1, 1.0 - y1]]),
    ];
    for (normal, corners, uvs) in faces {
        let pack = VoxelVertex::pack(normal, 3, u32::from(sky), u32::from(blk), u32::from(id), u32::from(layer), false, false);
        let base = sub.vertices.len() as u32;
        for (c, uv) in corners.iter().zip(uvs) {
            sub.vertices.push(VoxelVertex { pos: p(*c), uv, packed: pack });
        }
        sub.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}
