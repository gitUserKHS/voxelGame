use crate::world::block::{block_id, tex_layer, PAINTS};
use crate::world::terrain::hash64;

pub const TEX_SIZE: u32 = 128;
pub const MIP_LEVELS: u32 = 8; // 128 down to 1
pub const CLOUD_3D_SIZE: u32 = 64;

#[inline]
pub(super) fn hash_tile(x: i32, y: i32, period: i32, seed: u64) -> f32 {
    let wx = x.rem_euclid(period) as u64;
    let wy = y.rem_euclid(period) as u64;
    let h = hash64(seed ^ wx.wrapping_mul(0x9e3779b185ebca87) ^ wy.wrapping_mul(0xc2b2ae3d27d4eb4f));
    ((h >> 11) as f32) / 9007199254740992.0
}

/// Value noise that wraps after `pu` cells across and `pv` cells down the tile.
pub(super) fn noise2(u: f32, v: f32, pu: i32, pv: i32, seed: u64) -> f32 {
    let (x, y) = (u * pu as f32, v * pv as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i32, dy: i32| {
        let wx = (x0 as i32 + dx).rem_euclid(pu) as u64;
        let wy = (y0 as i32 + dy).rem_euclid(pv) as u64;
        let h = hash64(seed ^ wx.wrapping_mul(0x9e3779b185ebca87) ^ wy.wrapping_mul(0xc2b2ae3d27d4eb4f));
        ((h >> 11) as f32) / 9007199254740992.0
    };
    let l0 = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let l1 = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    l0 + (l1 - l0) * fy
}

/// Layered `noise2`; stretched patterns stay seamless because each axis keeps a whole period.
pub(super) fn fbm2(u: f32, v: f32, pu: i32, pv: i32, octaves: u32, seed: u64) -> f32 {
    let (mut sum, mut amp, mut norm) = (0.0f32, 0.5f32, 0.0f32);
    for i in 0..octaves {
        sum += noise2(u, v, pu << i, pv << i, seed.wrapping_add(u64::from(i) * 0x10001)) * amp;
        norm += amp;
        amp *= 0.5;
    }
    sum / norm
}

fn tile_noise(u: f32, v: f32, period: i32, seed: u64) -> f32 {
    noise2(u, v, period, period, seed)
}

fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u64) -> f32 {
    fbm2(u, v, base_period, base_period, octaves, seed)
}

#[inline]
pub(super) fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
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

pub(super) struct TexelSample {
    pub rgba: [f32; 4],
    pub height: f32,
    pub roughness: f32,
    pub metallic: f32,
    pub ao: f32,
    pub emissive: f32,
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
    if let Some(sample) = super::nature::texel(layer, u, v) {
        return sample;
    }
    let s = (layer as u64).wrapping_mul(0x9e3779b97f4a7c15).wrapping_add(17);

    let n1 = tile_fbm(u, v, 8, 3, s ^ 11);
    let n2 = tile_fbm(u, v, 16, 2, s ^ 29);
    let fine = hash_tile(px as i32, py as i32, TEX_SIZE as i32, s ^ 47);

    let mut out = TexelSample::default();

