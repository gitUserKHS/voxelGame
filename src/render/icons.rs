use crate::render::textures::{ProceduralTextures, TEX_SIZE};
use crate::game::items::{item, ItemId, EQUIPMENT_AND_RESOURCES};
use crate::render::item_models::ItemMesh;
use crate::world::block::{block_id, is_bucket, is_flora, BlockDefinition, BlockRegistry};
use crate::world::types::BlockId;
use egui::{Color32, ColorImage};

pub const ICON_SIZE: usize = 48;

pub fn icon_index(id: ItemId) -> Option<usize> {
    if (id as usize) < block_id::BLOCK_COUNT {
        Some(id as usize)
    } else {
        let offset = id.checked_sub(item::SEED)? as usize;
        (offset < EQUIPMENT_AND_RESOURCES.len()).then_some(block_id::BLOCK_COUNT + offset)
    }
}

pub fn generate_equipment_icons(blocks: &BlockRegistry) -> impl Iterator<Item = ColorImage> + '_ {
    EQUIPMENT_AND_RESOURCES.into_iter().map(move |def| model_icon(def.id, blocks))
}

fn model_icon(id: ItemId, blocks: &BlockRegistry) -> ColorImage {
    let mut mesh = ItemMesh::default();
    mesh.icon(id, blocks);
    let mut low = glam::Vec2::splat(f32::INFINITY);
    let mut high = glam::Vec2::splat(f32::NEG_INFINITY);
    for v in &mesh.vertices {
        let p = glam::Vec2::new(v.pos[0], v.pos[1]);
        low = low.min(p);
        high = high.max(p);
    }
    let scale = 38.0 / (high - low).max_element().max(0.01);
    let center = (low + high) * 0.5;
    let project = |v: [f32; 3]| glam::Vec2::new(
        24.0 + (v[0] - center.x) * scale, 24.0 - (v[1] - center.y) * scale
    );
    let mut pixels = vec![Color32::TRANSPARENT; ICON_SIZE * ICON_SIZE];
    let mut depth = [f32::NEG_INFINITY; ICON_SIZE * ICON_SIZE];
    let edge = |a: glam::Vec2, b: glam::Vec2, p: glam::Vec2| (b - a).perp_dot(p - a);
    for triangle in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [mesh.vertices[triangle[0] as usize], mesh.vertices[triangle[1] as usize], mesh.vertices[triangle[2] as usize]];
        let [p, q, r] = [project(a.pos), project(b.pos), project(c.pos)];
        let area = edge(p, q, r);
        if area.abs() < 0.001 { continue; }
        let lo = p.min(q).min(r).floor().max(glam::Vec2::ZERO);
        let hi = p.max(q).max(r).ceil().min(glam::Vec2::splat(47.0));
        let shade = 0.62 + 0.38 * glam::Vec3::from(a.normal).dot(glam::Vec3::new(-0.3, 0.69, 0.65).normalize()).max(0.0);
        let [red, green, blue] = a.color.map(|v| srgb_encode_channel(v * shade));
        let color = Color32::from_rgb(red, green, blue);
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let s = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let wa = edge(q, r, s) / area;
                let wb = edge(r, p, s) / area;
                let wc = 1.0 - wa - wb;
                if wa < 0.0 || wb < 0.0 || wc < 0.0 { continue; }
                let z = wa * a.pos[2] + wb * b.pos[2] + wc * c.pos[2];
                let index = y * ICON_SIZE + x;
                if z > depth[index] {
                    depth[index] = z;
                    pixels[index] = color;
                }
            }
        }
    }
    ColorImage { size: [ICON_SIZE, ICON_SIZE], pixels }
}

