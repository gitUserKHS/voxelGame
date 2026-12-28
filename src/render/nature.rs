//! Hand-shaped natural materials: rock, soil, turf, bark, foliage and wild plants.
//! Every pattern wraps at the tile edge, so neighbouring blocks join without seams.

use super::textures::{fbm2, hash_tile, mix3, noise2, TexelSample};
use crate::world::block::{block_id, tex_layer};
use std::f32::consts::{PI, TAU};

type Rgb = [f32; 3];

#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn scale(c: Rgb, k: f32) -> Rgb {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Cellular pattern: distances to the closest and second closest seeds plus the closest cell's hash.
fn cells(u: f32, v: f32, pu: i32, pv: i32, jitter: f32, seed: u64) -> (f32, f32, f32) {
    let (x, y) = (u * pu as f32, v * pv as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut f1, mut f2, mut id) = (9.0f32, 9.0f32, 0.0);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = ((xi + dx).rem_euclid(pu), (yi + dy).rem_euclid(pv));
            let jx = 0.5 + (hash_tile(cx, cy, 4096, seed) - 0.5) * jitter;
            let jy = 0.5 + (hash_tile(cx, cy, 4096, seed ^ 0x51) - 0.5) * jitter;
            let (ex, ey) = ((xi + dx) as f32 + jx - x, (yi + dy) as f32 + jy - y);
            let d = (ex * ex + ey * ey).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                id = hash_tile(cx, cy, 4096, seed ^ 0xA7);
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

/// A mark found under a texel: position along it (0 root..1 tip), signed offset across (-1..1) and its hash.
#[derive(Clone, Copy)]
struct Mark {
    along: f32,
    across: f32,
    id: f32,
}

/// Scatters elongated marks (blades, needles, leaves, twigs). `len` and `width` are in tile units.
/// `lean` limits how far a mark turns away from pointing up; `PI` scatters them all around.
#[allow(clippy::too_many_arguments)]
fn marks(u: f32, v: f32, n: i32, len: f32, width: f32, lean: f32, keep: f32, leafy: bool, seed: u64) -> Option<Mark> {
    let nf = n as f32;
    let reach = (len * nf * 0.5 + 0.5).ceil() as i32;
    let (xi, yi) = ((u * nf).floor() as i32, (v * nf).floor() as i32);
    let mut best: Option<(f32, Mark)> = None;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (cx, cy) = ((xi + dx).rem_euclid(n), (yi + dy).rem_euclid(n));
            let h = |k: u64| hash_tile(cx, cy, 4096, seed ^ (k * 0x9E37));
            if h(1) > keep {
                continue;
            }
            let (px, py) = (((xi + dx) as f32 + h(2)) / nf, ((yi + dy) as f32 + h(3)) / nf);
            let turn = (h(4) - 0.5) * 2.0 * lean;
            let (sn, cs) = turn.sin_cos();
            let l = len * (0.7 + 0.6 * h(5));
            let (ex, ey) = (u - px, v - py);
            // Up on the tile is -v.
            let along = (ex * sn - ey * cs) / l + 0.5;
            if !(0.0..=1.0).contains(&along) {
                continue;
            }
            let bend = (h(6) - 0.5) * 0.35 * l * along * along;
            let half = width * if leafy { (along * PI).sin().max(0.0).powf(0.7) } else { 1.0 - along * 0.8 };
            let across = (ex * cs + ey * sn - bend) / half.max(1e-4);
            if across.abs() > 1.0 {
                continue;
            }
            let order = h(7);
            if best.is_none_or(|(o, _)| order > o) {
                best = Some((order, Mark { along, across, id: h(8) }));
            }
        }
    }
    best.map(|(_, m)| m)
}

/// Upright plants growing from the bottom edge of a sprite.
fn stalks(u: f32, v: f32, n: i32, low: f32, high: f32, lean: f32, width: f32, seed: u64) -> Option<Mark> {
    let up = 1.0 - v;
    let mut best: Option<(f32, Mark)> = None;
    for i in 0..n {
        let h = |k: i32| hash_tile(i, k, 4096, seed);
        let height = low + (high - low) * h(1);
        let t = up / height;
        if t > 1.0 {
            continue;
        }
        let base = 0.16 + 0.68 * (i as f32 + 0.2 + 0.6 * h(2)) / n as f32;
        let x = base + (h(3) - 0.5) * 2.0 * lean * t * t;
        let across = (u - x) / (width * (0.75 + 0.5 * h(4)) * (1.0 - t * 0.92)).max(0.004);
        if across.abs() <= 1.0 && best.is_none_or(|(o, _)| h(5) > o) {
            best = Some((h(5), Mark { along: t, across, id: h(6) }));
        }
    }
    best.map(|(_, m)| m)
}

fn solid(c: Rgb, height: f32, roughness: f32) -> TexelSample {
    TexelSample { rgba: [c[0], c[1], c[2], 1.0], height, roughness, ..Default::default() }
}

fn clear(c: Rgb) -> TexelSample {
    // Transparent texels keep the plant's colour so shrunken copies never get pale fringes.
    TexelSample { rgba: [c[0], c[1], c[2], 0.0], ..Default::default() }
}

/// Weathered massive rock with broad mottling, chipped facets and a few open cracks.
fn rock(u: f32, v: f32, s: u64, dark: Rgb, mid: Rgb, light: Rgb, cracked: f32) -> TexelSample {
    let wu = u + (fbm2(u, v, 4, 4, 3, s ^ 1) - 0.5) * 0.22;
    let wv = v + (fbm2(u, v, 4, 4, 3, s ^ 2) - 0.5) * 0.22;
    let broad = fbm2(u, v, 3, 3, 4, s ^ 3);
    let grain = fbm2(u, v, 24, 24, 2, s ^ 4);
    let (f1, f2, facet) = cells(wu, wv, 5, 6, 0.95, s ^ 5);
    let (g1, g2, _) = cells(wu, wv, 3, 3, 1.0, s ^ 6);
    let chip = 1.0 - smooth(0.0, 0.10, f2 - f1);
    let open = smooth(0.42, 0.62, fbm2(u, v, 3, 3, 2, s ^ 7));
    let crack = (1.0 - smooth(0.0, 0.055, g2 - g1)) * open * cracked;
    let h = 0.30 + broad * 0.34 + facet * 0.16 + grain * 0.18 - chip * 0.07 - crack * 0.30;
    let tone = (broad - 0.5) * 1.5 + 0.5 + (facet - 0.5) * 0.28 + (grain - 0.5) * 0.42;
    let mut c = if tone < 0.5 { mix3(dark, mid, tone * 2.0) } else { mix3(mid, light, tone * 2.0 - 1.0) };
    c = scale(c, 1.0 - chip * 0.06 - crack * 0.34);
    TexelSample { ao: 0.96 - crack * 0.45 - chip * 0.08, ..solid(c, h, 0.80 + (1.0 - grain) * 0.12) }
}

