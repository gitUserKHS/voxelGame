use crate::world::block::{block_id, tex_layer};
use crate::world::terrain::hash64;

pub const TEX_SIZE: u32 = 64;
pub const MIP_LEVELS: u32 = 7; // 64, 32, 16, 8, 4, 2, 1
pub const CLOUD_3D_SIZE: u32 = 64;

#[inline]
fn hash_tile(x: i32, y: i32, period: i32, seed: u64) -> f32 {
    let wx = x.rem_euclid(period) as u64;
    let wy = y.rem_euclid(period) as u64;
    let h = hash64(seed ^ wx.wrapping_mul(0x9e3779b185ebca87) ^ wy.wrapping_mul(0xc2b2ae3d27d4eb4f));
    ((h >> 11) as f32) / 9007199254740992.0
}

fn tile_noise(u: f32, v: f32, period: i32, seed: u64) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let mut fx = x - x0 as f32;
    let mut fy = y - y0 as f32;
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_tile(x0, y0, period, seed);
    let b = hash_tile(x0 + 1, y0, period, seed);
    let c = hash_tile(x0, y0 + 1, period, seed);
    let d = hash_tile(x0 + 1, y0 + 1, period, seed);
    let l0 = a + (b - a) * fx;
    let l1 = c + (d - c) * fx;
    l0 + (l1 - l0) * fy
}

fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u64) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut p = base_period;
    for i in 0..octaves {
        sum += tile_noise(u, v, p, seed.wrapping_add((i as u64) * 0x10001)) * amp;
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

struct TexelSample {
    rgba: [f32; 4],
    height: f32,
    roughness: f32,
    metallic: f32,
    ao: f32,
    emissive: f32,
}

impl Default for TexelSample {
    fn default() -> Self {
        Self {
            rgba: [0.5, 0.5, 0.5, 1.0],
            height: 0.5,
            roughness: 0.8,
            metallic: 0.0,
            ao: 1.0,
            emissive: 0.0,
        }
    }
}

fn eval_layer_texel(layer: u16, px: u32, py: u32) -> TexelSample {
    let u = (px as f32 + 0.5) / TEX_SIZE as f32;
    let v = (py as f32 + 0.5) / TEX_SIZE as f32;
    let s = (layer as u64).wrapping_mul(0x9e3779b97f4a7c15).wrapping_add(17);

    let n1 = tile_fbm(u, v, 8, 3, s ^ 11);
    let n2 = tile_fbm(u, v, 16, 2, s ^ 29);
    let fine = hash_tile(px as i32, py as i32, TEX_SIZE as i32, s ^ 47);

    let mut out = TexelSample::default();

    match layer {
        block_id::AIR => {
            out.rgba = [0.0, 0.0, 0.0, 0.0];
        }
        block_id::STONE => {
            let strata = ((v * std::f32::consts::TAU * 2.0 + n1 * 2.4).sin() * 0.5 + 0.5) * 0.35;
            let cracks = if (n2 - 0.5).abs() < 0.045 { -0.18 } else { 0.0 };
            let h = (n1 * 0.55 + n2 * 0.3 + strata + cracks).clamp(0.0, 1.0);
            out.rgba = [
                0.44 + h * 0.16,
                0.46 + h * 0.15,
                0.48 + h * 0.14,
                1.0,
            ];
            out.height = h;
            out.roughness = 0.78 + (1.0 - h) * 0.14;
            out.ao = 0.85 + h * 0.15;
        }
        block_id::DIRT => {
            let pebble = if fine > 0.86 { 0.14 } else { 0.0 };
            let h = (n1 * 0.6 + n2 * 0.4 + pebble).clamp(0.0, 1.0);
            let c = mix3([0.36, 0.23, 0.14], [0.54, 0.37, 0.23], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.92;
            out.ao = 0.82 + h * 0.18;
        }
        tex_layer::GRASS_TOP => {
            let blades = tile_fbm(u, v, 16, 2, s ^ 101);
            let clover = if fine > 0.965 { 0.12 } else { 0.0 };
            let h = (n1 * 0.45 + blades * 0.55 + clover).clamp(0.0, 1.0);
            // Warm Ghibli meadow green (no harsh neon!)
            let c = mix3([0.28, 0.48, 0.20], [0.48, 0.66, 0.30], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.84;
            out.ao = 0.84 + h * 0.16;
        }
        tex_layer::GRASS_SIDE | block_id::GRASS => {
            // Overhanging meadow grass edge at the top ~26% with organic scalloped boundary
            let skirt = 0.22 + (n1 - 0.5) * 0.16 + (n2 - 0.5) * 0.08;
            if v < skirt {
                let g = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
                let c = mix3([0.30, 0.50, 0.22], [0.48, 0.66, 0.30], g);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.72 + g * 0.25;
                out.roughness = 0.84;
            } else {
                let d = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
                let c = mix3([0.35, 0.22, 0.14], [0.52, 0.36, 0.22], d);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.35 + d * 0.30;
                out.roughness = 0.93;
                out.ao = if v < skirt + 0.05 { 0.76 } else { 0.88 + d * 0.12 };
            }
        }
        block_id::SAND => {
            let ripple = ((u * 4.0 + v * 2.0 + n1 * 0.8) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let h = (ripple * 0.32 + n2 * 0.48 + fine * 0.20).clamp(0.0, 1.0);
            let c = mix3([0.85, 0.77, 0.58], [0.92, 0.86, 0.68], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h * 0.55;
            out.roughness = 0.86;
        }
        block_id::WATER => {
            let h = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
            out.rgba = [0.16, 0.54, 0.66, 0.82];
            out.height = h;
            out.roughness = 0.05;
        }
        block_id::SNOW => {
            let sparkle = if fine > 0.95 { 0.12 } else { 0.0 };
            let h = (n1 * 0.65 + n2 * 0.35).clamp(0.0, 1.0);
            let c = mix3([0.86, 0.91, 0.97], [0.98, 0.99, 1.00], (h + sparkle).min(1.0));
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.62 - sparkle * 1.5;
        }
        block_id::BEDROCK => {
            let h = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
            let c = mix3([0.12, 0.12, 0.14], [0.26, 0.27, 0.30], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.92;
        }
        block_id::COAL_ORE | block_id::IRON_ORE | block_id::COPPER_ORE | block_id::GOLD_ORE | block_id::DIAMOND_ORE => {
            let h_rock = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
            let rock = [0.43 + h_rock * 0.15, 0.45 + h_rock * 0.14, 0.47 + h_rock * 0.14];
            let vein_noise = tile_fbm(u + 0.13, v + 0.29, 8, 2, s ^ 999);
            let is_ore = vein_noise > 0.64 && n2 > 0.44;
            if is_ore {
                let (ore_col, r, m, em) = match layer {
                    block_id::COAL_ORE => ([0.14, 0.15, 0.17], 0.72, 0.05, 0.0),
                    block_id::IRON_ORE => ([0.78, 0.62, 0.50], 0.38, 0.65, 0.0),
                    block_id::COPPER_ORE => ([0.82, 0.45, 0.28], 0.35, 0.72, 0.0),
                    block_id::GOLD_ORE => ([0.96, 0.78, 0.24], 0.22, 0.88, 0.05),
                    _ => ([0.36, 0.90, 0.95], 0.14, 0.20, 0.35),
                };
                out.rgba = [ore_col[0], ore_col[1], ore_col[2], 1.0];
                out.height = 0.82;
                out.roughness = r;
                out.metallic = m;
                out.emissive = em;
            } else {
                out.rgba = [rock[0], rock[1], rock[2], 1.0];
                out.height = h_rock * 0.7;
                out.roughness = 0.82;
            }
        }
        block_id::LOG | block_id::PINE_LOG => {
            let bark_groove = tile_fbm(u * 2.5, v * 0.4, 8, 3, s ^ 303);
            let h = (bark_groove * 0.75 + n2 * 0.25).clamp(0.0, 1.0);
            let (dark, light) = if layer == block_id::PINE_LOG {
                ([0.22, 0.14, 0.09], [0.40, 0.27, 0.18])
            } else {
                ([0.30, 0.21, 0.12], [0.52, 0.38, 0.23])
            };
            let c = mix3(dark, light, h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.88;
            out.ao = 0.76 + h * 0.24;
        }
        tex_layer::LOG_TOP | tex_layer::PINE_LOG_TOP => {
            let dx = u - 0.5;
            let dy = v - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > 0.43 {
                let c = if layer == tex_layer::PINE_LOG_TOP { [0.25, 0.16, 0.10] } else { [0.34, 0.24, 0.14] };
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.7;
            } else {
                let ring = ((dist * 32.0 + n1 * 2.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let c = mix3([0.56, 0.42, 0.25], [0.76, 0.62, 0.40], ring);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.4 + ring * 0.3;
            }
            out.roughness = 0.84;
        }
        block_id::LEAVES | block_id::PINE_LEAVES => {
            let leaf_cluster = tile_fbm(u, v, 8, 3, s ^ 512);
            let gaps = tile_noise(u, v, 16, s ^ 777);
            let alpha = if leaf_cluster * 0.65 + gaps * 0.35 > 0.33 { 1.0 } else { 0.0 };
            let shade = (leaf_cluster * 0.7 + n2 * 0.3).clamp(0.0, 1.0);
            let c = if layer == block_id::PINE_LEAVES {
                mix3([0.13, 0.27, 0.16], [0.25, 0.44, 0.27], shade)
            } else {
                mix3([0.22, 0.44, 0.17], [0.43, 0.66, 0.28], shade)
            };
            out.rgba = [c[0], c[1], c[2], alpha];
            out.height = shade;
            out.roughness = 0.80;
            out.ao = 0.78 + shade * 0.22;
        }
        block_id::CLAY => {
            let h = (n1 * 0.7 + n2 * 0.3).clamp(0.0, 1.0);
            let c = mix3([0.50, 0.54, 0.60], [0.64, 0.68, 0.74], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.84;
        }
        block_id::GRAVEL => {
            let stone = tile_noise(u, v, 16, s ^ 211);
            let h = (stone * 0.7 + fine * 0.3).clamp(0.0, 1.0);
            let c = mix3([0.38, 0.37, 0.36], [0.64, 0.62, 0.59], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.90;
        }
        block_id::GLOW_CRYSTAL => {
            let facet = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
            let c = mix3([0.92, 0.66, 0.26], [1.0, 0.94, 0.72], facet);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = facet;
            out.roughness = 0.16;
            out.emissive = 0.65 + facet * 0.35;
        }
        block_id::DEEPSLATE => {
            let h = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
            let c = mix3([0.21, 0.23, 0.26], [0.34, 0.36, 0.40], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.86;
        }
        block_id::GRANITE => {
            let speck = if fine > 0.78 { 0.22 } else if fine < 0.18 { -0.15 } else { 0.0 };
            let h = (n1 * 0.6 + speck + 0.2).clamp(0.0, 1.0);
            let c = mix3([0.48, 0.33, 0.29], [0.72, 0.54, 0.49], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.76;
        }
        block_id::LIMESTONE => {
            let brick_line = ((v * 4.0).fract() < 0.06) || ((u * 2.0 + (v * 4.0).floor() * 0.5).fract() < 0.05);
            let h = if brick_line { 0.25 } else { 0.6 + n1 * 0.3 };
            let c = mix3([0.66, 0.62, 0.54], [0.85, 0.81, 0.72], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.76;
            out.ao = if brick_line { 0.72 } else { 0.95 };
        }
        block_id::ICE => {
            let crack = if (n2 - 0.5).abs() < 0.03 { 0.25 } else { 0.0 };
            let h = (n1 * 0.5 + crack).clamp(0.0, 1.0);
            let c = mix3([0.58, 0.78, 0.92], [0.84, 0.94, 0.99], h);
            out.rgba = [c[0], c[1], c[2], 0.82];
            out.height = h;
            out.roughness = 0.07;
        }
        block_id::MUD => {
            let h = (n1 * 0.65 + n2 * 0.35).clamp(0.0, 1.0);
            let c = mix3([0.24, 0.19, 0.15], [0.38, 0.31, 0.25], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.68 - h * 0.22;
        }
        block_id::CACTUS => {
            let rib = ((u * 8.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let c = mix3([0.20, 0.42, 0.17], [0.37, 0.60, 0.28], rib * 0.7 + n1 * 0.3);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = rib;
            out.roughness = 0.82;
        }
        tex_layer::CACTUS_TOP => {
            let c = mix3([0.24, 0.46, 0.20], [0.40, 0.63, 0.30], n1);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = n1;
            out.roughness = 0.82;
        }
        block_id::MOONSTONE => {
            let c = mix3([0.46, 0.56, 0.82], [0.76, 0.85, 0.99], n1);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = n1;
            out.roughness = 0.36;
            out.emissive = 0.38;
        }
        block_id::STAR_GLASS => {
            let star = if fine > 0.975 { 1.0 } else { 0.0 };
            let c = mix3([0.28, 0.50, 0.88], [0.72, 0.88, 1.00], (n1 + star).min(1.0));
            out.rgba = [c[0], c[1], c[2], 0.78];
            out.height = n1;
            out.roughness = 0.08;
            out.emissive = 0.45 + star * 0.55;
        }
        block_id::TIDEGLASS => {
            let c = mix3([0.16, 0.68, 0.74], [0.56, 0.90, 0.92], n1);
            out.rgba = [c[0], c[1], c[2], 0.76];
            out.height = n1;
            out.roughness = 0.06;
            out.emissive = 0.20;
        }
        block_id::SUN_TILE => {
            let border = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
            let c = if border { [0.80, 0.55, 0.22] } else { mix3([0.92, 0.66, 0.26], [1.0, 0.86, 0.52], n1) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if border { 0.75 } else { 0.45 + n1 * 0.2 };
            out.roughness = 0.32;
            out.metallic = 0.22;
            out.emissive = 0.40;
        }
        block_id::MOSS_BRICK => {
            let mortar = ((v * 4.0).fract() < 0.07) || ((u * 2.0 + (v * 4.0).floor() * 0.5).fract() < 0.06);
            let moss = n1 > 0.52;
            let c = if mortar {
                [0.24, 0.26, 0.23]
            } else if moss {
                mix3([0.24, 0.40, 0.20], [0.36, 0.54, 0.27], n2)
            } else {
                mix3([0.44, 0.45, 0.42], [0.58, 0.58, 0.54], n2)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if mortar { 0.2 } else { 0.6 + n2 * 0.3 };
            out.roughness = 0.86;
        }
        block_id::RUNE_WOOD => {
            let rune = (u - 0.5).abs() < 0.09 && (v - 0.5).abs() < 0.26;
            let c = if rune {
                [0.92, 0.76, 0.42]
            } else {
                mix3([0.34, 0.23, 0.16], [0.50, 0.36, 0.24], n1)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if rune { 0.8 } else { n1 * 0.6 };
            out.roughness = if rune { 0.30 } else { 0.78 };
            out.emissive = if rune { 0.55 } else { 0.0 };
        }
        block_id::CLOUDSTONE => {
            let c = mix3([0.82, 0.85, 0.90], [0.95, 0.97, 0.99], n1);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = n1;
            out.roughness = 0.58;
        }
        block_id::PRISM_TILE => {
            let irid = ((u + v) * 2.0 + n1).sin() * 0.5 + 0.5;
            let c = mix3([0.52, 0.44, 0.88], [0.84, 0.62, 0.96], irid);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = 0.5 + irid * 0.3;
            out.roughness = 0.22;
            out.metallic = 0.25;
            out.emissive = 0.35;
        }
        block_id::AMBER_LANTERN => {
            let frame = u < 0.14 || u > 0.86 || v < 0.14 || v > 0.86;
            if frame {
                let c = mix3([0.28, 0.18, 0.11], [0.42, 0.28, 0.16], n1);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.85;
                out.roughness = 0.75;
            } else {
                let glow = (1.0 - ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 1.8).clamp(0.2, 1.0);
                let c = mix3([0.96, 0.55, 0.14], [1.0, 0.92, 0.62], glow);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.4;
                out.roughness = 0.18;
                out.emissive = 0.85 + glow * 0.15;
            }
        }
        tex_layer::AMBER_LANTERN_TOP => {
            let c = mix3([0.30, 0.20, 0.12], [0.46, 0.31, 0.18], n1);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = 0.6 + n1 * 0.3;
            out.roughness = 0.74;
        }
        block_id::BLOOMING_VINE => {
            let vine = (u - 0.5 + (v * 6.0).sin() * 0.12).abs() < 0.12 || n1 > 0.58;
            let blossom = fine > 0.91 && vine;
            out.rgba = if blossom {
                [0.95, 0.58, 0.74, 1.0]
            } else if vine {
                [0.24, 0.52, 0.24, 1.0]
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };
            out.emissive = if blossom { 0.45 } else { 0.0 };
        }
        block_id::SILVERLEAF => {
            let alpha = if n1 * 0.7 + n2 * 0.3 > 0.34 { 1.0 } else { 0.0 };
            let c = mix3([0.52, 0.72, 0.74], [0.80, 0.92, 0.94], n1);
            out.rgba = [c[0], c[1], c[2], alpha];
            out.roughness = 0.50;
            out.emissive = 0.20;
        }
        block_id::DREAM_SAND => {
            let c = mix3([0.82, 0.68, 0.80], [0.94, 0.84, 0.92], n1);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = n1;
            out.roughness = 0.70;
            out.emissive = 0.18;
        }
        // Swaying meadow flora cutout sprites (44..49)
        tex_layer::FLORA_TALL_GRASS | tex_layer::FLORA_FOREST_FERN | tex_layer::FLORA_REED => {
            let blade_count = if layer == tex_layer::FLORA_REED { 4.0 } else { 7.0 };
            let bx = (u * blade_count).fract() - 0.5;
            let sway_bend = (1.0 - v) * ((hash_tile((u * blade_count) as i32, 0, 16, s) - 0.5) * 0.35);
            let width = if layer == tex_layer::FLORA_FOREST_FERN { 0.34 } else { 0.22 } * v.powf(0.45);
            let top_cutoff = 0.12 + hash_tile((u * blade_count) as i32, 3, 16, s) * 0.28;
            let inside = v > top_cutoff && (bx + sway_bend).abs() < width;
            let tip = (1.0 - v).clamp(0.0, 1.0);
            let c = if layer == tex_layer::FLORA_REED {
                mix3([0.24, 0.40, 0.18], [0.58, 0.52, 0.28], tip)
            } else if layer == tex_layer::FLORA_FOREST_FERN {
                mix3([0.16, 0.38, 0.15], [0.36, 0.60, 0.24], tip)
            } else {
                mix3([0.22, 0.44, 0.17], [0.50, 0.70, 0.28], tip)
            };
            out.rgba = [c[0], c[1], c[2], if inside { 1.0 } else { 0.0 }];
            out.roughness = 0.78;
        }
        tex_layer::FLORA_WILDFLOWER_GOLD | tex_layer::FLORA_WILDFLOWER_BLUE | tex_layer::FLORA_WILDFLOWER_CORAL => {
            let stem = (u - 0.5).abs() < 0.05 && v > 0.32;
            let leaf_l = (u - 0.35).abs() < 0.10 && (v - 0.65).abs() < 0.07;
            let leaf_r = (u - 0.65).abs() < 0.10 && (v - 0.72).abs() < 0.07;
            let dist_head = ((u - 0.5).powi(2) + (v - 0.26).powi(2)).sqrt();
            let center = dist_head < 0.07;
            let petal = dist_head < 0.17 && !center;
            let flower_col = match layer {
                tex_layer::FLORA_WILDFLOWER_GOLD => [0.98, 0.84, 0.24],
                tex_layer::FLORA_WILDFLOWER_BLUE => [0.46, 0.72, 0.98],
                _ => [0.98, 0.50, 0.54],
            };
            if center {
                out.rgba = [0.96, 0.68, 0.14, 1.0];
            } else if petal {
                out.rgba = [flower_col[0], flower_col[1], flower_col[2], 1.0];
            } else if stem || leaf_l || leaf_r {
                out.rgba = [0.26, 0.52, 0.20, 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.74;
        }
        // Earth biome & architectural blocks (38..59)
        block_id::BIRCH_LOG => {
            let dash_band = tile_noise(u * 0.5, v * 3.0, 8, s ^ 411);
            let dark_mark = dash_band > 0.74 && tile_noise(u, v * 4.0, 16, s ^ 419) > 0.54;
            let h = if dark_mark { 0.25 } else { 0.65 + n1 * 0.3 };
            let c = if dark_mark {
                [0.24, 0.22, 0.21]
            } else {
                mix3([0.82, 0.80, 0.75], [0.94, 0.92, 0.88], n1 * 0.6 + n2 * 0.4)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = if dark_mark { 0.92 } else { 0.82 };
        }
        tex_layer::BIRCH_LOG_TOP | tex_layer::CHERRY_LOG_TOP | tex_layer::ACACIA_LOG_TOP | tex_layer::PALM_LOG_TOP => {
            let dx = u - 0.5;
            let dy = v - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > 0.43 {
                let bark = match layer {
                    tex_layer::BIRCH_LOG_TOP => [0.85, 0.83, 0.78],
                    tex_layer::CHERRY_LOG_TOP => [0.36, 0.20, 0.22],
                    tex_layer::ACACIA_LOG_TOP => [0.46, 0.43, 0.39],
                    _ => [0.48, 0.36, 0.24],
                };
                out.rgba = [bark[0], bark[1], bark[2], 1.0];
                out.height = 0.72;
            } else {
                let ring = ((dist * 30.0 + n1 * 2.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let (inner_a, inner_b) = match layer {
                    tex_layer::BIRCH_LOG_TOP => ([0.72, 0.60, 0.42], [0.88, 0.78, 0.58]),
                    tex_layer::CHERRY_LOG_TOP => ([0.68, 0.38, 0.36], [0.86, 0.58, 0.52]),
                    tex_layer::ACACIA_LOG_TOP => ([0.62, 0.32, 0.18], [0.78, 0.46, 0.28]),
                    _ => ([0.62, 0.48, 0.30], [0.78, 0.64, 0.42]),
                };
                let c = mix3(inner_a, inner_b, ring);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.42 + ring * 0.28;
            }
            out.roughness = 0.82;
        }
        block_id::CHERRY_LOG => {
            let band = ((v * 6.0 + n1 * 0.5) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let h = (n1 * 0.5 + band * 0.35 + n2 * 0.15).clamp(0.0, 1.0);
            let c = mix3([0.28, 0.16, 0.18], [0.44, 0.26, 0.28], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.82;
        }
        block_id::ACACIA_LOG => {
            let ridge = tile_fbm(u * 2.6, v * 0.45, 8, 3, s ^ 513);
            let h = (ridge * 0.72 + n2 * 0.28).clamp(0.0, 1.0);
            let c = mix3([0.36, 0.33, 0.30], [0.56, 0.52, 0.47], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.88;
        }
        block_id::PALM_LOG => {
            let ring_diag = ((v * 5.0 + (u - 0.5).abs() * 1.4 + n1 * 0.4) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let h = (ring_diag * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
            let c = mix3([0.40, 0.29, 0.19], [0.60, 0.46, 0.31], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.86;
        }
        block_id::BIRCH_LEAVES | block_id::CHERRY_LEAVES | block_id::AUTUMN_LEAVES_RED | block_id::AUTUMN_LEAVES_GOLD | block_id::ACACIA_LEAVES | block_id::PALM_LEAVES => {
            let cluster = tile_fbm(u, v, 8, 3, s ^ 601);
            let gaps = tile_noise(u, v, 16, s ^ 777);
            let cutoff = if layer == block_id::PALM_LEAVES { 0.36 } else { 0.32 };
            let alpha = if cluster * 0.64 + gaps * 0.36 > cutoff { 1.0 } else { 0.0 };
            let shade = (cluster * 0.68 + n2 * 0.32).clamp(0.0, 1.0);
            let c = match layer {
                block_id::BIRCH_LEAVES => mix3([0.34, 0.56, 0.20], [0.58, 0.78, 0.32], shade),
                block_id::CHERRY_LEAVES => {
                    if fine > 0.88 {
                        [0.99, 0.93, 0.96]
                    } else {
                        mix3([0.88, 0.52, 0.68], [0.99, 0.78, 0.87], shade)
                    }
                }
                block_id::AUTUMN_LEAVES_RED => mix3([0.62, 0.16, 0.12], [0.92, 0.34, 0.18], shade),
                block_id::AUTUMN_LEAVES_GOLD => mix3([0.78, 0.48, 0.10], [0.98, 0.78, 0.22], shade),
                block_id::ACACIA_LEAVES => mix3([0.34, 0.45, 0.18], [0.55, 0.65, 0.29], shade),
                _ => mix3([0.17, 0.46, 0.20], [0.34, 0.68, 0.31], shade),
            };
            out.rgba = [c[0], c[1], c[2], alpha];
            out.height = shade;
            out.roughness = 0.78;
            out.ao = 0.78 + shade * 0.22;
        }
        block_id::TERRACOTTA_RED | block_id::TERRACOTTA_OCHRE | block_id::TERRACOTTA_CREAM => {
            let strata = ((v * 3.0 + n1 * 0.4) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let h = (strata * 0.45 + n1 * 0.35 + n2 * 0.20).clamp(0.0, 1.0);
            let c = match layer {
                block_id::TERRACOTTA_RED => mix3([0.56, 0.24, 0.17], [0.76, 0.38, 0.26], h),
                block_id::TERRACOTTA_OCHRE => mix3([0.68, 0.42, 0.22], [0.86, 0.58, 0.33], h),
                _ => mix3([0.80, 0.68, 0.56], [0.93, 0.84, 0.72], h),
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h * 0.65;
            out.roughness = 0.83;
        }
        block_id::SANDSTONE | tex_layer::SANDSTONE_TOP => {
            if layer == tex_layer::SANDSTONE_TOP {
                let h = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
                let c = mix3([0.78, 0.69, 0.48], [0.90, 0.82, 0.60], h);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = h * 0.55;
            } else {
                let band = ((v * 4.0 + n1 * 0.25) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                let h = (band * 0.55 + n2 * 0.45).clamp(0.0, 1.0);
                let c = mix3([0.72, 0.61, 0.42], [0.89, 0.79, 0.57], h);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = h * 0.7;
            }
            out.roughness = 0.84;
        }
        block_id::BASALT | tex_layer::BASALT_TOP => {
            if layer == tex_layer::BASALT_TOP {
                let hex = ((u * 2.0 - 1.0).abs().max((v * 2.0 - 1.0).abs()) + n1 * 0.2).clamp(0.0, 1.0);
                let crack = if hex > 0.82 { 0.18 } else { 0.55 + n2 * 0.35 };
                let c = mix3([0.16, 0.17, 0.20], [0.32, 0.34, 0.38], crack);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = crack;
            } else {
                let fluting = ((u * 6.0 + n1 * 0.35) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                let h = (fluting * 0.55 + n2 * 0.45).clamp(0.0, 1.0);
                let c = mix3([0.16, 0.17, 0.20], [0.31, 0.33, 0.37], h);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = h;
            }
            out.roughness = 0.84;
        }
        tex_layer::SAVANNA_GRASS_TOP => {
            let h = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
            let c = mix3([0.56, 0.54, 0.22], [0.76, 0.69, 0.32], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.88;
        }
        tex_layer::SAVANNA_GRASS_SIDE | block_id::SAVANNA_GRASS => {
            let skirt = 0.22 + (n1 - 0.5) * 0.14;
            if v < skirt {
                let g = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
                let c = mix3([0.58, 0.54, 0.23], [0.76, 0.68, 0.31], g);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.72 + g * 0.2;
            } else {
                let d = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
                let c = mix3([0.36, 0.24, 0.15], [0.54, 0.37, 0.23], d);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.35 + d * 0.28;
            }
            out.roughness = 0.90;
        }
        block_id::CORAL_WARM | block_id::CORAL_TEAL => {
            let pore = tile_noise(u, v, 16, s ^ 823);
            let h = (n1 * 0.5 + pore * 0.5).clamp(0.0, 1.0);
            let c = if layer == block_id::CORAL_WARM {
                mix3([0.74, 0.30, 0.36], [0.96, 0.58, 0.58], h)
            } else {
                mix3([0.14, 0.58, 0.56], [0.38, 0.86, 0.80], h)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.70;
            out.emissive = if h > 0.72 { 0.18 } else { 0.0 };
        }
        block_id::MOSS_BLOCK => {
            let h = (n1 * 0.55 + n2 * 0.45).clamp(0.0, 1.0);
            let c = mix3([0.22, 0.38, 0.16], [0.42, 0.60, 0.26], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.92;
        }
        block_id::OAK_PLANKS => {
            let row = (v * 4.0).floor();
            let seam_v = (v * 4.0).fract() < 0.06;
            let seam_u = (u * 2.0 + row * 0.5).fract() < 0.04;
            let grain = tile_noise(u * 0.35, v * 4.0, 8, s ^ 901);
            if seam_v || seam_u {
                out.rgba = [0.38, 0.26, 0.14, 1.0];
                out.height = 0.22;
                out.ao = 0.68;
            } else {
                let tone = ((row as f32 * 0.19).sin() * 0.5 + 0.5) * 0.22 + grain * 0.78;
                let c = mix3([0.56, 0.40, 0.23], [0.76, 0.58, 0.36], tone);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.58 + tone * 0.25;
            }
            out.roughness = 0.78;
        }
        block_id::COBBLESTONE => {
            let row = (v * 3.0).floor();
            let cell_u = (u * 3.0 + row * 0.37).fract() - 0.5;
            let cell_v = (v * 3.0).fract() - 0.5;
            let mortar = cell_u.abs().max(cell_v.abs()) > 0.42;
            let h = if mortar { 0.22 } else { 0.55 + n1 * 0.35 };
            let c = if mortar {
                [0.28, 0.29, 0.31]
            } else {
                mix3([0.38, 0.40, 0.42], [0.62, 0.64, 0.66], n1 * 0.6 + n2 * 0.4)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.86;
            out.ao = if mortar { 0.70 } else { 0.94 };
        }
        block_id::CLEAR_GLASS => {
            let rim = u < 0.06 || u > 0.94 || v < 0.06 || v > 0.94;
            let glint = ((u + v - 0.52).abs() < 0.045 && u > 0.14 && u < 0.44)
                || ((u + v - 1.38).abs() < 0.035 && u > 0.55 && u < 0.84);
            if rim {
                out.rgba = [0.76, 0.89, 0.96, 0.75];
            } else if glint {
                out.rgba = [0.95, 0.98, 1.00, 0.42];
            } else {
                out.rgba = [0.80, 0.92, 0.98, 0.14];
            }
            out.roughness = 0.04;
        }
        // Extended biome flora (80..85)
        tex_layer::FLORA_SAVANNA_GRASS => {
            let bx = (u * 6.0).fract() - 0.5;
            let bend = (1.0 - v) * ((hash_tile((u * 6.0) as i32, 1, 16, s) - 0.5) * 0.40);
            let width = 0.22 * v.powf(0.45);
            let top_cutoff = 0.10 + hash_tile((u * 6.0) as i32, 4, 16, s) * 0.28;
            let inside = v > top_cutoff && (bx + bend).abs() < width;
            let c = mix3([0.48, 0.44, 0.17], [0.82, 0.72, 0.31], 1.0 - v);
            out.rgba = [c[0], c[1], c[2], if inside { 1.0 } else { 0.0 }];
            out.roughness = 0.82;
        }
        tex_layer::FLORA_DRY_SHRUB => {
            let stem = (u - 0.5).abs() < 0.04 && v > 0.42;
            let b1 = ((u - 0.5 + (0.65 - v) * 0.55).abs() < 0.035) && v > 0.25 && v < 0.72;
            let b2 = ((u - 0.5 - (0.60 - v) * 0.55).abs() < 0.035) && v > 0.28 && v < 0.68;
            let twig = fine > 0.72 && (u - 0.5).abs() < 0.26 && v > 0.22 && v < 0.55;
            if stem || b1 || b2 || twig {
                let c = mix3([0.42, 0.31, 0.20], [0.58, 0.46, 0.30], 1.0 - v);
                out.rgba = [c[0], c[1], c[2], 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.88;
        }
        tex_layer::FLORA_MUSHROOM => {
            let stalk = (u - 0.5).abs() < 0.08 && v > 0.52 && v < 0.96;
            let cap = ((u - 0.5).powi(2) * 0.9 + (v - 0.50).powi(2) * 2.2) < 0.055 && v <= 0.56;
            let spot = cap && ((u - 0.41).powi(2) + (v - 0.43).powi(2) < 0.0022 || (u - 0.58).powi(2) + (v - 0.45).powi(2) < 0.0018);
            if spot {
                out.rgba = [0.96, 0.92, 0.84, 1.0];
            } else if cap {
                out.rgba = [0.76, 0.22, 0.17, 1.0];
            } else if stalk {
                out.rgba = [0.88, 0.82, 0.72, 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.72;
        }
        tex_layer::FLORA_LILY_PAD => {
            let dx = u - 0.5;
            let dy = v - 0.5;
            let r = (dx * dx + dy * dy).sqrt();
            let notch = dx > 0.04 && dy.abs() < dx * 0.42;
            let flower = ((dx + 0.14).powi(2) + (dy + 0.12).powi(2)).sqrt() < 0.09;
            if flower {
                out.rgba = [0.98, 0.72, 0.84, 1.0];
            } else if r < 0.42 && !notch {
                let c = mix3([0.18, 0.46, 0.20], [0.34, 0.64, 0.28], 1.0 - r * 1.4);
                out.rgba = [c[0], c[1], c[2], 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.68;
        }
        tex_layer::FLORA_KELP => {
            let wave = (v * 8.0).sin() * 0.11;
            let b1 = (u - 0.38 - wave).abs() < 0.095 && v > 0.08;
            let b2 = (u - 0.64 + wave).abs() < 0.085 && v > 0.16;
            if b1 || b2 {
                let c = mix3([0.11, 0.36, 0.24], [0.24, 0.58, 0.34], 1.0 - v);
                out.rgba = [c[0], c[1], c[2], 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.60;
        }
        tex_layer::FLORA_PETAL_CARPET => {
            let p1 = ((u - 0.28).powi(2) + (v - 0.78).powi(2)) < 0.008;
            let p2 = ((u - 0.64).powi(2) + (v - 0.84).powi(2)) < 0.007;
            let p3 = ((u - 0.48).powi(2) + (v - 0.66).powi(2)) < 0.006;
            let p4 = ((u - 0.76).powi(2) + (v - 0.69).powi(2)) < 0.006;
            if p1 || p2 {
                out.rgba = [0.96, 0.68, 0.79, 1.0];
            } else if p3 || p4 {
                out.rgba = [0.96, 0.78, 0.38, 1.0];
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
            out.roughness = 0.76;
        }
        // Dimension & portal layers (86..89)
        tex_layer::MAGMA => {
            let crack_n = tile_fbm(u, v, 8, 3, s ^ 1101);
            let vein = (crack_n - 0.48).abs();
            if vein < 0.085 {
                let glow = (1.0 - vein / 0.085).clamp(0.0, 1.0);
                let c = mix3([0.92, 0.24, 0.04], [1.0, 0.86, 0.26], glow);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.25;
                out.roughness = 0.22;
                out.emissive = 0.55 + glow * 0.45;
            } else {
                let crust = mix3([0.14, 0.11, 0.12], [0.28, 0.21, 0.19], n2);
                out.rgba = [crust[0], crust[1], crust[2], 1.0];
                out.height = 0.75 + n2 * 0.25;
                out.roughness = 0.84;
                out.emissive = 0.0;
            }
        }
        tex_layer::OBSIDIAN => {
            let streak = tile_fbm(u * 1.4, v * 0.6, 8, 3, s ^ 1201);
            let fleck = if fine > 0.96 { 0.35 } else { 0.0 };
            let h = (n1 * 0.5 + streak * 0.5 + fleck).clamp(0.0, 1.0);
            let c = mix3([0.07, 0.05, 0.12], [0.24, 0.14, 0.36], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.20 + (1.0 - h) * 0.12;
            out.metallic = 0.08;
        }
        tex_layer::RIFT_PORTAL | tex_layer::AETHER_PORTAL => {
            let dx = u - 0.5;
            let dy = v - 0.5;
            let r = (dx * dx + dy * dy).sqrt();
            let ang = dy.atan2(dx);
            let swirl = ((r * 18.0 - ang * 3.0 + n1 * 3.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let core = (1.0 - (r * 1.8).clamp(0.0, 1.0)).powf(1.4);
            let c = if layer == tex_layer::RIFT_PORTAL {
                mix3([0.46, 0.10, 0.72], [1.0, 0.48, 0.86], (swirl * 0.65 + core * 0.35).min(1.0))
            } else {
                mix3([0.14, 0.62, 0.92], [0.76, 0.98, 1.0], (swirl * 0.65 + core * 0.35).min(1.0))
            };
            out.rgba = [c[0], c[1], c[2], 0.78];
            out.height = swirl;
            out.roughness = 0.12;
            out.emissive = 0.75 + core * 0.25;
        }
        tex_layer::LAVA => {
            let flow = tile_fbm(u * 1.2, v * 1.2, 8, 3, s ^ 1409);
            let swirl = tile_fbm(u + flow * 0.35, v - flow * 0.25, 8, 3, s ^ 1493);
            let t_crust = ((flow * 0.55 + swirl * 0.45 - 0.56) / 0.18).clamp(0.0, 1.0);
            let crust = t_crust * t_crust * (3.0 - 2.0 * t_crust);
            let hot = mix3([1.0, 0.28, 0.03], [1.0, 0.88, 0.30], (swirl * 1.2).clamp(0.0, 1.0));
            let cool = [0.22, 0.05, 0.02];
            let c = mix3(hot, cool, crust * 0.85);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = 0.35 + crust * 0.45;
            out.roughness = 0.28 + crust * 0.45;
            out.emissive = 1.0 - crust * 0.65;
        }
        _ => {
            out.rgba = [0.5, 0.5, 0.5, 1.0];
        }
    }

    out
}

pub struct ProceduralTextures {
    /// `MIP_LEVELS` levels, each `[u8; size * size * layers * 4]`
    pub albedo_mips: Vec<Vec<u8>>,
    pub normal_mips: Vec<Vec<u8>>,
    pub orm_mips: Vec<Vec<u8>>,
    /// `64 x 64 x 64 x 4` RGBA8 3D Perlin-Worley cloud noise
    pub cloud_noise_3d: Vec<u8>,
}

pub fn generate_procedural_textures() -> ProceduralTextures {
    let layers = tex_layer::TEXTURE_LAYER_COUNT as usize;
    let s = TEX_SIZE as usize;

    let mut base_albedo = vec![0u8; s * s * layers * 4];
    let mut base_normal = vec![0u8; s * s * layers * 4];
    let mut base_orm = vec![0u8; s * s * layers * 4];

    let mut heights = vec![0.5_f32; s * s];

    for layer in 0..layers {
        let mut samples = Vec::with_capacity(s * s);
        for py in 0..s {
            for px in 0..s {
                let smp = eval_layer_texel(layer as u16, px as u32, py as u32);
                heights[py * s + px] = smp.height;
                samples.push(smp);
            }
        }

        let layer_off = layer * s * s * 4;
        for py in 0..s {
            for px in 0..s {
                let idx = py * s + px;
                let smp = &samples[idx];
                let off = layer_off + idx * 4;

                base_albedo[off] = to_u8(smp.rgba[0]);
                base_albedo[off + 1] = to_u8(smp.rgba[1]);
                base_albedo[off + 2] = to_u8(smp.rgba[2]);
                base_albedo[off + 3] = to_u8(smp.rgba[3]);

                // Sobel tangent-space normal map from heightfield
                let h_l = heights[py * s + (px + s - 1) % s];
                let h_r = heights[py * s + (px + 1) % s];
                let h_u = heights[((py + s - 1) % s) * s + px];
                let h_d = heights[((py + 1) % s) * s + px];
                let strength = 2.6_f32;
                let nx = (h_l - h_r) * strength;
                let ny = (h_u - h_d) * strength;
                let nz = 1.0_f32;
                let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();

                base_normal[off] = to_u8(nx * inv_len * 0.5 + 0.5);
                base_normal[off + 1] = to_u8(ny * inv_len * 0.5 + 0.5);
                base_normal[off + 2] = to_u8(nz * inv_len * 0.5 + 0.5);
                base_normal[off + 3] = 255;

                base_orm[off] = to_u8(smp.roughness);
                base_orm[off + 1] = to_u8(smp.metallic);
                base_orm[off + 2] = to_u8(smp.ao);
                base_orm[off + 3] = to_u8(smp.emissive);
            }
        }
    }

    let mut albedo_mips = Vec::with_capacity(MIP_LEVELS as usize);
    let mut normal_mips = Vec::with_capacity(MIP_LEVELS as usize);
    let mut orm_mips = Vec::with_capacity(MIP_LEVELS as usize);

    albedo_mips.push(base_albedo);
    normal_mips.push(base_normal);
    orm_mips.push(base_orm);

    for mip in 1..MIP_LEVELS {
        let prev_size = (TEX_SIZE >> (mip - 1)) as usize;
        let cur_size = (TEX_SIZE >> mip) as usize;
        let pa = &albedo_mips[(mip - 1) as usize];
        let pn = &normal_mips[(mip - 1) as usize];
        let po = &orm_mips[(mip - 1) as usize];

        let mut ca = vec![0u8; cur_size * cur_size * layers * 4];
        let mut cn = vec![0u8; cur_size * cur_size * layers * 4];
        let mut co = vec![0u8; cur_size * cur_size * layers * 4];

        for layer in 0..layers {
            let p_off = layer * prev_size * prev_size * 4;
            let c_off = layer * cur_size * cur_size * 4;
            for y in 0..cur_size {
                for x in 0..cur_size {
                    let mut rgb = [0.0_f32; 3];
                    let mut a_sum = 0.0_f32;
                    let mut w_sum = 0.0_f32;
                    let mut n_acc = [0.0_f32; 3];
                    let mut o_acc = [0.0_f32; 4];

                    for dy in 0..2 {
                        for dx in 0..2 {
                            let idx = p_off + ((y * 2 + dy) * prev_size + (x * 2 + dx)) * 4;
                            let alpha = pa[idx + 3] as f32 / 255.0;
                            let w = alpha.max(0.05);
                            rgb[0] += (pa[idx] as f32 / 255.0) * w;
                            rgb[1] += (pa[idx + 1] as f32 / 255.0) * w;
                            rgb[2] += (pa[idx + 2] as f32 / 255.0) * w;
                            a_sum += alpha;
                            w_sum += w;

                            n_acc[0] += (pn[idx] as f32 / 255.0) * 2.0 - 1.0;
                            n_acc[1] += (pn[idx + 1] as f32 / 255.0) * 2.0 - 1.0;
                            n_acc[2] += (pn[idx + 2] as f32 / 255.0) * 2.0 - 1.0;

                            o_acc[0] += po[idx] as f32 / 255.0;
                            o_acc[1] += po[idx + 1] as f32 / 255.0;
                            o_acc[2] += po[idx + 2] as f32 / 255.0;
                            o_acc[3] += po[idx + 3] as f32 / 255.0;
                        }
                    }

                    let dst = c_off + (y * cur_size + x) * 4;
                    ca[dst] = to_u8(rgb[0] / w_sum);
                    ca[dst + 1] = to_u8(rgb[1] / w_sum);
                    ca[dst + 2] = to_u8(rgb[2] / w_sum);
                    // Preserve cutout coverage across mips
                    let avg_a = a_sum * 0.25;
                    ca[dst + 3] = to_u8((avg_a * 1.18).min(1.0));

                    let n_len = (n_acc[0] * n_acc[0] + n_acc[1] * n_acc[1] + n_acc[2] * n_acc[2])
                        .sqrt()
                        .max(1e-5);
                    cn[dst] = to_u8((n_acc[0] / n_len) * 0.5 + 0.5);
                    cn[dst + 1] = to_u8((n_acc[1] / n_len) * 0.5 + 0.5);
                    cn[dst + 2] = to_u8((n_acc[2] / n_len) * 0.5 + 0.5);
                    cn[dst + 3] = 255;

                    co[dst] = to_u8(o_acc[0] * 0.25);
                    co[dst + 1] = to_u8(o_acc[1] * 0.25);
                    co[dst + 2] = to_u8(o_acc[2] * 0.25);
                    co[dst + 3] = to_u8(o_acc[3] * 0.25);
                }
            }
        }

        albedo_mips.push(ca);
        normal_mips.push(cn);
        orm_mips.push(co);
    }

    let cloud_noise_3d = generate_3d_cloud_noise();

    ProceduralTextures {
        albedo_mips,
        normal_mips,
        orm_mips,
        cloud_noise_3d,
    }
}

fn worley_3d(u: f32, v: f32, w: f32, period: i32, seed: u64) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let z = w * period as f32;
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let mut min_d2 = 99.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = (xi + dx).rem_euclid(period) as u64;
                let cy = (yi + dy).rem_euclid(period) as u64;
                let cz = (zi + dz).rem_euclid(period) as u64;
                let h = hash64(
                    seed ^ cx.wrapping_mul(0x9e3779b185ebca87)
                        ^ cy.wrapping_mul(0xc2b2ae3d27d4eb4f)
                        ^ cz.wrapping_mul(0x165667b19e3779f9),
                );
                let px = (xi + dx) as f32 + ((h & 0xFFFF) as f32 / 65535.0);
                let py = (yi + dy) as f32 + (((h >> 16) & 0xFFFF) as f32 / 65535.0);
                let pz = (zi + dz) as f32 + (((h >> 32) & 0xFFFF) as f32 / 65535.0);
                let ddx = px - x;
                let ddy = py - y;
                let ddz = pz - z;
                min_d2 = min_d2.min(ddx * ddx + ddy * ddy + ddz * ddz);
            }
        }
    }
    1.0 - min_d2.sqrt().clamp(0.0, 1.0)
}

fn value_noise_3d(u: f32, v: f32, w: f32, period: i32, seed: u64) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let z = w * period as f32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let z0 = z.floor() as i32;
    let mut fx = x - x0 as f32;
    let mut fy = y - y0 as f32;
    let mut fz = z - z0 as f32;
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    fz = fz * fz * (3.0 - 2.0 * fz);
    let s = |dx: i32, dy: i32, dz: i32| -> f32 {
        let cx = (x0 + dx).rem_euclid(period) as u64;
        let cy = (y0 + dy).rem_euclid(period) as u64;
        let cz = (z0 + dz).rem_euclid(period) as u64;
        let h = hash64(
            seed ^ cx.wrapping_mul(0x9e3779b185ebca87)
                ^ cy.wrapping_mul(0xc2b2ae3d27d4eb4f)
                ^ cz.wrapping_mul(0x165667b19e3779f9),
        );
        ((h >> 11) as f32) / 9007199254740992.0
    };
    let z0_val = {
        let y0v = s(0, 0, 0) + (s(1, 0, 0) - s(0, 0, 0)) * fx;
        let y1v = s(0, 1, 0) + (s(1, 1, 0) - s(0, 1, 0)) * fx;
        y0v + (y1v - y0v) * fy
    };
    let z1_val = {
        let y0v = s(0, 0, 1) + (s(1, 0, 1) - s(0, 0, 1)) * fx;
        let y1v = s(0, 1, 1) + (s(1, 1, 1) - s(0, 1, 1)) * fx;
        y0v + (y1v - y0v) * fy
    };
    z0_val + (z1_val - z0_val) * fz
}

fn generate_3d_cloud_noise() -> Vec<u8> {
    let n = CLOUD_3D_SIZE as usize;
    let mut data = vec![0u8; n * n * n * 4];
    for z in 0..n {
        let w = (z as f32 + 0.5) / n as f32;
        for y in 0..n {
            let v = (y as f32 + 0.5) / n as f32;
            for x in 0..n {
                let u = (x as f32 + 0.5) / n as f32;
                let perlin = value_noise_3d(u, v, w, 4, 101) * 0.62
                    + value_noise_3d(u, v, w, 8, 202) * 0.28
                    + value_noise_3d(u, v, w, 16, 303) * 0.10;
                let w1 = worley_3d(u, v, w, 4, 404);
                let w2 = worley_3d(u, v, w, 8, 505);
                let w3 = worley_3d(u, v, w, 16, 606);
                let pw = (perlin * 0.62 + w1 * 0.38).clamp(0.0, 1.0);

                let idx = ((z * n + y) * n + x) * 4;
                data[idx] = to_u8(pw);
                data[idx + 1] = to_u8(w1);
                data[idx + 2] = to_u8(w2);
                data[idx + 3] = to_u8(w3);
            }
        }
    }
    data
}