#[inline]
fn srgb_encode_channel(c: f32) -> u8 {
    // Proc textures in albedo_mips[0] are stored in RGBA8 sRGB, so pass through with light shading multiplier.
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn sample_layer_rgba(albedo_mip0: &[u8], layer: u16, u: f32, v: f32) -> [f32; 4] {
    let s = TEX_SIZE as usize;
    let uu = u.rem_euclid(1.0) * (s as f32 - 1.0);
    let vv = v.rem_euclid(1.0) * (s as f32 - 1.0);
    let x0 = (uu.floor() as usize).min(s - 1);
    let y0 = (vv.floor() as usize).min(s - 1);
    let x1 = (x0 + 1) % s;
    let y1 = (y0 + 1) % s;
    let fx = uu - x0 as f32;
    let fy = vv - y0 as f32;

    let layer_off = (layer as usize) * s * s * 4;
    let px = |x: usize, y: usize| -> [f32; 4] {
        let i = layer_off + (y * s + x) * 4;
        if i + 3 >= albedo_mip0.len() {
            return [0.5, 0.5, 0.5, 1.0];
        }
        [
            albedo_mip0[i] as f32 / 255.0,
            albedo_mip0[i + 1] as f32 / 255.0,
            albedo_mip0[i + 2] as f32 / 255.0,
            albedo_mip0[i + 3] as f32 / 255.0,
        ]
    };
    let c00 = px(x0, y0);
    let c10 = px(x1, y0);
    let c01 = px(x0, y1);
    let c11 = px(x1, y1);
    let mut out = [0.0_f32; 4];
    for k in 0..4 {
        let a = c00[k] + (c10[k] - c00[k]) * fx;
        let b = c01[k] + (c11[k] - c01[k]) * fx;
        out[k] = a + (b - a) * fy;
    }
    out
}

fn render_flat_card_icon(def: &BlockDefinition, albedo_mip0: &[u8]) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; ICON_SIZE * ICON_SIZE];
    for py in 6..(ICON_SIZE - 6) {
        let v = (py - 6) as f32 / (ICON_SIZE - 12) as f32;
        for px in 6..(ICON_SIZE - 6) {
            let u = (px - 6) as f32 / (ICON_SIZE - 12) as f32;
            let mut s = sample_layer_rgba(albedo_mip0, def.side_layer, u, v);
            let border = px == 6 || px == ICON_SIZE - 7 || py == 6 || py == ICON_SIZE - 7;
            if border {
                s = [0.85, 0.90, 0.98, 0.90];
            }
            if s[3] > 0.05 {
                let a = (s[3] * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(
                    srgb_encode_channel(s[0]),
                    srgb_encode_channel(s[1]),
                    srgb_encode_channel(s[2]),
                    a,
                );
            }
        }
    }
    ColorImage {
        size: [ICON_SIZE, ICON_SIZE],
        pixels,
    }
}

fn render_flora_icon(def: &BlockDefinition, albedo_mip0: &[u8]) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; ICON_SIZE * ICON_SIZE];
    for py in 4..(ICON_SIZE - 4) {
        let v = (py - 4) as f32 / (ICON_SIZE - 8) as f32;
        for px in 4..(ICON_SIZE - 4) {
            let u = (px - 4) as f32 / (ICON_SIZE - 8) as f32;
            let s = sample_layer_rgba(albedo_mip0, def.side_layer, u, v);
            if s[3] > 0.12 {
                let a = (s[3] * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(
                    srgb_encode_channel((s[0] * 1.06).min(1.0)),
                    srgb_encode_channel((s[1] * 1.06).min(1.0)),
                    srgb_encode_channel((s[2] * 1.06).min(1.0)),
                    a,
                );
            }
        }
    }
    ColorImage {
        size: [ICON_SIZE, ICON_SIZE],
        pixels,
    }
}