/// Sedimentary rock: uneven beds with shadowed ledges between them.
#[allow(clippy::too_many_arguments)]
fn bedded(u: f32, v: f32, s: u64, beds: i32, dark: Rgb, mid: Rgb, light: Rgb, ledge: f32) -> TexelSample {
    let y = v + (fbm2(u, v, 2, 2, 3, s ^ 21) - 0.5) * 0.13;
    let k = (y * beds as f32).rem_euclid(beds as f32);
    let row = k.floor() as i32;
    let f = k.fract();
    let bed = hash_tile(row, 3, beds, s ^ 22);
    let lamina = fbm2(u, y, 3, beds * 6, 2, s ^ 23);
    let grain = fbm2(u, v, 26, 26, 2, s ^ 24);
    let broken = smooth(0.30, 0.62, fbm2(u, y, 5, beds, 2, s ^ 25));
    // Beds bulge in the middle and undercut at the bottom.
    let gap = (1.0 - smooth(0.0, 0.16, 1.0 - f)) * broken * ledge;
    let lip = (1.0 - smooth(0.0, 0.20, f)) * broken * ledge;
    let tone = bed * 0.46 + lamina * 0.40 + grain * 0.24 - 0.05;
    let mut c = if tone < 0.5 { mix3(dark, mid, tone * 2.0) } else { mix3(mid, light, tone * 2.0 - 1.0) };
    c = scale(c, 1.0 - gap * 0.32 + lip * 0.06);
    let h = 0.42 + bed * 0.20 + lamina * 0.16 + grain * 0.12 + lip * 0.10 - gap * 0.32;
    TexelSample { ao: 0.97 - gap * 0.38, ..solid(c, h, 0.82 + grain * 0.08) }
}

/// Soft compacted clay: faint level laminae, crumbly pits and a rare bedding crack.
fn clay_bed(u: f32, v: f32, s: u64, dark: Rgb, light: Rgb) -> TexelSample {
    let y = v + (fbm2(u, v, 2, 2, 3, s ^ 131) - 0.5) * 0.10;
    let lamina = fbm2(u, y, 2, 7, 3, s ^ 132);
    let broad = fbm2(u, v, 4, 5, 4, s ^ 133);
    let grain = fbm2(u, v, 30, 30, 2, s ^ 134);
    let (f1, _, id) = cells(u, v, 11, 13, 1.0, s ^ 135);
    let pit = if id > 0.90 { (1.0 - smooth(0.05, 0.42, f1)) * 0.5 } else { 0.0 };
    let line = 0.4 * (1.0 - smooth(0.0, 0.05, ((y * 2.0 + 0.3).rem_euclid(1.0) - 0.5).abs())) * smooth(0.42, 0.60, noise2(u, v, 4, 2, s ^ 136));
    let c = scale(mix3(dark, light, lamina * 0.34 + broad * 0.46 + grain * 0.26 - 0.03), 1.0 - pit * 0.20 - line * 0.24);
    TexelSample { ao: 0.97 - pit * 0.2 - line * 0.3, ..solid(c, 0.45 + broad * 0.22 + lamina * 0.10 + grain * 0.12 - pit * 0.22 - line * 0.24, 0.88) }
}

fn blend_texels(a: TexelSample, b: TexelSample, t: f32) -> TexelSample {
    let c = mix3([a.rgba[0], a.rgba[1], a.rgba[2]], [b.rgba[0], b.rgba[1], b.rgba[2]], t);
    let mix = |x: f32, y: f32| x + (y - x) * t;
    TexelSample { ao: mix(a.ao, b.ao), ..solid(c, mix(a.height, b.height), mix(a.roughness, b.roughness)) }
}

fn dirt(u: f32, v: f32) -> TexelSample {
    let s = 0xD1A7;
    let broad = fbm2(u, v, 4, 4, 4, s);
    let crumb = fbm2(u, v, 20, 20, 2, s ^ 1);
    let (f1, f2, id) = cells(u, v, 9, 9, 0.9, s ^ 2);
    let clod = smooth(0.0, 0.35, f2 - f1);
    let mut h = 0.22 + broad * 0.36 + crumb * 0.24 + clod * 0.12;
    let mut c = mix3([0.29, 0.19, 0.12], [0.52, 0.36, 0.23], broad * 0.62 + crumb * 0.42);
    c = scale(c, 0.88 + clod * 0.14);
    if id > 0.90 && f1 < 0.36 {
        // Half-buried stones.
        let dome = (1.0 - (f1 / 0.36).powi(2)).sqrt();
        c = mix3(scale(c, 0.7), mix3([0.40, 0.34, 0.28], [0.55, 0.48, 0.40], id * 10.0 - 9.0), smooth(0.05, 0.45, dome));
        h += dome * 0.18;
    } else if let Some(root) = marks(u, v, 5, 0.34, 0.009, PI, 0.45, false, s ^ 3) {
        c = mix3(c, [0.60, 0.46, 0.30], 0.55 - root.across.abs() * 0.35);
        h += 0.10;
    }
    TexelSample { ao: 0.80 + clod * 0.18, ..solid(c, h, 0.93) }
}

/// Living turf seen from above: crossed blades over a dark thatch.
fn turf(u: f32, v: f32, s: u64, thatch: Rgb, dark: Rgb, light: Rgb, dry: Rgb) -> TexelSample {
    let clump = fbm2(u, v, 4, 4, 3, s ^ 31);
    let under = fbm2(u, v, 22, 22, 2, s ^ 32);
    let mut c = mix3(thatch, dark, under);
    let (mut h, mut ao) = (0.18 + under * 0.14, 0.74);
    for (i, (n, len, keep)) in [(15, 0.13, 1.0), (13, 0.16, 0.95), (10, 0.19, 0.8)].into_iter().enumerate() {
        if let Some(m) = marks(u, v, n, len, 0.0125, PI, keep, false, s ^ (40 + i as u64 * 977)) {
            let lit = 0.22 + i as f32 * 0.16 + m.along * 0.34 + (clump - 0.5) * 0.9;
            c = mix3(dark, light, lit);
            if m.id > 0.86 {
                c = mix3(c, dry, 0.55);
            }
            c = scale(c, 1.0 - m.across * 0.10);
            h = 0.36 + i as f32 * 0.16 + m.along * 0.22;
            ao = 0.86 + i as f32 * 0.05;
        }
    }
    TexelSample { ao, ..solid(c, h, 0.82) }
}

/// Soil side with a fringe hanging over the top edge.
fn fringe(u: f32, v: f32, s: u64, dark: Rgb, light: Rgb, depth: f32, ragged: f32) -> TexelSample {
    let col = u * 34.0;
    let i = col.floor() as i32;
    let blade = |k: i32| depth * (0.72 + 0.3 * noise2(u, 0.5, 5, 1, s ^ 61)) + ragged * (hash_tile(k, 7, 34, s ^ 62) - 0.35);
    // Each hanging blade tapers to a point.
    let f = (col.fract() - 0.5).abs() * 2.0;
    let edge = (blade(i) - f * f * ragged * 0.55).max(blade(i + if col.fract() > 0.5 { 1 } else { -1 }) - (2.0 - f).powi(2) * ragged * 0.55);
    if v < edge {
        let t = v / edge.max(0.01);
        let tint = hash_tile(i, 9, 34, s ^ 63);
        let soft = fbm2(u, v, 26, 10, 2, s ^ 64);
        let c = mix3(light, dark, t * 0.62 + (tint - 0.5) * 0.5 + (soft - 0.5) * 0.5);
        TexelSample { ao: 0.96, ..solid(c, 0.86 - f * 0.12 + tint * 0.10 - t * 0.1, 0.84) }
    } else {
        let mut d = dirt(u, v);
        let shade = 1.0 - smooth(0.0, 0.11, v - edge);
        for k in 0..3 {
            d.rgba[k] *= 1.0 - shade * 0.38;
        }
        d.height *= 0.72;
        d.ao *= 1.0 - shade * 0.34;
        d
    }
}

fn snow(u: f32, v: f32) -> TexelSample {
    let drift = fbm2(u, v, 2, 3, 4, 0x5A0);
    let grain = fbm2(u, v, 32, 32, 2, 0x5A1);
    let glint = hash_tile((u * 128.0) as i32, (v * 128.0) as i32, 128, 0x5A2) > 0.985;
    let c = mix3([0.80, 0.87, 0.96], [0.985, 0.992, 1.0], drift * 1.25 - 0.1 + (grain - 0.5) * 0.25);
    solid(c, 0.35 + drift * 0.34 + grain * 0.10, if glint { 0.18 } else { 0.62 })
}

