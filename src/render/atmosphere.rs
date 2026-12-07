use crate::world::block::block_id;
use crate::world::mesher::VoxelVertex;
use crate::world::terrain::hash64;

pub struct VoxelCloudMesh {
    pub vertices: Vec<VoxelVertex>,
    pub indices: Vec<u32>,
    pub completed_drift_metres: f64,
}

#[inline]
fn unit(x: u64) -> f32 {
    ((hash64(x) >> 11) as f32) / 9007199254740992.0
}

#[inline]
fn value_noise(x: f64, z: f64, freq: f64, seed: u64) -> f32 {
    let sx = x * freq;
    let sz = z * freq;
    let x0 = sx.floor() as i64;
    let z0 = sz.floor() as i64;
    let mut fx = (sx - x0 as f64) as f32;
    let mut fz = (sz - z0 as f64) as f32;
    fx = fx * fx * (3.0 - 2.0 * fx);
    fz = fz * fz * (3.0 - 2.0 * fz);
    let h = |gx: i64, gz: i64| -> f32 {
        unit(
            seed ^ (gx as u64).wrapping_mul(0x9e3779b185ebca87)
                ^ (gz as u64).wrapping_mul(0xc2b2ae3d27d4eb4f),
        )
    };
    let a = h(x0, z0);
    let b = h(x0 + 1, z0);
    let c = h(x0, z0 + 1);
    let d = h(x0 + 1, z0 + 1);
    let l0 = a + (b - a) * fx;
    let l1 = c + (d - c) * fx;
    l0 + (l1 - l0) * fz
}

fn sample_cloud_density(lx: f64, lz: f64, seed: u64) -> f32 {
    let wx = value_noise(lx, lz, 0.0032, seed ^ 0xa511e9b3) - 0.5;
    let wz = value_noise(lx + 197.0, lz - 313.0, 0.0032, seed ^ 0x63d83595) - 0.5;
    let x = lx + wx as f64 * 46.0;
    let z = lz + wz as f64 * 46.0;
    let broad = value_noise(x, z, 0.0060, seed ^ 0x9e3779b9);
    let detail = value_noise(x - 71.0, z + 43.0, 0.0155, seed ^ 0x85ebca6b);
    let wisps = value_noise(x + 227.0, z - 109.0, 0.0310, seed ^ 0xc2b2ae35);
    (broad * 0.58 + detail * 0.31 + wisps * 0.11).clamp(0.0, 1.0)
}

/// Generates world-anchored voxel clouds at Y=194..220 for the optional Voxel Cloud style.
pub fn generate_voxel_clouds(
    center_x: f64,
    center_z: f64,
    coverage: f32,
    sky_seconds: f64,
    seed: u64,
) -> VoxelCloudMesh {
    let cell = 8.0_f64;
    let drift_speed = 0.60_f64;
    let drift = (sky_seconds * drift_speed / cell).floor() * cell;
    let radius_cells = 40_i32;
    let cx = ((center_x + drift) / cell).floor() as i32;
    let cz = (center_z / cell).floor() as i32;

    let size = (radius_cells * 2 + 1) as usize;
    let min_lx = cx - radius_cells;
    let min_lz = cz - radius_cells;
    let layers = 3_usize;
    let mut occ = vec![false; size * size * layers];
    let mut densities = vec![0.0_f32; size * size];
    let threshold = 0.80 - (0.80 - 0.52) * coverage.clamp(0.0, 1.0);

    for gz in 0..size {
        for gx in 0..size {
            let lwx = (min_lx + gx as i32) as f64 * cell;
            let lwz = (min_lz + gz as i32) as f64 * cell;
            let d = sample_cloud_density(lwx, lwz, seed);
            densities[gz * size + gx] = d;
            if d > threshold {
                let top_layer = if d > threshold + 0.14 { 2 } else if d > threshold + 0.06 { 1 } else { 0 };
                let lift = if d < threshold + 0.04 { 1 } else { 0 };
                for ly in lift..=top_layer {
                    occ[(ly * size + gz) * size + gx] = true;
                }
            }
        }
    }

    let mut vertices = Vec::with_capacity(16384);
    let mut indices = Vec::with_capacity(24576);
    let base_y = 194.0_f32;
    let cs = cell as f32;

    let dirs: [(i32, i32, i32, u32); 6] = [
        (1, 0, 0, 0),
        (-1, 0, 0, 1),
        (0, 1, 0, 2),
        (0, -1, 0, 3),
        (0, 0, 1, 4),
        (0, 0, -1, 5),
    ];

    for ly in 0..layers {
        for gz in 0..size {
            for gx in 0..size {
                if !occ[(ly * size + gz) * size + gx] {
                    continue;
                }
                let wx = ((min_lx + gx as i32) as f64 * cell - drift) as f32;
                let wy = base_y + ly as f32 * cs;
                let wz = (min_lz + gz as i32) as f32 * cs;
                let d_norm = ((densities[gz * size + gx] - threshold) / (1.0 - threshold).max(0.1)).clamp(0.0, 1.0);
                let h_norm = (ly as f32 + 0.5) / layers as f32;

                for &(dx, dy, dz, n_idx) in &dirs {
                    let nx = gx as i32 + dx;
                    let ny = ly as i32 + dy;
                    let nz = gz as i32 + dz;
                    let solid_nb = nx >= 0
                        && ny >= 0
                        && nz >= 0
                        && (nx as usize) < size
                        && (ny as usize) < layers
                        && (nz as usize) < size
                        && occ[(ny as usize * size + nz as usize) * size + nx as usize];
                    if solid_nb {
                        continue;
                    }

                    let base = vertices.len() as u32;
                    let packed = VoxelVertex::pack(n_idx, 3, 15, 0, block_id::CLOUDSTONE as u32, 32, false, false);
                    let uv = [d_norm, h_norm];
                    let corners: [[f32; 3]; 4] = match n_idx {
                        0 => [[wx + cs, wy, wz], [wx + cs, wy + cs, wz], [wx + cs, wy + cs, wz + cs], [wx + cs, wy, wz + cs]],
                        1 => [[wx, wy, wz + cs], [wx, wy + cs, wz + cs], [wx, wy + cs, wz], [wx, wy, wz]],
                        2 => [[wx, wy + cs, wz + cs], [wx + cs, wy + cs, wz + cs], [wx + cs, wy + cs, wz], [wx, wy + cs, wz]],
                        3 => [[wx, wy, wz], [wx + cs, wy, wz], [wx + cs, wy, wz + cs], [wx, wy, wz + cs]],
                        4 => [[wx + cs, wy, wz + cs], [wx + cs, wy + cs, wz + cs], [wx, wy + cs, wz + cs], [wx, wy, wz + cs]],
                        _ => [[wx, wy, wz], [wx, wy + cs, wz], [wx + cs, wy + cs, wz], [wx + cs, wy, wz]],
                    };
                    for p in corners {
                        vertices.push(VoxelVertex { pos: p, uv, packed });
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }

    VoxelCloudMesh {
        vertices,
        indices,
        completed_drift_metres: drift,
    }
}