fn render_bucket_icon(id: BlockId) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; ICON_SIZE * ICON_SIZE];
    let cx = ICON_SIZE as f32 * 0.5;

    for py in 0..ICON_SIZE {
        let y = py as f32 + 0.5;
        for px in 0..ICON_SIZE {
            let x = px as f32 + 0.5;
            let dx = x - cx;

            // Curved iron bail handle arching over top
            let h_dx = dx / 11.5;
            let h_dy = (y - 14.5) / 8.5;
            let h_r = (h_dx * h_dx + h_dy * h_dy).sqrt();
            if y <= 16.0 && (h_r - 1.0).abs() < 0.14 {
                let shade = 0.72 + 0.22 * (1.0 - (dx.abs() / 12.0).min(1.0));
                let v = (210.0 * shade) as u8;
                pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(v, v + 4, v + 10, 255);
                continue;
            }

            // Tapered bucket body (y in 13..=39)
            if (13.0..=39.5).contains(&y) {
                let t = (y - 13.0) / 26.5;
                let half_w = 13.5 - t * 4.0;
                if dx.abs() <= half_w {
                    // Top elliptical rim & liquid fill (y in 13..=20)
                    let rim_y = (y - 16.5) / 3.8;
                    let rim_x = dx / half_w;
                    let rim_r2 = rim_x * rim_x + rim_y * rim_y;
                    if y <= 20.5 && rim_r2 <= 1.0 {
                        if rim_r2 > 0.66 {
                            let v = (205.0 - rim_x * 26.0).clamp(130.0, 245.0) as u8;
                            pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(v, v + 4, v + 8, 255);
                        } else {
                            let col = match id {
                                block_id::BUCKET_WATER => Color32::from_rgb(
                                    (48.0 + (1.0 - rim_r2) * 38.0) as u8,
                                    (165.0 + (1.0 - rim_r2) * 52.0) as u8,
                                    (235.0 + (1.0 - rim_r2) * 20.0) as u8,
                                ),
                                block_id::BUCKET_LAVA => Color32::from_rgb(
                                    255,
                                    (128.0 + (1.0 - rim_r2) * 95.0).min(240.0) as u8,
                                    (22.0 + (1.0 - rim_r2) * 56.0) as u8,
                                ),
                                _ => Color32::from_rgb(56, 62, 72),
                            };
                            pixels[py * ICON_SIZE + px] = col;
                        }
                        continue;
                    }

                    // Cylindrical shaded iron wall
                    if y >= 16.5 {
                        let cyl = (dx / half_w).clamp(-1.0, 1.0);
                        let light = (0.78 - cyl * 0.24 + (1.0 - t) * 0.10).clamp(0.45, 1.05);
                        let band = if (t - 0.15).abs() < 0.06 || (t - 0.88).abs() < 0.06 {
                            1.10
                        } else {
                            1.0
                        };
                        let base_r = (176.0 * light * band).min(242.0) as u8;
                        let base_g = (182.0 * light * band).min(246.0) as u8;
                        let base_b = (194.0 * light * band).min(252.0) as u8;
                        pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(base_r, base_g, base_b, 255);
                    }
                }
            }
        }
    }

    ColorImage {
        size: [ICON_SIZE, ICON_SIZE],
        pixels,
    }
}