fn sand(u: f32, v: f32, s: u64, dark: Rgb, light: Rgb) -> TexelSample {
    let warp = fbm2(u, v, 2, 3, 3, s ^ 71);
    let wave = ((v * 7.0 + u + warp * 2.6) * TAU).sin() * 0.5 + 0.5;
    let ripple = wave.powf(1.4) * (0.35 + 0.35 * fbm2(u, v, 2, 2, 2, s ^ 72));
    let (px, py) = ((u * 128.0) as i32, (v * 128.0) as i32);
    let grain = hash_tile(px, py, 128, s ^ 73);
    let soft = fbm2(u, v, 5, 5, 3, s ^ 74);
    let mut c = mix3(dark, light, 0.22 + ripple * 0.30 + soft * 0.36 + (grain - 0.5) * 0.34);
    if grain > 0.985 {
        c = scale(c, 0.74);
    }
    solid(c, 0.24 + ripple * 0.30 + soft * 0.12 + grain * 0.07, 0.90)
}

/// Rounded stones packed together; `n` stones across the tile.
fn pebbles(u: f32, v: f32, n: i32, s: u64, grout: Rgb, dark: Rgb, light: Rgb) -> TexelSample {
    let wu = u + (noise2(u, v, 9, 9, s ^ 81) - 0.5) * 0.030;
    let wv = v + (noise2(u, v, 9, 9, s ^ 82) - 0.5) * 0.030;
    let (f1, f2, id) = cells(wu, wv, n, n, 0.72, s ^ 83);
    let edge = f2 - f1;
    let body = smooth(0.03, 0.17, edge);
    let dome = smooth(0.0, 0.62, edge).sqrt();
    let grain = fbm2(u, v, 22, 22, 2, s ^ 84);
    let warm = hash_tile((id * 4096.0) as i32, 1, 4096, s ^ 85) - 0.5;
    let mut stone = mix3(dark, light, id * 0.62 + grain * 0.36 + dome * 0.14 - 0.06);
    stone = [stone[0] + warm * 0.045, stone[1] + warm * 0.012, stone[2] - warm * 0.04];
    let c = mix3(grout, stone, body);
    TexelSample { ao: 0.62 + body * 0.36, ..solid(c, 0.10 + body * (0.36 + dome * 0.38 + grain * 0.12), 0.84) }
}

/// Furrowed bark running up the trunk.
fn bark(u: f32, v: f32, s: u64, furrow: Rgb, dark: Rgb, light: Rgb, across: i32) -> TexelSample {
    let wu = u + (fbm2(u, v, 3, 2, 3, s ^ 91) - 0.5) * 0.17;
    let (f1, f2, id) = cells(wu, v + (noise2(u, v, across, 2, s ^ 92) - 0.5) * 0.3, across, 3, 0.85, s ^ 93);
    let ridge = smooth(0.0, 0.30, f2 - f1);
    let fibre = fbm2(wu, v, 30, 5, 2, s ^ 94);
    let c = mix3(mix3(furrow, dark, 0.62), mix3(dark, light, fibre * 0.72 + id * 0.36 - 0.06), ridge);
    TexelSample { ao: 0.76 + ridge * 0.22, ..solid(c, 0.30 + ridge * 0.28 + fibre * 0.30, 0.90) }
}

fn log_end(u: f32, v: f32, s: u64, rim: Rgb, dark: Rgb, light: Rgb) -> TexelSample {
    let (dx, dy) = (u - 0.5, v - 0.5);
    let ang = dy.atan2(dx);
    let wob = (ang * 3.0 + s as f32 % 7.0).sin() * 0.012 + (ang * 7.0).sin() * 0.006;
    // Rounded square section, the way a trunk fills its block.
    let r = (dx.powi(4) + dy.powi(4)).powf(0.25) * 0.72 + (dx * dx + dy * dy).sqrt() * 0.28 + wob;
    let grain = fbm2(u, v, 24, 24, 2, s ^ 95);
    if r > 0.435 {
        let ridge = noise2(u, v, 22, 22, s ^ 96);
        return TexelSample { ao: 0.85, ..solid(scale(rim, 0.72 + ridge * 0.5), 0.62 + ridge * 0.3, 0.92) };
    }
    let ring = r * 26.0 + noise2(u, v, 5, 5, s ^ 97) * 0.8;
    let line = (ring.fract() - 0.5).abs() * 2.0;
    let late = hash_tile(ring.floor() as i32, 5, 64, s ^ 98) * 0.35;
    let split = (1.0 - smooth(0.0, 0.03, ((ang * 2.5 / PI + 0.3).fract() - 0.5).abs())) * smooth(0.06, 0.16, r) * smooth(0.42, 0.30, r);
    let mut c = mix3(light, dark, smooth(0.45, 1.0, line) * 0.75 + late + (grain - 0.5) * 0.4);
    c = scale(c, 1.0 - split * 0.42 - smooth(0.40, 0.435, r) * 0.25);
    TexelSample { ao: 0.95 - split * 0.3, ..solid(c, 0.52 - line * 0.10 - split * 0.25 + grain * 0.08, 0.80) }
}

/// Broad-leaf canopy: three layers of real leaf shapes with veins and gaps between them.
#[allow(clippy::too_many_arguments)]
fn foliage(u: f32, v: f32, s: u64, deep: Rgb, dark: Rgb, light: Rgb, n: i32, len: f32, width: f32) -> TexelSample {
    for (i, keep) in [0.52, 0.82, 1.0].into_iter().enumerate() {
        let Some(m) = marks(u, v, n, len, width, PI, keep, true, s ^ (100 + i as u64 * 733)) else { continue };
        let depth = i as f32 / 2.0;
        let vein = 1.0 - smooth(0.0, 0.16, m.across.abs());
        let rib = ((m.along * 9.0 - m.across.abs() * 2.2) * TAU).sin() * 0.5 + 0.5;
        let lit = 0.86 - depth * 0.62 + (m.id - 0.5) * 0.42 - m.across * 0.14 + (m.along - 0.5) * 0.18;
        let mut c = if lit > 0.35 { mix3(dark, light, (lit - 0.35) / 0.65) } else { mix3(deep, dark, lit / 0.35) };
        c = mix3(c, light, vein * 0.24 * (1.0 - depth * 0.6));
        c = scale(c, 0.95 + rib * 0.07);
        return TexelSample {
            ao: 0.98 - depth * 0.36,
            ..solid(c, 0.86 - depth * 0.34 + vein * 0.08 - m.across.abs() * 0.12, 0.66 + depth * 0.14)
        };
    }
    clear(deep)
}

/// Star tufts of thin needles.
fn needles(u: f32, v: f32) -> TexelSample {
    let (deep, dark, light) = ([0.07, 0.16, 0.10], [0.12, 0.27, 0.16], [0.30, 0.50, 0.31]);
    for (i, keep) in [0.8, 1.0, 1.0].into_iter().enumerate() {
        let Some(m) = marks(u, v, 15 - i as i32 * 2, 0.20, 0.0125, 1.9, keep, false, 0x9133 + i as u64 * 577) else { continue };
        let depth = i as f32 / 2.0;
        let lit = 0.72 - depth * 0.5 + m.along * 0.26 + (m.id - 0.5) * 0.3;
        let c = if lit > 0.35 { mix3(dark, light, (lit - 0.35) / 0.65) } else { mix3(deep, dark, lit / 0.35) };
        return TexelSample { ao: 0.96 - depth * 0.38, ..solid(c, 0.85 - depth * 0.35, 0.74) };
    }
    let gap = noise2(u, v, 9, 9, 0x9139);
    if gap > 0.40 { TexelSample { ao: 0.5, ..solid(deep, 0.2, 0.9) } } else { clear(deep) }
}