    match layer {
        block_id::AIR => {
            out.rgba = [0.0, 0.0, 0.0, 0.0];
        }
        block_id::WATER => {
            let h = (n1 * 0.6 + n2 * 0.4).clamp(0.0, 1.0);
            out.rgba = [0.16, 0.54, 0.66, 0.82];
            out.height = h;
            out.roughness = 0.05;
        }
        block_id::GLOW_CRYSTAL => {
            let facet = (n1 * 0.5 + n2 * 0.5).clamp(0.0, 1.0);
            let c = mix3([0.92, 0.66, 0.26], [1.0, 0.94, 0.72], facet);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = facet;
            out.roughness = 0.16;
            out.emissive = 0.65 + facet * 0.35;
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
        // Swaying meadow flora cutout sprites (44..49)
        // Earth biome & architectural blocks (38..59)
        block_id::CLEAR_GLASS => {
            let rim = u < 0.06 || u > 0.94 || v < 0.06 || v > 0.94;
            let glint = ((u + v - 0.52).abs() < 0.045 && u > 0.14 && u < 0.44)
                || ((u + v - 1.38).abs() < 0.035 && u > 0.55 && u < 0.84);
            if rim {
                out.rgba = [0.86, 0.84, 0.78, 0.80];
            } else if glint {
                out.rgba = [0.95, 0.98, 1.00, 0.42];
            } else {
                out.rgba = [0.80, 0.92, 0.98, 0.14];
            }
            out.roughness = 0.04;
        }
        // Extended biome flora (80..85)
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
            if vein < 0.055 {
                let glow = (1.0 - vein / 0.055).clamp(0.0, 1.0);
                let c = mix3([0.78, 0.12, 0.015], [1.0, 0.50, 0.08], glow);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = 0.25;
                out.roughness = 0.22;
                out.emissive = 0.30 + glow * 0.50;
            } else {
                let crust = mix3([0.14, 0.11, 0.12], [0.28, 0.21, 0.19], n2);
                out.rgba = [crust[0], crust[1], crust[2], 1.0];
                out.height = 0.75 + n2 * 0.25;
                out.roughness = 0.84;
                out.emissive = 0.0;
            }
        }
        tex_layer::OBSIDIAN => {
            let streak = fbm2(u, v, 11, 5, 3, s ^ 1201);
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
            let flow = tile_fbm(u, v, 5, 4, s ^ 1409);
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
        tex_layer::WORKBENCH_TOP => {
            // Thick plank top with a carved grid inlay and a few tool notches.
            let rim = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
            let grid = ((u * 4.0).fract() < 0.05 || (v * 4.0).fract() < 0.05) && !rim;
            let grain = noise2(u, v, 32, 3, s ^ 977);
            let notch = (u - 0.72).abs() < 0.12 && (v - 0.24).abs() < 0.035;
            let c = if rim {
                mix3([0.36, 0.23, 0.12], [0.46, 0.31, 0.17], n1)
            } else if grid || notch {
                [0.30, 0.19, 0.10]
            } else {
                mix3([0.62, 0.45, 0.26], [0.80, 0.62, 0.38], grain * 0.7 + n2 * 0.3)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if grid || notch { 0.25 } else if rim { 0.72 } else { 0.55 + grain * 0.2 };
            out.roughness = 0.80;
            out.ao = if grid || notch { 0.72 } else { 1.0 };
        }
        tex_layer::WORKBENCH_SIDE => {
            // Plank frame with hanging saw and hammer silhouettes.
            let top_band = v < 0.20;
            let legs = (u < 0.14 || u > 0.86) && !top_band;
            let grain = noise2(u, v, 3, 32, s ^ 983);
            let saw = (v - 0.42).abs() < 0.06 && u > 0.22 && u < 0.52;
            let saw_teeth = (v - 0.49).abs() < 0.025 && u > 0.22 && u < 0.52 && (u * 40.0).fract() < 0.5;
            let hammer_handle = (u - 0.68).abs() < 0.025 && v > 0.36 && v < 0.72;
            let hammer_head = (v - 0.36).abs() < 0.045 && (u - 0.68).abs() < 0.08;
            let (c, h) = if saw || saw_teeth || hammer_head {
                (mix3([0.52, 0.56, 0.58], [0.78, 0.80, 0.82], n1), 0.75)
            } else if hammer_handle {
                ([0.42, 0.26, 0.13], 0.70)
            } else if top_band || legs {
                (mix3([0.48, 0.32, 0.18], [0.64, 0.46, 0.27], grain), 0.62)
            } else {
                (mix3([0.30, 0.20, 0.11], [0.40, 0.27, 0.15], grain), 0.35)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = if saw || hammer_head { 0.36 } else { 0.82 };
            out.metallic = if saw || saw_teeth || hammer_head { 0.75 } else { 0.0 };
            out.ao = if top_band || legs || saw || hammer_head || hammer_handle { 1.0 } else { 0.70 };
        }
        tex_layer::KILN_TOP => {
            let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let vent = r < 0.16;
            let row = (v * 3.0).floor();
            let mortar = ((u * 3.0 + row * 0.5).fract() < 0.06) || ((v * 3.0).fract() < 0.06);
            let (c, h) = if vent {
                (mix3([0.10, 0.06, 0.05], [0.95, 0.42, 0.10], (1.0 - r / 0.16).powf(2.0) * 0.6), 0.10)
            } else if mortar {
                ([0.30, 0.28, 0.27], 0.25)
            } else {
                (mix3([0.42, 0.38, 0.36], [0.60, 0.55, 0.51], n1 * 0.6 + n2 * 0.4), 0.60 + n1 * 0.25)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.88;
            out.emissive = if vent { (1.0 - r / 0.16).clamp(0.0, 1.0) * 0.7 } else { 0.0 };
        }
        tex_layer::KILN_SIDE => {
            // Brick masonry with an arched glowing fire mouth.
            let row = (v * 5.0).floor();
            let mortar = ((u * 3.0 + row * 0.5).fract() < 0.05) || ((v * 5.0).fract() < 0.07);
            let du = (u - 0.5) / 0.26;
            let dv = (v - 0.70) / 0.22;
            let arch = v > 0.48 && v < 0.92 && du.abs() < 1.0 && (v > 0.70 || du * du + dv * dv < 1.0);
            let flame = fbm2(u, v, 16, 12, 3, s ^ 1013);
            let (c, h, glow) = if arch {
                let depth = ((v - 0.48) / 0.44).clamp(0.0, 1.0);
                let heat = (flame * 0.8 + depth * 0.6).clamp(0.0, 1.0);
                (mix3([0.30, 0.05, 0.02], [1.0, 0.72, 0.24], heat), 0.05, 0.35 + heat * 0.65)
            } else if mortar {
                ([0.26, 0.24, 0.23], 0.22, 0.0)
            } else {
                (mix3([0.40, 0.30, 0.26], [0.58, 0.46, 0.40], n1 * 0.6 + fine * 0.4), 0.60 + n1 * 0.3, 0.0)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = if arch { 0.55 } else { 0.90 };
            out.ao = if mortar { 0.74 } else { 1.0 };
            out.emissive = glow;
        }
        tex_layer::BEDROLL_TOP => {
            // Continuous quilt. The head has a raised wool pillow in the mesh.
            let quilt = ((u * 4.0).fract() - 0.5).abs() > 0.46 || ((v * 4.0).fract() - 0.5).abs() > 0.46;
            let (c, h) = if quilt {
                ([0.46, 0.14, 0.13], 0.38)
            } else {
                (mix3([0.62, 0.18, 0.16], [0.82, 0.30, 0.24], n1 * 0.7 + n2 * 0.3), 0.62)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.95;
            out.ao = if quilt { 0.78 } else { 1.0 };
        }
        tex_layer::BEDROLL_SIDE => {
            let blanket = v < 0.42;
            let frame = !blanket && v < 0.70;
            let grain = noise2(u, v, 32, 4, s ^ 1031);
            let (c, h) = if blanket {
                (mix3([0.60, 0.17, 0.15], [0.78, 0.28, 0.22], n1), 0.60)
            } else if frame {
                (mix3([0.46, 0.30, 0.17], [0.62, 0.44, 0.26], grain), 0.55)
            } else if u < 0.12 || u > 0.88 {
                ([0.38, 0.24, 0.13], 0.50)
            } else {
                ([0.16, 0.11, 0.07], 0.15)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = if blanket { 0.95 } else { 0.80 };
            out.ao = if !blanket && !frame && u >= 0.12 && u <= 0.88 { 0.55 } else { 1.0 };
        }
        tex_layer::CHEST_TOP | tex_layer::CHEST_SIDE | tex_layer::CRATE_SIDE => {
            // Plank body with iron/gold banding; the treasure chest adds a lid seam and a lock.
            let treasure = layer != tex_layer::CRATE_SIDE;
            let grain = noise2(u, v, 32, 4, s ^ 1061);
            let plank_row = ((v * 4.0).fract() < 0.05) as u8 == 1;
            let rim = u < 0.09 || u > 0.91 || v < 0.09 || v > 0.91;
            let cross = !treasure && ((u - v).abs() < 0.06 || (u + v - 1.0).abs() < 0.06);
            let lid_seam = layer == tex_layer::CHEST_SIDE && (v - 0.38).abs() < 0.035;
            let lock = layer == tex_layer::CHEST_SIDE && (u - 0.5).abs() < 0.08 && (v - 0.42).abs() < 0.10;
            let keyhole = lock && (u - 0.5).abs() < 0.02 && (v - 0.44).abs() < 0.045;
            let band = treasure && ((u - 0.22).abs() < 0.035 || (u - 0.78).abs() < 0.035);
            let metal = if treasure { [0.86, 0.62, 0.22] } else { [0.40, 0.38, 0.36] };
            let (c, h, m) = if keyhole {
                ([0.06, 0.04, 0.03], 0.1, 0.0)
            } else if lock || band || (rim && treasure) {
                (mix3(metal, [metal[0] * 1.15, metal[1] * 1.15, metal[2] * 1.1], fine), 0.82, 0.85)
            } else if rim || cross {
                (mix3([0.36, 0.23, 0.12], [0.48, 0.32, 0.18], grain), 0.70, 0.0)
            } else if lid_seam || plank_row {
                ([0.22, 0.13, 0.07], 0.25, 0.0)
            } else {
                (mix3([0.50, 0.33, 0.18], [0.68, 0.48, 0.28], grain * 0.7 + n2 * 0.3), 0.55, 0.0)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.metallic = m;
            out.roughness = if m > 0.5 { 0.32 } else { 0.80 };
            out.ao = if lid_seam || plank_row || keyhole { 0.65 } else { 1.0 };
        }
        tex_layer::SPRING_TOP | tex_layer::SPRING_SIDE => {
            // Teal elastic membrane in a wooden frame; the side shows coiled springs.
            let frame = u < 0.1 || u > 0.9 || (layer == tex_layer::SPRING_TOP && (v < 0.1 || v > 0.9));
            let (c, h, m) = if layer == tex_layer::SPRING_TOP {
                if frame {
                    (mix3([0.40, 0.26, 0.14], [0.54, 0.36, 0.20], n1), 0.75, 0.0)
                } else {
                    let ring = ((((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 18.0).sin() * 0.5 + 0.5) * 0.25;
                    (mix3([0.16, 0.62, 0.58], [0.36, 0.86, 0.78], ring + n2 * 0.3), 0.45 + ring, 0.0)
                }
            } else if v < 0.22 {
                (mix3([0.20, 0.66, 0.60], [0.30, 0.80, 0.72], n1), 0.6, 0.0)
            } else if v > 0.82 || frame {
                (mix3([0.40, 0.26, 0.14], [0.54, 0.36, 0.20], n1), 0.7, 0.0)
            } else {
                let coil = ((v * 22.0).sin() * 0.5 + 0.5) > 0.5 && (u - 0.5).abs() < 0.28;
                if coil { ([0.72, 0.72, 0.74], 0.8, 0.9) } else { ([0.12, 0.10, 0.09], 0.2, 0.0) }
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.metallic = m;
            out.roughness = if m > 0.5 { 0.3 } else { 0.7 };
        }
        tex_layer::BARREL_TOP | tex_layer::BARREL_SIDE => {
            // Red-painted staves with iron hoops; the lid carries a warning mark.
            let (c, h, m) = if layer == tex_layer::BARREL_SIDE {
                let hoop = (v - 0.18).abs() < 0.05 || (v - 0.82).abs() < 0.05;
                let stave = (u * 6.0).fract() < 0.06;
                let mark = (v - 0.5).abs() < 0.16 && (u - 0.5).abs() < 0.16 && ((u - 0.5).abs() + (v - 0.5).abs()) < 0.17;
                if hoop {
                    (mix3([0.30, 0.30, 0.32], [0.45, 0.45, 0.48], n1), 0.8, 0.85)
                } else if mark {
                    ([0.95, 0.80, 0.22], 0.6, 0.0)
                } else if stave {
                    ([0.28, 0.08, 0.06], 0.3, 0.0)
                } else {
                    (mix3([0.58, 0.14, 0.10], [0.74, 0.22, 0.14], n2 * 0.6 + n1 * 0.4), 0.6, 0.0)
                }
            } else {
                let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
                let fuse = r < 0.06;
                if r > 0.44 {
                    ([0.32, 0.32, 0.34], 0.8, 0.85)
                } else if fuse {
                    ([0.86, 0.80, 0.70], 0.9, 0.0)
                } else {
                    (mix3([0.48, 0.32, 0.18], [0.62, 0.44, 0.26], n1), 0.55, 0.0)
                }
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.metallic = m;
            out.roughness = if m > 0.5 { 0.35 } else { 0.75 };
        }
        tex_layer::CONCRETE => {
            let seam = u < 0.03 || v < 0.03;
            let pores = if fine > 0.93 { -0.12 } else { 0.0 };
            let t = n1 * 0.5 + n2 * 0.3 + pores;
            let c = mix3([0.60, 0.60, 0.58], [0.74, 0.74, 0.71], t);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if seam { 0.25 } else { 0.55 + t * 0.2 };
            out.roughness = 0.9;
            out.ao = if seam { 0.8 } else { 1.0 };
        }
        tex_layer::ASPHALT | tex_layer::ROAD_MARKING => {
            let grit = fine * 0.5 + n2 * 0.5;
            let mut c = mix3([0.14, 0.15, 0.16], [0.24, 0.25, 0.26], grit);
            let line = layer == tex_layer::ROAD_MARKING && (u - 0.5).abs() < 0.07 && (v * 2.0).fract() < 0.62;
            if line {
                c = mix3([0.86, 0.70, 0.22], [0.96, 0.82, 0.32], n1);
            }
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if line { 0.6 } else { 0.4 + grit * 0.25 };
            out.roughness = if line { 0.6 } else { 0.94 };
        }
        tex_layer::STEEL_FRAME | tex_layer::SCAFFOLD => {
            // Riveted I-beams; scaffolding is painted safety yellow with cross bracing.
            let edge = u < 0.12 || u > 0.88 || v < 0.12 || v > 0.88;
            let diag = ((u - v).abs() < 0.07 || (u + v - 1.0).abs() < 0.07) && layer == tex_layer::SCAFFOLD;
            let rivet = edge && ((u * 8.0).fract() - 0.5).abs() < 0.12 && ((v * 8.0).fract() - 0.5).abs() < 0.12;
            let (base_a, base_b) = if layer == tex_layer::SCAFFOLD {
                ([0.76, 0.58, 0.14], [0.90, 0.72, 0.22])
            } else {
                ([0.38, 0.41, 0.45], [0.52, 0.55, 0.60])
            };
            let c = if edge || diag { mix3(base_a, base_b, n1) } else { mix3([0.20, 0.21, 0.23], [0.28, 0.29, 0.31], n2) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if rivet { 0.95 } else if edge || diag { 0.75 } else { 0.25 };
            out.metallic = if edge || diag { 0.85 } else { 0.5 };
            out.roughness = if layer == tex_layer::SCAFFOLD { 0.55 } else { 0.35 };
            out.ao = if edge || diag { 1.0 } else { 0.7 };
        }
        tex_layer::GLASS_DARK | tex_layer::GLASS_BRONZE | tex_layer::GLASS_TEAL | tex_layer::HOME_WINDOW => {
            // Tinted facade glass. The emissive channel marks panes the shader lights at night.
            let home = layer == tex_layer::HOME_WINDOW;
            let mullion = if home { u < 0.10 || u > 0.90 || v < 0.12 || v > 0.84 || (u - 0.5).abs() < 0.03 } else { u < 0.05 || v < 0.05 || (v - 0.5).abs() < 0.02 };
            let (lo, hi, bar) = match layer {
                tex_layer::GLASS_DARK => ([0.035, 0.05, 0.08], [0.12, 0.16, 0.24], [0.16, 0.17, 0.20]),
                tex_layer::GLASS_BRONZE => ([0.26, 0.14, 0.07], [0.62, 0.42, 0.25], [0.42, 0.32, 0.22]),
                tex_layer::GLASS_TEAL => ([0.06, 0.26, 0.26], [0.30, 0.66, 0.62], [0.72, 0.78, 0.78]),
                _ => ([0.18, 0.28, 0.36], [0.46, 0.60, 0.70], [0.86, 0.87, 0.86]),
            };
            let curtain = home && !mullion && v < 0.36 && hash_tile((u * 2.0) as i32, 3, 4, s) > 0.4;
            let c = if mullion { bar } else if curtain { mix3([0.72, 0.68, 0.60], [0.86, 0.82, 0.74], (u * 24.0).sin().abs()) } else { mix3(lo, hi, (1.0 - v) * 0.7 + n1 * 0.3) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if mullion { 0.8 } else { 0.35 };
            out.metallic = if mullion { if home { 0.0 } else { 0.8 } } else { 0.62 };
            out.roughness = if mullion { 0.4 } else { 0.05 };
            out.emissive = if mullion { 0.0 } else { 1.0 };
        }
        tex_layer::PANEL_WHITE | tex_layer::PANEL_DARK => {
            let seam = u < 0.025 || v < 0.025;
            let brushed = tile_noise(u, v * 0.1, 48, s) * 0.5 + n1 * 0.5;
            let c = if layer == tex_layer::PANEL_WHITE { mix3([0.80, 0.82, 0.84], [0.92, 0.93, 0.95], brushed) } else { mix3([0.11, 0.12, 0.15], [0.20, 0.21, 0.25], brushed) };
            let k = if seam { 0.6 } else { 1.0 };
            out.rgba = [c[0] * k, c[1] * k, c[2] * k, 1.0];
            out.height = if seam { 0.2 } else { 0.6 };
            out.metallic = if layer == tex_layer::PANEL_WHITE { 0.15 } else { 0.55 };
            out.roughness = 0.36;
        }
        tex_layer::NEON_CYAN | tex_layer::NEON_AMBER => {
            let tube = (v - 0.5).abs() < 0.30;
            let core = (v - 0.5).abs() < 0.14;
            let (rim, hot) = if layer == tex_layer::NEON_CYAN { ([0.16, 0.74, 0.96], [0.72, 0.97, 1.0]) } else { ([0.98, 0.60, 0.16], [1.0, 0.90, 0.62]) };
            let c = if core { hot } else if tube { rim } else { [0.07, 0.08, 0.10] };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if tube { 0.8 } else { 0.3 };
            out.roughness = 0.35;
            out.emissive = if tube { 1.0 } else { 0.0 };
        }
        tex_layer::ROAD_LINE_X | tex_layer::ROAD_LINE_Z => {
            let grit = fine * 0.5 + n2 * 0.5;
            let across = if layer == tex_layer::ROAD_LINE_Z { u } else { v };
            let line = across < 0.10;
            let c = if line { mix3([0.78, 0.78, 0.74], [0.92, 0.92, 0.88], n1) } else { mix3([0.14, 0.15, 0.16], [0.24, 0.25, 0.26], grit) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if line { 0.6 } else { 0.4 + grit * 0.25 };
            out.roughness = if line { 0.6 } else { 0.94 };
        }
        tex_layer::LIFT => {
            let pulse = (v * 4.0).fract() < 0.5;
            let c = if pulse { [0.46, 0.92, 1.0] } else { [0.20, 0.42, 0.52] };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.roughness = 0.2;
            out.emissive = if pulse { 1.0 } else { 0.25 };
        }
        tex_layer::TORCH_FLAME => {
            let c = mix3([1.0, 0.86, 0.46], [1.0, 0.46, 0.12], (v - 0.3).max(0.0) * 1.6 + n1 * 0.3);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.roughness = 0.6;
            out.emissive = 1.0;
        }
        tex_layer::ALTAR_TOP | tex_layer::ALTAR_SIDE | tex_layer::DUSK_CORE => {
            let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let a = (v - 0.5).atan2(u - 0.5);
            let glow = match layer {
                tex_layer::ALTAR_TOP => (r - 0.40).abs() < 0.025 || (r - 0.18).abs() < 0.02 || (r < 0.40 && r > 0.18 && ((a * 8.0 / std::f32::consts::TAU).fract().abs() < 0.10)),
                tex_layer::ALTAR_SIDE => (v - 0.16).abs() < 0.03 || ((u * 4.0).fract() < 0.16 && v > 0.34 && v < 0.72 && hash_tile((u * 4.0) as i32, (v * 8.0) as i32, 8, s) > 0.35),
                _ => (r + (a * 3.0 + r * 16.0).sin() * 0.05 - 0.22).abs() < 0.07 || r < 0.08,
            };
            let edge = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
            let c = if glow { mix3([0.74, 0.34, 1.0], [0.96, 0.66, 1.0], n1) } else if edge { [0.17, 0.12, 0.22] } else { mix3([0.06, 0.045, 0.09], [0.13, 0.09, 0.18], n1) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if glow { 0.2 } else if edge { 0.8 } else { 0.5 + n2 * 0.2 };
            out.roughness = 0.45;
            out.emissive = if glow { 1.0 } else { 0.0 };
        }
        l if (tex_layer::PAINT..tex_layer::PAINT + PAINTS.len() as u16).contains(&l) => {
            let rgb = PAINTS[usize::from(l - tex_layer::PAINT)].3;
            let bevel = u < 0.03 || v < 0.03;
            let k = (0.92 + n1 * 0.10 + (fine - 0.5) * 0.03) * if bevel { 0.82 } else { 1.0 };
            // Swatches are display colors; albedo layers are authored in the same space.
            out.rgba = [f32::from(rgb[0]) / 255.0 * k, f32::from(rgb[1]) / 255.0 * k, f32::from(rgb[2]) / 255.0 * k, 1.0];
            out.height = if bevel { 0.35 } else { 0.55 + n2 * 0.08 };
            out.roughness = 0.62;
        }
        tex_layer::CURTAIN_WALL | tex_layer::LIT_WINDOW => {
            // Glass panes between aluminium mullions; lit windows glow warmly from inside.
            let mullion = (u * 2.0).fract() < 0.06 || (v * 2.0).fract() < 0.06;
            let pane = ((u * 2.0).floor() + (v * 2.0).floor() * 2.0) as i32;
            let lit = layer == tex_layer::LIT_WINDOW && hash_tile(pane, 0, 4, s ^ 77) > 0.2;
            let c = if mullion {
                [0.62, 0.64, 0.67]
            } else if lit {
                mix3([0.96, 0.78, 0.46], [1.0, 0.90, 0.66], v)
            } else {
                mix3([0.16, 0.30, 0.42], [0.42, 0.62, 0.78], (1.0 - v) * 0.7 + n1 * 0.3)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if mullion { 0.8 } else { 0.35 };
            out.metallic = if mullion { 0.9 } else { 0.6 };
            out.roughness = if mullion { 0.3 } else { 0.06 };
            out.emissive = if !mullion && (lit || layer == tex_layer::CURTAIN_WALL) { 1.0 } else { 0.0 };
        }
        tex_layer::NEON_SIGN => {
            let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let tube = (r - 0.32).abs() < 0.05 || ((u - 0.5).abs() < 0.05 && (v - 0.5).abs() < 0.22)
                || ((v - 0.5).abs() < 0.05 && (u - 0.5).abs() < 0.22);
            let c = if tube { mix3([0.96, 0.30, 0.70], [1.0, 0.62, 0.86], n1) } else { mix3([0.06, 0.06, 0.09], [0.12, 0.10, 0.16], n2) };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if tube { 0.85 } else { 0.3 };
            out.roughness = 0.4;
            out.emissive = if tube { 1.0 } else { 0.0 };
        }
        tex_layer::SOLAR_PANEL => {
            let frame = u < 0.05 || u > 0.95 || v < 0.05 || v > 0.95;
            let grid = (u * 6.0).fract() < 0.05 || (v * 4.0).fract() < 0.05;
            let c = if frame {
                [0.70, 0.72, 0.75]
            } else if grid {
                [0.48, 0.52, 0.58]
            } else {
                mix3([0.06, 0.10, 0.26], [0.14, 0.22, 0.44], v * 0.6 + n1 * 0.4)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if frame { 0.85 } else { 0.45 };
            out.metallic = if frame { 0.9 } else { 0.4 };
            out.roughness = if frame || grid { 0.35 } else { 0.08 };
        }
        tex_layer::SERVER_RACK => {
            let slot = (v * 8.0).fract() < 0.12;
            let led = ((v * 8.0).fract() - 0.55).abs() < 0.08 && (u > 0.78 && u < 0.86);
            let led_on = hash_tile((v * 8.0) as i32, 3, 8, s ^ 5) > 0.35;
            let c = if led && led_on {
                if hash_tile((v * 8.0) as i32, 9, 8, s ^ 6) > 0.5 { [0.30, 1.0, 0.55] } else { [0.30, 0.70, 1.0] }
            } else if slot {
                [0.05, 0.05, 0.06]
            } else {
                mix3([0.14, 0.15, 0.18], [0.22, 0.23, 0.27], n1 * 0.6 + ((u * 30.0).sin() * 0.5 + 0.5) * 0.4)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if slot { 0.2 } else { 0.6 };
            out.metallic = 0.7;
            out.roughness = 0.4;
            out.emissive = if led && led_on { 1.0 } else { 0.0 };
        }
        tex_layer::MACHINE_SIDE => {
            let stripe = v > 0.82 && ((u + v) * 6.0).fract() < 0.5;
            let gauge = ((u - 0.32).powi(2) + (v - 0.40).powi(2)).sqrt() < 0.14;
            let pipe = (u - 0.75).abs() < 0.06 && v < 0.82;
            let c = if stripe {
                [0.10, 0.10, 0.10]
            } else if v > 0.82 {
                [0.92, 0.72, 0.12]
            } else if gauge {
                [0.92, 0.90, 0.84]
            } else if pipe {
                [0.66, 0.44, 0.28]
            } else {
                mix3([0.76, 0.58, 0.16], [0.86, 0.68, 0.24], n1)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if gauge || pipe { 0.8 } else { 0.5 };
            out.metallic = if pipe { 0.9 } else { 0.55 };
            out.roughness = 0.5;
        }
        tex_layer::BRICKS => {
            let row = (v * 4.0).floor();
            let mortar = (v * 4.0).fract() < 0.09 || ((u * 2.0 + row * 0.5).fract() < 0.05);
            let tone = hash_tile(((u * 2.0 + row * 0.5).floor()) as i32, row as i32, 8, s ^ 1093);
            let c = if mortar {
                [0.62, 0.58, 0.52]
            } else {
                mix3([0.52, 0.22, 0.15], [0.72, 0.34, 0.24], tone * 0.6 + n1 * 0.4)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if mortar { 0.20 } else { 0.62 + n2 * 0.2 };
            out.roughness = 0.88;
            out.ao = if mortar { 0.72 } else { 1.0 };
        }
        tex_layer::WOOL_FIBER => {
            let tuft = tile_fbm(u, v, 16, 3, s ^ 1049);
            let curl = ((u * 22.0 + tuft * 5.0).sin() * (v * 22.0 + n1 * 5.0).sin()) * 0.5 + 0.5;
            let h = (tuft * 0.6 + curl * 0.4).clamp(0.0, 1.0);
            let c = mix3([0.80, 0.76, 0.68], [0.97, 0.94, 0.88], h);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = h;
            out.roughness = 0.98;
            out.ao = 0.84 + h * 0.16;
        }
        tex_layer::STORAGE_TOP | tex_layer::STORAGE_SIDE | tex_layer::BOOKSHELF | tex_layer::DOOR => {
            // Shared plank base for the homestead furniture.
            let board = (u * 4.0).floor();
            let seam = (u * 4.0).fract() < 0.05;
            let grain = ((v * 18.0 + tile_noise(u, v, 4, s ^ 3) * 4.0 + board * 1.7).sin() * 0.5 + 0.5) * 0.35;
            let tone = hash_tile(board as i32, 0, 4, s ^ 91);
            let mut c = mix3([0.46, 0.30, 0.16], [0.66, 0.46, 0.26], tone * 0.5 + grain + n2 * 0.2);
            if seam {
                c = [0.26, 0.17, 0.10];
            }
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if seam { 0.2 } else { 0.55 + grain * 0.3 };
            out.roughness = 0.82;
            out.ao = if seam { 0.75 } else { 1.0 };
            let edge = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
            match layer {
                tex_layer::STORAGE_TOP | tex_layer::STORAGE_SIDE => {
                    // Iron bands and a brass latch.
                    let band = edge || (layer == tex_layer::STORAGE_SIDE && (v - 0.34).abs() < 0.04);
                    let latch = layer == tex_layer::STORAGE_SIDE && (u - 0.5).abs() < 0.07 && v > 0.30 && v < 0.48;
                    if latch {
                        out.rgba = [0.86, 0.68, 0.30, 1.0];
                        out.metallic = 0.9;
                        out.roughness = 0.3;
                        out.height = 0.95;
                    } else if band {
                        let g = 0.26 + n1 * 0.1;
                        out.rgba = [g, g, g + 0.02, 1.0];
                        out.metallic = 0.85;
                        out.roughness = 0.42;
                        out.height = 0.85;
                    }
                }
                tex_layer::BOOKSHELF => {
                    let shelf = v < 0.08 || (v - 0.5).abs() < 0.05 || v > 0.92 || u < 0.06 || u > 0.94;
                    if !shelf {
                        let book = (u * 9.0).floor() as i32 + if v > 0.5 { 17 } else { 0 };
                        let hue = hash_tile(book, 1, 64, s ^ 5);
                        let tall = hash_tile(book, 2, 64, s ^ 6);
                        let top = if v > 0.5 { 0.55 } else { 0.10 };
                        if v > top + 0.06 * tall && (u * 9.0).fract() > 0.08 {
                            let palette = [[0.52, 0.16, 0.14], [0.16, 0.30, 0.48], [0.20, 0.40, 0.22], [0.60, 0.46, 0.18], [0.34, 0.18, 0.40]];
                            let pc = palette[(hue * 5.0) as usize % 5];
                            let stripe = ((v * 16.0).fract() - 0.5).abs() < 0.06;
                            let c = if stripe { [0.84, 0.70, 0.36] } else { pc };
                            out.rgba = [c[0], c[1], c[2], 1.0];
                            out.height = 0.7;
                            out.roughness = 0.7;
                        } else {
                            out.rgba = [0.12, 0.08, 0.05, 1.0];
                            out.height = 0.1;
                            out.ao = 0.5;
                        }
                    }
                }
                _ => {
                    // Door: framed planks, two small windows and an iron handle.
                    let window = v > 0.14 && v < 0.40 && ((u > 0.18 && u < 0.44) || (u > 0.56 && u < 0.82));
                    let handle = (u - 0.80).abs() < 0.05 && (v - 0.58).abs() < 0.05;
                    if window {
                        out.rgba = [0.0, 0.0, 0.0, 0.0];
                    } else if handle {
                        out.rgba = [0.20, 0.20, 0.22, 1.0];
                        out.metallic = 0.9;
                        out.height = 1.0;
                    } else if edge || (v - 0.46).abs() < 0.04 {
                        out.rgba = [0.40, 0.25, 0.13, 1.0];
                        out.height = 0.85;
                    }
                }
            }
        }
        tex_layer::LADDER => {
            let rail = (u > 0.10 && u < 0.22) || (u > 0.78 && u < 0.90);
            let rung = (v * 4.0).fract() > 0.42 && (v * 4.0).fract() < 0.58 && u > 0.10 && u < 0.90;
            if rail || rung {
                let c = mix3([0.44, 0.29, 0.15], [0.62, 0.43, 0.24], n1);
                out.rgba = [c[0], c[1], c[2], 1.0];
                out.height = if rail { 0.8 } else { 0.6 };
                out.roughness = 0.8;
            } else {
                out.rgba = [0.0, 0.0, 0.0, 0.0];
            }
        }
        tex_layer::RAIL_STEEL | tex_layer::RAIL_GOLD => {
            // Rolled metal: fine lengthwise scratches and a little wear.
            let scratch = ((v * 41.0 + n2 * 2.0).sin() * 0.5 + 0.5) * 0.6 + fine * 0.4;
            let (dark, light) = if layer == tex_layer::RAIL_GOLD {
                ([0.66, 0.42, 0.10], [0.98, 0.76, 0.28])
            } else {
                ([0.40, 0.43, 0.47], [0.76, 0.80, 0.85])
            };
            let c = mix3(dark, light, (0.45 + scratch * 0.4 + n1 * 0.25).clamp(0.0, 1.0));
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = 0.5 + scratch * 0.1;
            out.metallic = 0.55;
            out.roughness = 0.34 + n2 * 0.14;
        }
        tex_layer::LEVER_HANDLE => {
            let c = mix3([0.30, 0.20, 0.12], [0.46, 0.32, 0.18], n1 * 0.6 + fine * 0.4);
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = 0.5;
            out.roughness = 0.7;
        }
        tex_layer::WIRE_OFF | tex_layer::WIRE_ON => {
            let on = layer == tex_layer::WIRE_ON;
            let vein = ((u * 7.0 + n1 * 3.0).sin() * (v * 7.0 + n2 * 3.0).cos()).abs() < 0.25;
            let c = match (on, vein) {
                (true, true) => [0.98, 0.82, 1.0],
                (true, false) => mix3([0.62, 0.28, 0.92], [0.82, 0.50, 1.0], n1),
                (false, true) => [0.42, 0.30, 0.52],
                (false, false) => mix3([0.20, 0.12, 0.30], [0.30, 0.20, 0.40], n1),
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if vein { 0.8 } else { 0.5 };
            out.roughness = 0.3;
            out.emissive = if on { 0.8 + if vein { 0.2 } else { 0.0 } } else { 0.0 };
        }
        tex_layer::LAMP_OFF | tex_layer::LAMP_ON => {
            let on = layer == tex_layer::LAMP_ON;
            let frame = u < 0.10 || u > 0.90 || v < 0.10 || v > 0.90 || (u - 0.5).abs() < 0.04 || (v - 0.5).abs() < 0.04;
            let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let c = if frame {
                mix3([0.18, 0.15, 0.13], [0.28, 0.24, 0.20], n1)
            } else if on {
                mix3([1.0, 0.92, 0.66], [1.0, 0.70, 0.30], r * 1.6 + n2 * 0.2)
            } else {
                mix3([0.36, 0.26, 0.16], [0.48, 0.36, 0.22], n2)
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if frame { 0.9 } else { 0.4 };
            out.metallic = if frame { 0.8 } else { 0.1 };
            out.roughness = if frame { 0.4 } else { 0.15 };
            out.emissive = if on && !frame { 1.0 } else { 0.0 };
        }
        tex_layer::CAULDRON_TOP | tex_layer::CAULDRON_SIDE => {
            let iron = mix3([0.13, 0.13, 0.15], [0.24, 0.24, 0.27], n1 * 0.7 + fine * 0.3);
            let mut c = iron;
            out.metallic = 0.8;
            out.roughness = 0.5;
            out.height = 0.6;
            if layer == tex_layer::CAULDRON_TOP {
                let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
                if r < 0.36 {
                    let bubble = tile_noise(u, v, 12, s ^ 7) > 0.68;
                    c = if bubble { [0.66, 0.96, 0.54] } else { mix3([0.14, 0.52, 0.30], [0.30, 0.74, 0.40], n2) };
                    out.metallic = 0.0;
                    out.roughness = 0.1;
                    out.height = 0.2;
                    out.emissive = if bubble { 0.9 } else { 0.35 };
                }
            } else {
                let band = (v - 0.18).abs() < 0.05 || (v - 0.82).abs() < 0.05;
                let rivet = band && ((u * 6.0).fract() - 0.5).abs() < 0.12;
                if band { c = mix3([0.30, 0.30, 0.33], [0.40, 0.40, 0.44], n1); out.height = 0.85; }
                if rivet { c = [0.52, 0.50, 0.46]; out.height = 1.0; }
            }
            out.rgba = [c[0], c[1], c[2], 1.0];
        }
        tex_layer::INSCRIBE_TOP | tex_layer::INSCRIBE_SIDE => {
            let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            let (c, glow) = if layer == tex_layer::INSCRIBE_TOP {
                let ring = (r - 0.34).abs() < 0.025 || (r - 0.22).abs() < 0.02;
                let a = (v - 0.5).atan2(u - 0.5);
                let spoke = r < 0.34 && r > 0.22 && ((a * 6.0 / std::f32::consts::PI).fract() < 0.1);
                if ring || spoke {
                    ([0.86, 0.66, 1.0], true)
                } else if r < 0.4 {
                    (mix3([0.24, 0.10, 0.34], [0.34, 0.16, 0.46], n1), false)
                } else {
                    (mix3([0.42, 0.12, 0.14], [0.56, 0.18, 0.18], n2), false)
                }
            } else {
                let rune = (v - 0.30).abs() < 0.05 && ((u * 5.0).fract() < 0.55) && hash_tile((u * 5.0) as i32, 0, 5, s) > 0.3;
                if rune { ([0.80, 0.56, 1.0], true) } else { (mix3([0.07, 0.05, 0.10], [0.15, 0.11, 0.19], n1), false) }
            };
            out.rgba = [c[0], c[1], c[2], 1.0];
            out.height = if glow { 0.85 } else { 0.45 };
            out.roughness = if glow { 0.3 } else { 0.6 };
            out.emissive = if glow { 1.0 } else { 0.0 };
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

/// Runs `job` for every index on all processor cores and returns the results in order.
fn in_parallel<T: Send>(count: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(count.max(1));
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| scope.spawn(|| {
                let mut out = Vec::new();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= count {
                        return out;
                    }
                    out.push((i, job(i)));
                }
            }))
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("texture worker")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, value)| value).collect()
}

/// One layer's albedo, normal and ORM images, from full size down to a single texel.
type LayerMips = [Vec<Vec<u8>>; 3];

fn build_layer(layer: u16) -> LayerMips {
    let s = TEX_SIZE as usize;
    let samples: Vec<TexelSample> = (0..s * s).map(|i| eval_layer_texel(layer, (i % s) as u32, (i / s) as u32)).collect();
    let mut albedo = Vec::with_capacity(s * s * 4);
    let mut normal = Vec::with_capacity(s * s * 4);
    let mut orm = Vec::with_capacity(s * s * 4);
    let height = |x: usize, y: usize| samples[(y % s) * s + x % s].height;
    // Tangent-space slope per texel, so relief looks the same at any resolution.
    let strength = 2.0 * s as f32 / 64.0;
    for (i, smp) in samples.iter().enumerate() {
        let (x, y) = (i % s, i / s);
        albedo.extend(smp.rgba.map(to_u8));
        let nx = (height(x + s - 1, y) - height(x + 1, y)) * strength;
        let ny = (height(x, y + s - 1) - height(x, y + 1)) * strength;
        let inv = 1.0 / (nx * nx + ny * ny + 1.0).sqrt();
        normal.extend([to_u8(nx * inv * 0.5 + 0.5), to_u8(ny * inv * 0.5 + 0.5), to_u8(inv * 0.5 + 0.5), 255]);
        orm.extend([smp.roughness, smp.metallic, smp.ao, smp.emissive].map(to_u8));
    }
    let cutout = samples.iter().filter(|t| t.rgba[3] < 0.02).count() * 50 > samples.len();
    let covered = |a: &[u8], gain: f32| a.chunks_exact(4).filter(|p| f32::from(p[3]) * gain >= 107.0).count() as f32 / (a.len() / 4) as f32;
    let want = covered(&albedo, 1.0);
    let mut mips: LayerMips = [vec![albedo], vec![normal], vec![orm]];
    for mip in 1..MIP_LEVELS {
        let prev = (TEX_SIZE >> (mip - 1)) as usize;
        let cur = prev / 2;
        let level = mip as usize - 1;
        let (mut ca, mut cn, mut co) = (Vec::with_capacity(cur * cur * 4), Vec::with_capacity(cur * cur * 4), Vec::with_capacity(cur * cur * 4));
        for i in 0..cur * cur {
            let (x, y) = (i % cur * 2, i / cur * 2);
            let at = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| ((y + dy) * prev + x + dx) * 4);
            let (mut rgb, mut alpha, mut weight) = ([0.0f32; 3], 0.0, 0.0);
            let (mut n, mut o) = ([0.0f32; 3], [0.0f32; 4]);
            for k in at {
                let a = f32::from(mips[0][level][k + 3]) / 255.0;
                let w = a.max(0.05);
                alpha += a * 0.25;
                weight += w;
                for c in 0..3 {
                    rgb[c] += f32::from(mips[0][level][k + c]) / 255.0 * w;
                    n[c] += f32::from(mips[1][level][k + c]) / 127.5 - 1.0;
                }
                for (c, sum) in o.iter_mut().enumerate() {
                    *sum += f32::from(mips[2][level][k + c]) / 255.0 * 0.25;
                }
            }
            ca.extend([rgb[0] / weight, rgb[1] / weight, rgb[2] / weight, alpha].map(to_u8));
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-5);
            cn.extend([to_u8(n[0] / len * 0.5 + 0.5), to_u8(n[1] / len * 0.5 + 0.5), to_u8(n[2] / len * 0.5 + 0.5), 255]);
            co.extend(o.map(to_u8));
        }
        mips[0].push(ca);
        mips[1].push(cn);
        mips[2].push(co);
    }
    if cutout {
        // Leaves and grass keep the same share of solid texels when they shrink with distance.
        for level in mips[0].iter_mut().skip(1) {
            let (mut lo, mut hi) = (0.25f32, 6.0f32);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if covered(level, mid) < want { lo = mid } else { hi = mid }
            }
            for p in level.chunks_exact_mut(4) {
                p[3] = (f32::from(p[3]) * hi).min(255.0) as u8;
            }
        }
    }
    mips
}

pub fn generate_procedural_textures() -> ProceduralTextures {
    let layers = in_parallel(tex_layer::TEXTURE_LAYER_COUNT as usize, |layer| build_layer(layer as u16));
    let gather = |kind: usize| -> Vec<Vec<u8>> {
        (0..MIP_LEVELS as usize)
            .map(|mip| layers.iter().flat_map(|l| l[kind][mip].iter().copied()).collect())
            .collect()
    };
    ProceduralTextures {
        albedo_mips: gather(0),
        normal_mips: gather(1),
        orm_mips: gather(2),
        cloud_noise_3d: generate_3d_cloud_noise(),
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
    let at = |i: usize| (i as f32 + 0.5) / n as f32;
    in_parallel(n, |z| {
        let w = at(z);
        let mut slice = Vec::with_capacity(n * n * 4);
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (at(x), at(y));
                let perlin = value_noise_3d(u, v, w, 4, 101) * 0.62
                    + value_noise_3d(u, v, w, 8, 202) * 0.28
                    + value_noise_3d(u, v, w, 16, 303) * 0.10;
                let w1 = worley_3d(u, v, w, 4, 404);
                let w2 = worley_3d(u, v, w, 8, 505);
                let w3 = worley_3d(u, v, w, 16, 606);
                slice.extend([(perlin * 0.62 + w1 * 0.38).clamp(0.0, 1.0), w1, w2, w3].map(to_u8));
            }
        }
        slice
    })
    .concat()
}