fn render_isometric_cube_icon(def: &BlockDefinition, albedo_mip0: &[u8]) -> ColorImage {
    if def.id == block_id::AIR {
        return ColorImage::new([ICON_SIZE, ICON_SIZE], Color32::TRANSPARENT);
    }
    if is_bucket(def.id) {
        return render_bucket_icon(def.id);
    }
    if is_flora(def.id) {
        return render_flora_icon(def, albedo_mip0);
    }
    if matches!(
        def.id,
        block_id::RIFT_PORTAL | block_id::AETHER_PORTAL | block_id::BLOOMING_VINE
    ) {
        return render_flat_card_icon(def, albedo_mip0);
    }

    let mut pixels = vec![Color32::TRANSPARENT; ICON_SIZE * ICON_SIZE];
    let cx = ICON_SIZE as f32 * 0.5;
    let top_cy = 14.5_f32;
    let hw = 17.5_f32;
    let hh = 9.5_f32;
    let sh = 19.0_f32;

    for py in 0..ICON_SIZE {
        let y = py as f32 + 0.5;
        for px in 0..ICON_SIZE {
            let x = px as f32 + 0.5;
            let dx = x - cx;

            // Soft drop shadow beneath base of cube
            let shadow_dy = (y - (top_cy + hh + sh * 0.88)) / 5.0;
            let shadow_dx = dx / 18.0;
            let shadow_r2 = shadow_dx * shadow_dx + shadow_dy * shadow_dy;
            if shadow_r2 < 1.0 {
                let sa = ((1.0 - shadow_r2) * 58.0) as u8;
                pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(0, 0, 0, sa);
            }

            // 1. Top diamond (+Y)
            let td = y - top_cy;
            let top_u = 0.5 + dx / (2.0 * hw) + td / (2.0 * hh);
            let top_v = 0.5 - dx / (2.0 * hw) + td / (2.0 * hh);
            if (0.0..=1.0).contains(&top_u) && (0.0..=1.0).contains(&top_v) {
                let mut c = sample_layer_rgba(albedo_mip0, def.top_layer, top_u, top_v);
                if def.is_leaf && c[3] < 0.35 {
                    c = [
                        def.swatch_rgb[0] as f32 / 255.0 * 0.45,
                        def.swatch_rgb[1] as f32 / 255.0 * 0.45,
                        def.swatch_rgb[2] as f32 / 255.0 * 0.45,
                        1.0,
                    ];
                }
                let shade = 1.06_f32;
                let alpha = if def.is_glass || def.liquid {
                    (c[3] * 215.0 + 40.0).clamp(0.0, 255.0) as u8
                } else {
                    255
                };
                pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(
                    srgb_encode_channel(c[0] * shade),
                    srgb_encode_channel(c[1] * shade),
                    srgb_encode_channel(c[2] * shade),
                    alpha,
                );
                continue;
            }

            // 2. Left face (-X/+Z side)
            if x >= cx - hw && x <= cx {
                let lu = (x - (cx - hw)) / hw;
                let y_top = top_cy + lu * hh;
                let lv = (y - y_top) / sh;
                if (0.0..=1.0).contains(&lu) && (0.0..=1.0).contains(&lv) {
                    let mut c = sample_layer_rgba(albedo_mip0, def.side_layer, lu, lv);
                    if def.is_leaf && c[3] < 0.35 {
                        c = [
                            def.swatch_rgb[0] as f32 / 255.0 * 0.38,
                            def.swatch_rgb[1] as f32 / 255.0 * 0.38,
                            def.swatch_rgb[2] as f32 / 255.0 * 0.38,
                            1.0,
                        ];
                    }
                    let crease = if lu > 0.93 || lv < 0.05 { 1.07 } else { 1.0 };
                    let shade = 0.84_f32 * crease;
                    let alpha = if def.is_glass || def.liquid {
                        (c[3] * 215.0 + 38.0).clamp(0.0, 255.0) as u8
                    } else {
                        255
                    };
                    pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(
                        srgb_encode_channel(c[0] * shade),
                        srgb_encode_channel(c[1] * shade),
                        srgb_encode_channel(c[2] * shade),
                        alpha,
                    );
                    continue;
                }
            }

            // 3. Right face (shadowed side)
            if x > cx && x <= cx + hw {
                let ru = (x - cx) / hw;
                let y_top = top_cy + hh - ru * hh;
                let rv = (y - y_top) / sh;
                if (0.0..=1.0).contains(&ru) && (0.0..=1.0).contains(&rv) {
                    let mut c = sample_layer_rgba(albedo_mip0, def.side_layer, ru, rv);
                    if def.is_leaf && c[3] < 0.35 {
                        c = [
                            def.swatch_rgb[0] as f32 / 255.0 * 0.32,
                            def.swatch_rgb[1] as f32 / 255.0 * 0.32,
                            def.swatch_rgb[2] as f32 / 255.0 * 0.32,
                            1.0,
                        ];
                    }
                    let shade = 0.64_f32;
                    let alpha = if def.is_glass || def.liquid {
                        (c[3] * 215.0 + 34.0).clamp(0.0, 255.0) as u8
                    } else {
                        255
                    };
                    pixels[py * ICON_SIZE + px] = Color32::from_rgba_unmultiplied(
                        srgb_encode_channel(c[0] * shade),
                        srgb_encode_channel(c[1] * shade),
                        srgb_encode_channel(c[2] * shade),
                        alpha,
                    );
                }
            }
        }
    }

    ColorImage {
        size: [ICON_SIZE, ICON_SIZE],
        pixels,
    }
}

/// Renders crisp 48x48 3D isometric voxel cube icons from the actual procedural PBR textures.
pub fn generate_block_icon_images(
    blocks: &BlockRegistry,
    proc_tex: &ProceduralTextures,
) -> Vec<ColorImage> {
    let albedo = &proc_tex.albedo_mips[0];
    blocks
        .all()
        .iter()
        .map(|def| if def.id == block_id::BEDROLL || crate::world::rail::is_rail(def.id) {
            model_icon(def.id, blocks)
        } else {
            render_isometric_cube_icon(def, albedo)
        })
        .collect()
}