/// Five-petalled blossoms over a few bronze leaves.
fn blossoms(u: f32, v: f32) -> TexelSample {
    let s = 0xC4E1;
    for (i, n) in [6, 7, 8].into_iter().enumerate() {
        let (seed, nf) = (s + i as u64 * 311, n as f32);
        let (xi, yi) = ((u * nf).floor() as i32, (v * nf).floor() as i32);
        let depth = i as f32 / 2.0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy) = ((xi + dx).rem_euclid(n), (yi + dy).rem_euclid(n));
                let h = |k: u64| hash_tile(cx, cy, 4096, seed ^ (k * 0x733));
                let (ex, ey) = (u * nf - (xi + dx) as f32 - 0.2 - 0.6 * h(1), v * nf - (yi + dy) as f32 - 0.2 - 0.6 * h(2));
                let r = (ex * ex + ey * ey).sqrt() / (0.46 + 0.14 * h(3));
                let petal = ((ey.atan2(ex) * 2.5 + h(4) * 6.0).cos().abs()).powf(0.55);
                if r > 0.42 + petal * 0.58 {
                    continue;
                }
                if r < 0.17 {
                    return solid(scale([0.97, 0.80, 0.42], 1.0 - depth * 0.3), 0.95, 0.7);
                }
                let c = mix3([0.90, 0.46, 0.63], [1.0, 0.90, 0.945], smooth(0.05, 0.9, r) * 0.75 + (h(5) - 0.5) * 0.4 + 0.12);
                return TexelSample { ao: 0.98 - depth * 0.30, ..solid(scale(c, 1.0 - depth * 0.26), 0.84 - depth * 0.3 - r * 0.12, 0.66) };
            }
        }
    }
    if marks(u, v, 8, 0.16, 0.034, PI, 0.7, true, s ^ 9).is_some() {
        return TexelSample { ao: 0.6, ..solid([0.50, 0.30, 0.27], 0.25, 0.8) };
    }
    clear([0.66, 0.36, 0.45])
}

fn planks(u: f32, v: f32) -> TexelSample {
    let s = 0x0A4B;
    let k = v * 4.0;
    let (row, f) = (k.floor() as i32, k.fract());
    let start = [0.12, 0.62, 0.36, 0.86][row.rem_euclid(4) as usize];
    let end = ((u - start).rem_euclid(1.0)).min((start - u).rem_euclid(1.0));
    let seam = (1.0 - smooth(0.03, 0.09, f.min(1.0 - f))).max(1.0 - smooth(0.006, 0.018, end));
    let rs = s ^ (row.rem_euclid(4) as u64 * 131);
    let warp = noise2(u, v, 3, 8, rs) * 0.05;
    let grain = fbm2(u, v + warp, 2, 34, 3, rs ^ 1);
    let pore = noise2(u, v, 10, 64, rs ^ 2);
    let (kx, ky) = (((u - start - 0.45).rem_euclid(1.0) - 0.05) * 9.0, (f - 0.5) * 3.2);
    let knot = if row % 2 == 0 { 1.0 - smooth(0.12, 0.62, (kx * kx + ky * ky).sqrt()) } else { 0.0 };
    let peg = ((end - 0.05) * 34.0).powi(2) + ((f - 0.5).abs() * 8.0 - 2.2).powi(2) < 0.35;
    let tone = grain * 0.70 + hash_tile(row, 0, 4, s ^ 3) * 0.34 - 0.04;
    let mut c = mix3([0.46, 0.31, 0.17], [0.78, 0.59, 0.36], tone);
    c = scale(c, 1.0 - (pore > 0.80) as i32 as f32 * 0.10 - knot * 0.42 - seam * 0.58 - peg as i32 as f32 * 0.4);
    TexelSample { ao: 0.98 - seam * 0.45, ..solid(c, 0.62 + grain * 0.14 - seam * 0.5 - knot * 0.08, 0.72 + grain * 0.1) }
}

/// Dressed stone courses with worn edges, for buildings.
fn courses(u: f32, v: f32, s: u64, mortar: Rgb, dark: Rgb, light: Rgb) -> (TexelSample, f32) {
    let k = v * 4.0;
    let row = k.floor() as i32;
    let x = u * 2.0 + (row & 1) as f32 * 0.5;
    let wob = (noise2(u, v, 14, 14, s ^ 110) - 0.5) * 0.030;
    let (ex, ey) = (((x.fract() - 0.5).abs() - 0.5).abs() * 0.5 + wob, ((k.fract() - 0.5).abs() - 0.5).abs() * 0.25 + wob);
    let body = smooth(0.006, 0.026, ex.min(ey));
    let id = hash_tile((x.floor() as i32).rem_euclid(2) + row * 7, 4, 64, s ^ 111);
    let broad = fbm2(u, v, 6, 6, 3, s ^ 112);
    let grain = fbm2(u, v, 30, 30, 2, s ^ 113);
    let (f1, _, pit) = cells(u, v, 18, 18, 1.0, s ^ 114);
    let pitted = if pit > 0.86 { 1.0 - smooth(0.10, 0.28, f1) } else { 0.0 };
    let mut c = mix3(dark, light, id * 0.42 + broad * 0.46 + grain * 0.22 - 0.05);
    c = mix3(mortar, scale(c, 1.0 - pitted * 0.22), body);
    let t = TexelSample { ao: 0.66 + body * 0.32, ..solid(c, 0.16 + body * (0.48 + broad * 0.12 + id * 0.08) + grain * 0.08 - pitted * 0.15, 0.80) };
    (t, broad)
}

/// Overlays cushions of moss wherever `amount` passes the noise.
fn mossy(mut t: TexelSample, u: f32, v: f32, s: u64, amount: f32) -> TexelSample {
    let patch = fbm2(u, v, 3, 3, 4, s ^ 120) + (0.6 - t.height) * 0.22;
    let k = smooth(1.0 - amount, 1.08 - amount, patch);
    if k > 0.0 {
        let tuft = fbm2(u, v, 30, 30, 2, s ^ 121);
        let c = mix3([0.17, 0.27, 0.10], [0.44, 0.58, 0.24], tuft * 0.75 + patch * 0.3 - 0.1);
        let m = mix3([t.rgba[0], t.rgba[1], t.rgba[2]], c, k);
        t.rgba = [m[0], m[1], m[2], 1.0];
        t.height = t.height * (1.0 - k) + (0.66 + tuft * 0.28) * k;
        t.roughness = 0.94;
        t.ao = t.ao.max(k * 0.85);
    }
    t
}

fn stone(u: f32, v: f32) -> TexelSample {
    rock(u, v, 0x570E, [0.33, 0.35, 0.37], [0.47, 0.49, 0.50], [0.63, 0.64, 0.63], 1.0)
}

fn ore(layer: u16, u: f32, v: f32) -> TexelSample {
    let mut t = stone(u, v);
    let s = 0x03E0 + u64::from(layer) * 97;
    let (col, shine, rough, metal, glow): (Rgb, Rgb, f32, f32, f32) = match layer {
        block_id::COAL_ORE => ([0.07, 0.07, 0.085], [0.24, 0.25, 0.28], 0.42, 0.0, 0.0),
        block_id::IRON_ORE => ([0.56, 0.36, 0.25], [0.90, 0.73, 0.60], 0.40, 0.60, 0.0),
        block_id::COPPER_ORE => ([0.62, 0.28, 0.15], [0.95, 0.58, 0.36], 0.34, 0.70, 0.0),
        block_id::GOLD_ORE => ([0.76, 0.50, 0.10], [1.0, 0.88, 0.40], 0.22, 0.88, 0.05),
        _ => ([0.16, 0.62, 0.72], [0.74, 1.0, 1.0], 0.12, 0.15, 0.35),
    };
    let wu = u + (noise2(u, v, 8, 8, s) - 0.5) * 0.05;
    let wv = v + (noise2(u, v, 8, 8, s ^ 1) - 0.5) * 0.05;
    let (_, _, group) = cells(wu, wv, 3, 3, 0.9, s ^ 2);
    let (f1, f2, id) = cells(wu, wv, 9, 9, 0.9, s ^ 3);
    // Nuggets gather in a few pockets, each nugget cut into flat facets.
    if id > if group > 0.45 { 0.42 } else { 0.86 } {
        let body = smooth(0.05, 0.14, f2 - f1);
        let (_, _, facet) = cells(wu, wv, 22, 22, 1.0, s ^ 4);
        let c = mix3(col, shine, facet * 0.72 + (1.0 - f1) * 0.24);
        let m = mix3(scale([t.rgba[0], t.rgba[1], t.rgba[2]], 0.55), c, body);
        t.rgba = [m[0], m[1], m[2], 1.0];
        t.height = 0.40 + body * (0.36 + facet * 0.20);
        t.roughness = 0.8 + (rough - 0.8) * body;
        t.metallic = metal * body;
        t.emissive = glow * body * (0.4 + facet * 0.6);
        t.ao = 0.66 + body * 0.32;
    }
    t
}

/// The texel of a natural layer, or `None` when the layer is drawn elsewhere.
pub(super) fn texel(layer: u16, u: f32, v: f32) -> Option<TexelSample> {
    let s = u64::from(layer).wrapping_mul(0x9E37_79B9) + 17;
    Some(match layer {
        block_id::STONE => stone(u, v),
        block_id::DEEPSLATE => {
            let face = rock(u, v, s ^ 9, [0.16, 0.175, 0.20], [0.25, 0.265, 0.295], [0.37, 0.39, 0.42], 1.0);
            let beds = bedded(u, v, s, 3, [0.15, 0.165, 0.19], [0.235, 0.25, 0.28], [0.36, 0.38, 0.41], 0.7);
            blend_texels(face, beds, 0.22)
        }
        block_id::GRANITE => {
            let mut t = rock(u, v, s, [0.42, 0.27, 0.23], [0.58, 0.41, 0.36], [0.72, 0.56, 0.50], 0.5);
            let (f1, _, id) = cells(u, v, 26, 26, 1.0, s ^ 7);
            let fleck = if id > 0.80 { Some([0.90, 0.84, 0.80]) } else if id < 0.16 { Some([0.20, 0.16, 0.17]) } else if id > 0.62 { Some([0.76, 0.48, 0.42]) } else { None };
            if let Some(f) = fleck {
                let m = mix3([t.rgba[0], t.rgba[1], t.rgba[2]], f, (1.0 - smooth(0.28, 0.52, f1)) * 0.72);
                t.rgba = [m[0], m[1], m[2], 1.0];
            }
            t.roughness = 0.68;
            t
        }
        tex_layer::PALE_ROCK => {
            // Weathered face first, bedding second: full-width beds alone read as planks.
            let face = rock(u, v, s ^ 9, [0.58, 0.54, 0.47], [0.75, 0.71, 0.63], [0.90, 0.87, 0.80], 1.0);
            let beds = bedded(u, v, s, 2, [0.55, 0.51, 0.45], [0.74, 0.70, 0.62], [0.90, 0.87, 0.80], 0.8);
            blend_texels(face, beds, 0.36)
        }
        tex_layer::SLATE => {
            let tilt = v + u; // Cleavage runs at an angle.
            bedded(u, tilt, s, 7, [0.20, 0.23, 0.28], [0.32, 0.36, 0.42], [0.47, 0.52, 0.58], 0.8)
        }
        tex_layer::MOSSY_ROCK => mossy(stone(u, v), u, v, s, 0.54),
        block_id::BEDROCK => rock(u, v, s, [0.06, 0.06, 0.07], [0.15, 0.15, 0.17], [0.30, 0.31, 0.34], 1.0),
        block_id::COAL_ORE | block_id::IRON_ORE | block_id::COPPER_ORE | block_id::GOLD_ORE | block_id::DIAMOND_ORE => ore(layer, u, v),
        block_id::DIRT => dirt(u, v),
        block_id::MUD => {
            let mut t = dirt(u, v);
            let wet = fbm2(u, v, 3, 3, 3, s);
            let m = mix3([t.rgba[0], t.rgba[1], t.rgba[2]], [0.25, 0.20, 0.16], 0.72);
            t.rgba = [m[0], m[1], m[2], 1.0];
            t.height = t.height * 0.4 + wet * 0.3;
            t.roughness = 0.24 + smooth(0.35, 0.6, wet) * 0.5;
            t
        }
        block_id::CLAY => {
            let soft = fbm2(u, v, 3, 4, 4, s);
            let grain = fbm2(u, v, 30, 30, 2, s ^ 1);
            let (g1, g2, _) = cells(u + soft * 0.1, v, 4, 4, 1.0, s ^ 2);
            let crack = (1.0 - smooth(0.0, 0.05, g2 - g1)) * smooth(0.48, 0.66, soft);
            let c = scale(mix3([0.50, 0.54, 0.60], [0.70, 0.73, 0.77], soft * 0.9 + (grain - 0.5) * 0.3), 1.0 - crack * 0.25);
            solid(c, 0.4 + soft * 0.3 - crack * 0.25, 0.72)
        }
        block_id::GRAVEL => pebbles(u, v, 9, s, [0.23, 0.22, 0.21], [0.37, 0.36, 0.35], [0.70, 0.68, 0.64]),
        block_id::COBBLESTONE => pebbles(u, v, 4, s, [0.26, 0.26, 0.25], [0.37, 0.37, 0.37], [0.63, 0.63, 0.61]),
        block_id::SAND => sand(u, v, s, [0.77, 0.67, 0.47], [0.97, 0.90, 0.72]),
        tex_layer::RED_SAND => sand(u, v, s, [0.62, 0.34, 0.20], [0.88, 0.58, 0.38]),
        block_id::DREAM_SAND => TexelSample { emissive: 0.18, ..sand(u, v, s, [0.74, 0.58, 0.74], [0.97, 0.87, 0.95]) },
        block_id::SNOW => snow(u, v),
        block_id::ICE | tex_layer::GLACIER_ICE => {
            let deep = layer == tex_layer::GLACIER_ICE;
            let cloud = fbm2(u, v, 2, 3, 4, s);
            let wu = u + (fbm2(u, v, 3, 3, 3, s ^ 1) - 0.5) * 0.25;
            let (g1, g2, id) = cells(wu, v, 3, 3, 1.0, s ^ 2);
            let crack = 1.0 - smooth(0.0, 0.03, g2 - g1);
            let halo = 1.0 - smooth(0.0, 0.20, g2 - g1);
            let (f1, _, b) = cells(u, v, 16, 16, 1.0, s ^ 3);
            let bubble = if b > 0.84 { 1.0 - smooth(0.08, 0.22, f1) } else { 0.0 };
            let (lo, hi) = if deep { ([0.24, 0.50, 0.72], [0.70, 0.88, 0.97]) } else { ([0.46, 0.70, 0.88], [0.84, 0.95, 1.0]) };
            let c = mix3(mix3(lo, hi, cloud * 0.75 + (id - 0.5) * 0.14 + halo * 0.16), [0.96, 0.99, 1.0], crack * 0.45 + bubble * 0.4);
            let mut t = solid(c, 0.5 + cloud * 0.12 - crack * 0.16 + bubble * 0.05, if deep { 0.20 } else { 0.07 });
            if !deep {
                t.rgba[3] = 0.82 + crack * 0.12;
            }
            t
        }
        tex_layer::GRASS_TOP => turf(u, v, s, [0.17, 0.26, 0.10], [0.26, 0.43, 0.17], [0.53, 0.70, 0.31], [0.72, 0.70, 0.36]),
        tex_layer::GRASS_SIDE | block_id::GRASS => fringe(u, v, s, [0.21, 0.37, 0.14], [0.50, 0.68, 0.30], 0.24, 0.17),
        tex_layer::SAVANNA_GRASS_TOP => turf(u, v, s, [0.29, 0.23, 0.10], [0.50, 0.45, 0.18], [0.86, 0.78, 0.40], [0.60, 0.62, 0.28]),
        tex_layer::SAVANNA_GRASS_SIDE | block_id::SAVANNA_GRASS => fringe(u, v, s, [0.46, 0.40, 0.17], [0.81, 0.73, 0.36], 0.22, 0.20),
        tex_layer::SNOWY_GRASS_SIDE => {
            let edge = 0.30 + (noise2(u, 0.5, 6, 1, s) - 0.5) * 0.20 + (noise2(u, 0.5, 13, 1, s ^ 1) - 0.5) * 0.08;
            if v < edge {
                let mut t = snow(u, v);
                let lip = smooth(edge - 0.09, edge, v);
                t.height = 0.95 - lip * lip * 0.25;
                for k in 0..3 {
                    t.rgba[k] *= 1.0 - lip * [0.16, 0.10, 0.03][k];
                }
                t
            } else {
                let mut t = dirt(u, v);
                let shade = 1.0 - smooth(0.0, 0.10, v - edge);
                for k in 0..3 {
                    t.rgba[k] *= 1.0 - shade * 0.35;
                }
                t.height *= 0.7;
                t.ao *= 1.0 - shade * 0.3;
                t
            }
        }
        tex_layer::FOREST_FLOOR_TOP | tex_layer::FOREST_FLOOR_SIDE => {
            if layer == tex_layer::FOREST_FLOOR_SIDE {
                let edge = 0.13 + (noise2(u, 0.5, 9, 1, s) - 0.5) * 0.10;
                if v > edge {
                    return Some(dirt(u, v));
                }
            }
            // Fallen leaves, needles and twigs over dark humus, with moss creeping in.
            let mut t = dirt(u, v);
            for k in 0..3 {
                t.rgba[k] *= [0.78, 0.75, 0.72][k];
            }
            t.height *= 0.5;
            t = mossy(t, u, v, s ^ 5, 0.45);
            if let Some(m) = marks(u, v, 11, 0.17, 0.006, PI, 0.8, false, s ^ 1) {
                let c = mix3([0.36, 0.22, 0.12], [0.62, 0.43, 0.25], m.id);
                t = TexelSample { ao: 0.9, ..solid(c, 0.6 - m.across.abs() * 0.1, 0.9) };
            }
            for (i, keep) in [0.6, 0.55].into_iter().enumerate() {
                if let Some(m) = marks(u, v, 8, 0.115, 0.027, PI, keep, true, s ^ (2 + i as u64 * 9)) {
                    let pick = m.id * 4.0;
                    let base = [[0.50, 0.33, 0.18], [0.60, 0.42, 0.21], [0.41, 0.28, 0.17], [0.52, 0.29, 0.17]][(pick as usize).min(3)];
                    let vein = 1.0 - smooth(0.0, 0.18, m.across.abs());
                    let c = scale(base, 0.82 + pick.fract() * 0.3 - m.across * 0.10 + vein * 0.14);
                    t = TexelSample { ao: 0.94, ..solid(c, 0.70 + i as f32 * 0.12 - m.across.abs() * 0.10, 0.84) };
                }
            }
            t
        }
        block_id::MOSS_BLOCK => {
            let cushion = fbm2(u, v, 4, 4, 3, s);
            let (f1, f2, id) = cells(u, v, 15, 15, 1.0, s ^ 1);
            let tuft = smooth(0.0, 0.5, f2 - f1);
            let fuzz = fbm2(u, v, 34, 34, 1, s ^ 2);
            let c = mix3([0.15, 0.25, 0.08], [0.50, 0.64, 0.26], cushion * 0.45 + tuft * 0.22 + fuzz * 0.30 + (id - 0.5) * 0.18);
            TexelSample { ao: 0.76 + tuft * 0.22, ..solid(c, 0.2 + cushion * 0.36 + tuft * 0.24 + fuzz * 0.16, 0.95) }
        }
        block_id::LOG => bark(u, v, s, [0.15, 0.10, 0.06], [0.33, 0.23, 0.14], [0.58, 0.44, 0.29], 8),
        block_id::ACACIA_LOG => bark(u, v, s, [0.20, 0.18, 0.16], [0.38, 0.35, 0.31], [0.63, 0.58, 0.52], 7),
        block_id::PINE_LOG => {
            // Thick overlapping plates.
            let wu = u + (fbm2(u, v, 4, 4, 2, s) - 0.5) * 0.12;
            let (f1, f2, id) = cells(wu, v, 5, 4, 0.9, s ^ 1);
            let plate = smooth(0.02, 0.16, f2 - f1);
            let flake = fbm2(u, v, 12, 26, 3, s ^ 2);
            let c = mix3([0.12, 0.07, 0.05], mix3([0.31, 0.19, 0.13], [0.56, 0.37, 0.25], flake * 0.8 + (id - 0.5) * 0.4 + 0.05), plate);
            TexelSample { ao: 0.58 + plate * 0.40, ..solid(c, 0.12 + plate * (0.46 + id * 0.14) + flake * 0.20, 0.92) }
        }
        block_id::BIRCH_LOG => {
            let paper = fbm2(u, v, 4, 12, 3, s);
            let peel = fbm2(u, v, 3, 40, 2, s ^ 1);
            let mut t = solid(mix3([0.76, 0.73, 0.67], [0.97, 0.96, 0.92], paper * 0.75 + peel * 0.35), 0.66 + peel * 0.14, 0.70);
            let (f1, _, id) = cells(u, v, 4, 17, 0.9, s ^ 2);
            let dash = if id > 0.52 { 1.0 - smooth(0.16, 0.42, f1) } else { 0.0 };
            let (g1, _, gid) = cells(u + (noise2(u, v, 9, 9, s ^ 3) - 0.5) * 0.08, v + (noise2(u, v, 9, 9, s ^ 4) - 0.5) * 0.06, 2, 4, 0.9, s ^ 5);
            let scar = if gid > 0.66 { 1.0 - smooth(0.20, 0.36, g1) } else { 0.0 };
            let dark = dash.max(scar);
            let m = mix3([t.rgba[0], t.rgba[1], t.rgba[2]], [0.15, 0.13, 0.12], dark * 0.92);
            t.rgba = [m[0], m[1], m[2], 1.0];
            t.height -= dark * 0.26;
            t.roughness += dark * 0.22;
            t
        }
        block_id::CHERRY_LOG => {
            let y = v + (fbm2(u, v, 3, 3, 2, s) - 0.5) * 0.05;
            let band = fbm2(u, y, 2, 14, 3, s ^ 1);
            let (f1, _, id) = cells(u, v, 5, 14, 0.8, s ^ 2);
            let slit = if id > 0.55 { 1.0 - smooth(0.12, 0.36, f1) } else { 0.0 };
            let c = mix3(mix3([0.27, 0.13, 0.14], [0.56, 0.34, 0.33], band * 1.1 - 0.05), [0.74, 0.55, 0.48], slit * 0.55);
            solid(c, 0.40 + band * 0.3 + slit * 0.18, 0.56 + slit * 0.25)
        }
        block_id::PALM_LOG => {
            // Old frond scars stacked in rings.
            let k = v * 6.0 + ((u * TAU).cos() * 0.16) + (noise2(u, v, 8, 6, s) - 0.5) * 0.3;
            let f = k.rem_euclid(1.0);
            let fibre = fbm2(u, v, 34, 6, 2, s ^ 1);
            let lip = smooth(0.0, 0.16, f) * (1.0 - smooth(0.70, 1.0, f) * 0.6);
            let c = scale(mix3([0.36, 0.26, 0.17], [0.68, 0.54, 0.37], fibre * 0.75 + f * 0.22), 0.55 + lip * 0.45);
            TexelSample { ao: 0.62 + lip * 0.36, ..solid(c, 0.2 + lip * 0.4 + fibre * 0.22 - f * 0.1, 0.88) }
        }
        tex_layer::LOG_TOP => log_end(u, v, s, [0.36, 0.26, 0.16], [0.56, 0.41, 0.24], [0.82, 0.68, 0.46]),
        tex_layer::PINE_LOG_TOP => log_end(u, v, s, [0.32, 0.21, 0.14], [0.58, 0.40, 0.23], [0.84, 0.67, 0.43]),
        tex_layer::BIRCH_LOG_TOP => log_end(u, v, s, [0.84, 0.82, 0.77], [0.70, 0.57, 0.39], [0.93, 0.84, 0.66]),
        tex_layer::CHERRY_LOG_TOP => log_end(u, v, s, [0.36, 0.20, 0.21], [0.66, 0.36, 0.33], [0.89, 0.63, 0.55]),
        tex_layer::ACACIA_LOG_TOP => log_end(u, v, s, [0.46, 0.43, 0.39], [0.58, 0.28, 0.15], [0.83, 0.51, 0.31]),
        tex_layer::PALM_LOG_TOP => log_end(u, v, s, [0.48, 0.36, 0.24], [0.60, 0.46, 0.29], [0.82, 0.69, 0.48]),
        block_id::LEAVES => foliage(u, v, s, [0.10, 0.20, 0.07], [0.19, 0.37, 0.13], [0.51, 0.71, 0.31], 10, 0.155, 0.036),
        block_id::BIRCH_LEAVES => foliage(u, v, s, [0.17, 0.28, 0.08], [0.31, 0.49, 0.16], [0.70, 0.85, 0.38], 12, 0.12, 0.032),
        block_id::ACACIA_LEAVES => foliage(u, v, s, [0.16, 0.22, 0.08], [0.31, 0.40, 0.15], [0.63, 0.71, 0.33], 14, 0.11, 0.021),
        block_id::AUTUMN_LEAVES_RED => foliage(u, v, s, [0.30, 0.06, 0.05], [0.58, 0.14, 0.09], [0.97, 0.45, 0.22], 9, 0.165, 0.045),
        block_id::AUTUMN_LEAVES_GOLD => foliage(u, v, s, [0.40, 0.20, 0.04], [0.74, 0.43, 0.08], [1.0, 0.85, 0.32], 9, 0.165, 0.045),
        block_id::PALM_LEAVES => foliage(u, v, s, [0.07, 0.21, 0.08], [0.14, 0.40, 0.16], [0.43, 0.75, 0.34], 9, 0.33, 0.021),
        block_id::SILVERLEAF => TexelSample { emissive: 0.20, ..foliage(u, v, s, [0.26, 0.42, 0.46], [0.46, 0.66, 0.69], [0.87, 0.97, 0.98], 10, 0.15, 0.034) },
        block_id::CHERRY_LEAVES => blossoms(u, v),
        block_id::PINE_LEAVES => needles(u, v),
        block_id::OAK_PLANKS => planks(u, v),
        block_id::LIMESTONE => courses(u, v, s, [0.55, 0.51, 0.44], [0.68, 0.64, 0.56], [0.90, 0.87, 0.79]).0,
        block_id::MOSS_BRICK => {
            let (t, _) = courses(u, v, s, [0.23, 0.24, 0.21], [0.38, 0.40, 0.37], [0.62, 0.63, 0.59]);
            mossy(t, u, v, s, 0.52)
        }
        block_id::TERRACOTTA_RED => clay_bed(u, v, s, [0.52, 0.22, 0.15], [0.78, 0.42, 0.29]),
        block_id::TERRACOTTA_OCHRE => clay_bed(u, v, s, [0.64, 0.38, 0.20], [0.89, 0.63, 0.40]),
        block_id::TERRACOTTA_CREAM => clay_bed(u, v, s, [0.74, 0.60, 0.47], [0.95, 0.86, 0.74]),
        tex_layer::PALE_ROCK_TOP => rock(u, v, s, [0.60, 0.56, 0.49], [0.75, 0.71, 0.63], [0.90, 0.87, 0.80], 0.7),
        tex_layer::TERRACOTTA_RED_TOP => rock(u, v, s, [0.54, 0.24, 0.17], [0.66, 0.33, 0.23], [0.78, 0.44, 0.31], 0.55),
        tex_layer::TERRACOTTA_OCHRE_TOP => rock(u, v, s, [0.66, 0.40, 0.22], [0.78, 0.52, 0.30], [0.89, 0.65, 0.42], 0.55),
        tex_layer::TERRACOTTA_CREAM_TOP => rock(u, v, s, [0.75, 0.62, 0.49], [0.85, 0.74, 0.61], [0.95, 0.87, 0.75], 0.55),
        block_id::SANDSTONE => bedded(u, v, s, 5, [0.62, 0.49, 0.31], [0.82, 0.70, 0.49], [0.95, 0.87, 0.68], 0.75),
        tex_layer::SANDSTONE_TOP => {
            let mut t = sand(u, v, s, [0.72, 0.60, 0.40], [0.93, 0.84, 0.63]);
            let (g1, g2, _) = cells(u + (noise2(u, v, 6, 6, s) - 0.5) * 0.1, v, 2, 2, 1.0, s ^ 9);
            let crack = 1.0 - smooth(0.0, 0.04, g2 - g1);
            for k in 0..3 {
                t.rgba[k] *= 1.0 - crack * 0.28;
            }
            t.height -= crack * 0.2;
            t.roughness = 0.84;
            t
        }
        block_id::BASALT => {
            let wu = u + (noise2(u, v, 4, 2, s) - 0.5) * 0.03;
            let k = wu * 5.0;
            let col = k.floor() as i32;
            let f = (k.rem_euclid(1.0) - 0.5).abs() * 2.0;
            let shift = hash_tile(col, 1, 5, s ^ 1);
            let joint = 1.0 - smooth(0.0, 0.05, ((v * 2.0 + shift).rem_euclid(1.0) - 0.5).abs());
            let grain = fbm2(u, v, 26, 12, 3, s ^ 2);
            let edge = 1.0 - smooth(0.70, 0.98, f);
            let c = scale(mix3([0.14, 0.15, 0.18], [0.36, 0.38, 0.43], grain * 0.7 + shift * 0.3 + edge * 0.08), 0.66 + edge * 0.34 - joint * edge * 0.22);
            TexelSample { ao: 0.74 + edge * 0.24, ..solid(c, 0.12 + edge * (0.6 - f * 0.15) + grain * 0.16 - joint * edge * 0.2, 0.80) }
        }
        tex_layer::BASALT_TOP => {
            let (f1, f2, id) = cells(u, v, 4, 4, 0.55, s);
            let body = smooth(0.02, 0.13, f2 - f1);
            let grain = fbm2(u, v, 24, 24, 3, s ^ 1);
            let c = mix3([0.11, 0.115, 0.135], mix3([0.17, 0.18, 0.21], [0.37, 0.39, 0.44], grain * 0.7 + id * 0.36), body);
            TexelSample { ao: 0.6 + body * 0.38, ..solid(c, 0.15 + body * (0.48 + id * 0.12) + grain * 0.14, 0.78) }
        }
        block_id::CACTUS => {
            let f = ((u * 8.0).fract() - 0.5).abs() * 2.0;
            let rib = 1.0 - f * f;
            let skin = fbm2(u, v, 16, 6, 3, s);
            let mut t = TexelSample { ao: 0.68 + rib * 0.3, ..solid(mix3([0.12, 0.29, 0.12], [0.42, 0.63, 0.31], rib * 0.72 + skin * 0.36 - 0.06), 0.2 + rib * 0.55 + skin * 0.08, 0.66) };
            let (sx, sy) = ((u * 8.0).fract() - 0.5, (v * 8.0 + ((u * 8.0) as i32 & 1) as f32 * 0.5).fract() - 0.5);
            let r = (sx * sx + sy * sy).sqrt();
            let spine = r < 0.07 || (r < 0.36 && ((sy.atan2(sx) * 3.0).cos().abs() > 0.985));
            if spine {
                t = solid([0.94, 0.90, 0.74], 0.98, 0.7);
            }
            t
        }
        block_id::CORAL_WARM | block_id::CORAL_TEAL => {
            let wu = u + (fbm2(u, v, 5, 5, 2, s) - 0.5) * 0.16;
            let wv = v + (fbm2(u, v, 5, 5, 2, s ^ 1) - 0.5) * 0.16;
            let (f1, f2, id) = cells(wu, wv, 9, 9, 0.9, s ^ 2);
            // Brain-like ridges with glowing polyp pits.
            let ridge = 1.0 - smooth(0.05, 0.34, f2 - f1);
            let pit = 1.0 - smooth(0.05, 0.24, f1);
            let (lo, hi): (Rgb, Rgb) = if layer == block_id::CORAL_WARM { ([0.60, 0.17, 0.27], [1.0, 0.68, 0.62]) } else { ([0.06, 0.40, 0.44], [0.52, 0.96, 0.86]) };
            let c = mix3(lo, hi, ridge * 0.66 + id * 0.22 + pit * 0.3);
            TexelSample { emissive: pit * 0.35, ao: 0.68 + ridge * 0.3, ..solid(c, 0.22 + ridge * 0.6, 0.62) }
        }
        tex_layer::FLORA_TALL_GRASS | tex_layer::FLORA_SAVANNA_GRASS => {
            let (dark, light): (Rgb, Rgb) = if layer == tex_layer::FLORA_TALL_GRASS { ([0.17, 0.33, 0.11], [0.60, 0.78, 0.35]) } else { ([0.43, 0.36, 0.14], [0.93, 0.83, 0.46]) };
            match stalks(u, v, 15, 0.42, 0.96, 0.20, 0.030, s) {
                Some(m) => solid(scale(mix3(dark, light, m.along * 0.78 + (m.id - 0.5) * 0.36 + 0.06), 1.0 - m.across * 0.10), 0.5 - m.across.abs() * 0.3, 0.76),
                None => clear(mix3(dark, light, 0.5)),
            }
        }
        tex_layer::FLORA_REED => {
            if let Some(m) = stalks(u, v, 6, 0.86, 1.06, 0.05, 0.026, s) {
                let joint = (m.along * 6.0 + m.id).fract() < 0.08;
                let c = mix3([0.28, 0.42, 0.18], [0.66, 0.70, 0.36], m.along * 0.5 + (1.0 - m.across.abs()) * 0.3 + (m.id - 0.5) * 0.3);
                solid(if joint { scale(c, 0.7) } else { c }, 0.5, 0.72)
            } else if let Some(m) = stalks(u, v, 9, 0.45, 0.98, 0.26, 0.020, s ^ 1) {
                solid(mix3([0.20, 0.36, 0.14], [0.52, 0.68, 0.32], m.along * 0.7 + m.id * 0.2), 0.4, 0.76)
            } else {
                clear([0.38, 0.52, 0.24])
            }
        }
        tex_layer::FLORA_FOREST_FERN => {
            // Arching fronds lined with leaflets.
            let mut found = None;
            for i in 0..7 {
                let h = |k: i32| hash_tile(i, k, 64, s);
                let side = (i as f32 - 3.0) / 3.0;
                let reach = 0.44 * side + (h(1) - 0.5) * 0.10;
                let top = 0.92 - side.abs() * 0.34 - h(2) * 0.10;
                let up = 1.0 - v;
                // Solve the arch by its rise: x follows t, y follows sin(t).
                let t = (up / top).clamp(0.0, 1.0).asin() / (PI * 0.5);
                let x = 0.5 + reach * t.powf(1.25);
                if up > top {
                    continue;
                }
                let leaflet = 0.55 + 0.45 * ((t * 15.0 + h(3)) * TAU).sin();
                let half = 0.014 + 0.090 * (t * PI).sin().max(0.0).powf(0.8) * leaflet.max(0.12);
                let across = (u - x) / half;
                if across.abs() < 1.0 {
                    found = Some((t, across, h(4)));
                }
            }
            match found {
                Some((t, across, id)) => {
                    let mid = 1.0 - smooth(0.0, 0.3, across.abs());
                    solid(mix3([0.11, 0.27, 0.10], [0.47, 0.70, 0.28], t * 0.55 + id * 0.25 + mid * 0.22), 0.5 + mid * 0.2, 0.74)
                }
                None => clear([0.26, 0.46, 0.18]),
            }
        }
        tex_layer::FLORA_WILDFLOWER_GOLD | tex_layer::FLORA_WILDFLOWER_BLUE | tex_layer::FLORA_WILDFLOWER_CORAL => {
            let (inner, outer, petals): (Rgb, Rgb, f32) = match layer {
                tex_layer::FLORA_WILDFLOWER_GOLD => ([0.93, 0.56, 0.08], [1.0, 0.91, 0.36], 8.0),
                tex_layer::FLORA_WILDFLOWER_BLUE => ([0.27, 0.38, 0.86], [0.64, 0.82, 1.0], 5.0),
                _ => ([0.86, 0.22, 0.32], [1.0, 0.68, 0.62], 6.0),
            };
            for (i, (hx, hy, size)) in [(0.50, 0.21, 0.155), (0.23, 0.42, 0.118), (0.77, 0.37, 0.128)].into_iter().enumerate() {
                let (ex, ey) = (u - hx, (v - hy) * 1.12);
                let r = (ex * ex + ey * ey).sqrt() / size;
                let lobe = ((ey.atan2(ex) * petals * 0.5 + i as f32).cos().abs()).powf(0.6);
                if r < 0.26 {
                    return Some(solid(mix3([0.98, 0.82, 0.32], [0.70, 0.40, 0.10], r * 3.0), 0.95, 0.8));
                }
                if r < 0.55 + lobe * 0.45 {
                    return Some(solid(mix3(inner, outer, smooth(0.2, 0.95, r) * 0.9 + (lobe - 0.5) * 0.2), 0.8 - r * 0.2, 0.66));
                }
                let stem_x = 0.5 + (hx - 0.5) * ((1.0 - v) / (1.0 - hy)).clamp(0.0, 1.0).powf(1.4);
                if v > hy && (u - stem_x).abs() < 0.013 {
                    return Some(solid([0.28, 0.48, 0.18], 0.5, 0.76));
                }
            }
            match stalks(u, v, 9, 0.22, 0.52, 0.20, 0.030, s) {
                Some(m) => solid(mix3([0.17, 0.33, 0.11], [0.52, 0.72, 0.31], m.along * 0.7 + m.id * 0.25), 0.45, 0.76),
                None => clear([0.36, 0.52, 0.22]),
            }
        }
        _ => return None,
    })
}
