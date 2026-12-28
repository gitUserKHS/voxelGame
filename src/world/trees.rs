use crate::world::block::{block_id, is_water};
use crate::world::terrain::{hash64, Biome, TerrainGenerator};
use crate::world::types::{
    floor_div, BlockId, Section, SectionCoord, SECTION_SIZE, SEA_LEVEL, SECTION_SIZE_I32,
    WORLD_MAX_Y, WORLD_MIN_Y,
};

pub(crate) const TREE_REACH: i32 = 13;
const TREE_HEIGHT: i32 = 24;

#[inline]
fn cell_rand(seed: u64, cx: i32, cz: i32, salt: u64) -> f64 {
    let h = hash64(
        seed ^ salt
            ^ hash64(cx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
            ^ (hash64(cz as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f) << 1),
    );
    ((h >> 11) as f64) * (1.0 / 9007199254740992.0)
}

#[inline]
fn set_wood(section: &mut Section, wx: i32, wy: i32, wz: i32, ox: i32, oy: i32, oz: i32, id: BlockId) {
    if wx < ox
        || wx >= ox + SECTION_SIZE_I32
        || wy < oy
        || wy >= oy + SECTION_SIZE_I32
        || wz < oz
        || wz >= oz + SECTION_SIZE_I32
        || !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&wy)
    {
        return;
    }
    let lx = (wx - ox) as usize;
    let ly = (wy - oy) as usize;
    let lz = (wz - oz) as usize;
    let cur = section.get(lx, ly, lz);
    if cur == block_id::AIR
        || cur == block_id::WATER
        || cur == block_id::LEAVES
        || cur == block_id::PINE_LEAVES
        || cur == block_id::BIRCH_LEAVES
        || cur == block_id::CHERRY_LEAVES
        || cur == block_id::AUTUMN_LEAVES_RED
        || cur == block_id::AUTUMN_LEAVES_GOLD
        || cur == block_id::ACACIA_LEAVES
        || cur == block_id::PALM_LEAVES
    {
        section.set(lx, ly, lz, id);
    }
}

#[inline]
fn set_leaf_or_air(section: &mut Section, wx: i32, wy: i32, wz: i32, ox: i32, oy: i32, oz: i32, id: BlockId) {
    if wx < ox
        || wx >= ox + SECTION_SIZE_I32
        || wy < oy
        || wy >= oy + SECTION_SIZE_I32
        || wz < oz
        || wz >= oz + SECTION_SIZE_I32
        || !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&wy)
    {
        return;
    }
    let lx = (wx - ox) as usize;
    let ly = (wy - oy) as usize;
    let lz = (wz - oz) as usize;
    let cur = section.get(lx, ly, lz);
    if cur == block_id::AIR || cur == block_id::WATER {
        section.set(lx, ly, lz, id);
    }
}

#[inline]
fn set_prop(section: &mut Section, wx: i32, wy: i32, wz: i32, ox: i32, oy: i32, oz: i32, id: BlockId) {
    if wx < ox
        || wx >= ox + SECTION_SIZE_I32
        || wy < oy
        || wy >= oy + SECTION_SIZE_I32
        || wz < oz
        || wz >= oz + SECTION_SIZE_I32
        || !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&wy)
    {
        return;
    }
    let lx = (wx - ox) as usize;
    let ly = (wy - oy) as usize;
    let lz = (wz - oz) as usize;
    let cur = section.get(lx, ly, lz);
    if cur == block_id::AIR || cur == block_id::WATER {
        section.set(lx, ly, lz, id);
    }
}

fn fill_ellipsoid_canopy(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    cx: f64,
    cy: f64,
    cz: f64,
    rx: f64,
    ry: f64,
    rz: f64,
    leaf: BlockId,
    alt_leaf: Option<BlockId>,
    density: f64,
) {
    let min_x = (cx - rx).floor() as i32;
    let max_x = (cx + rx).ceil() as i32;
    let min_y = (cy - ry).floor() as i32;
    let max_y = (cy + ry).ceil() as i32;
    let min_z = (cz - rz).floor() as i32;
    let max_z = (cz + rz).ceil() as i32;

    if max_x < ox
        || min_x >= ox + SECTION_SIZE_I32
        || max_y < oy
        || min_y >= oy + SECTION_SIZE_I32
        || max_z < oz
        || min_z >= oz + SECTION_SIZE_I32
    {
        return;
    }

    let x0 = min_x.max(ox);
    let x1 = max_x.min(ox + SECTION_SIZE_I32 - 1);
    let y0 = min_y.max(oy);
    let y1 = max_y.min(oy + SECTION_SIZE_I32 - 1);
    let z0 = min_z.max(oz);
    let z1 = max_z.min(oz + SECTION_SIZE_I32 - 1);

    for wy in y0..=y1 {
        let dy = (wy as f64 - cy) / ry.max(0.5);
        for wz in z0..=z1 {
            let dz = (wz as f64 - cz) / rz.max(0.5);
            for wx in x0..=x1 {
                let dx = (wx as f64 - cx) / rx.max(0.5);
                let dist = dx * dx + dy * dy + dz * dz;
                if dist > 1.05 {
                    continue;
                }
                let jitter = cell_rand(seed, wx ^ wy, wz, 701);
                let edge_keep = if dist > 0.72 { jitter < density * 0.75 } else { jitter < density };
                if edge_keep {
                    let chosen = match alt_leaf {
                        // The second colour turns whole boughs on the sunny upper side, not single blocks.
                        Some(alt) if dy * 0.7 + dx * 0.5 - dz * 0.35 + (cell_rand(seed, floor_div(wx, 2), floor_div(wz, 2), 709) - 0.5) * 0.5 > 0.42 => alt,
                        _ => leaf,
                    };
                    set_leaf_or_air(section, wx, wy, wz, ox, oy, oz, chosen);
                }
            }
        }
    }
}

fn grow_grand_oak(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
    large: bool,
) {
    let height = if large {
        7 + (cell_rand(seed, cx, cz, 801) * 5.0) as i32
    } else {
        5 + (cell_rand(seed, cx, cz, 801) * 3.0) as i32
    };
    let lean_x = (cell_rand(seed, cx, cz, 803) - 0.5) * 1.4;
    let lean_z = (cell_rand(seed, cx, cz, 805) - 0.5) * 1.4;

    if large {
        // Flared natural root buttresses at base
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if cell_rand(seed, cx + dx, cz + dz, 807) > 0.35 {
                set_wood(section, rx + dx, ry, rz + dz, ox, oy, oz, block_id::LOG);
                set_wood(section, rx + dx, ry + 1, rz + dz, ox, oy, oz, block_id::LOG);
            }
        }
    }

    let mut top_x = rx as f64;
    let mut top_z = rz as f64;
    for dy in -2..=height {
        let t = (dy.max(0) as f64 / height as f64).clamp(0.0, 1.0);
        let wx = (rx as f64 + lean_x * t * t).round() as i32;
        let wz = (rz as f64 + lean_z * t * t).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, block_id::LOG);
        if large && dy <= height / 2 && cell_rand(seed, cx, cz, 809) > 0.4 {
            set_wood(section, wx + 1, ry + dy, wz, ox, oy, oz, block_id::LOG);
        }
        top_x = wx as f64;
        top_z = wz as f64;
    }

    // 3 to 5 angled spreading limbs carrying layered cloud-like canopy crowns
    let branches = if large { 5 } else { 3 };
    let base_angle = cell_rand(seed, cx, cz, 811) * std::f64::consts::TAU;
    for b in 0..branches {
        let ang = base_angle + (b as f64) * (std::f64::consts::TAU / branches as f64)
            + (cell_rand(seed, cx + b, cz, 813) - 0.5) * 0.55;
        let start_y = ry + height - 2 - (b % 2);
        let len = if large { 4.2 } else { 3.2 };
        for s in 1..=3 {
            let frac = s as f64 / 3.0;
            let bx = (top_x + ang.cos() * len * frac).round() as i32;
            let by = start_y + (s / 2);
            let bz = (top_z + ang.sin() * len * frac).round() as i32;
            set_wood(section, bx, by, bz, ox, oy, oz, block_id::LOG);
        }
        let ex = top_x + ang.cos() * len;
        let ey = start_y as f64 + 1.9;
        let ez = top_z + ang.sin() * len;
        fill_ellipsoid_canopy(
            section,
            seed ^ (b as u64).wrapping_mul(19),
            ox,
            oy,
            oz,
            ex,
            ey,
            ez,
            if large { 3.4 } else { 2.8 },
            if large { 1.85 } else { 1.55 },
            if large { 3.4 } else { 2.8 },
            block_id::LEAVES,
            None,
            0.88,
        );
    }

    // Crown center lobe
    fill_ellipsoid_canopy(
        section,
        seed ^ 0xA5,
        ox,
        oy,
        oz,
        top_x,
        (ry + height + 1) as f64,
        top_z,
        if large { 3.5 } else { 2.9 },
        1.85,
        if large { 3.5 } else { 2.9 },
        block_id::LEAVES,
        None,
        0.90,
    );
}

fn grow_birch(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let height = 7 + (cell_rand(seed, cx, cz, 821) * 5.0) as i32;
    let sway_x = (cell_rand(seed, cx, cz, 823) - 0.5) * 1.1;
    let sway_z = (cell_rand(seed, cx, cz, 825) - 0.5) * 1.1;
    let mut tx = rx as f64;
    let mut tz = rz as f64;

    for dy in -2..=height {
        let t = (dy.max(0) as f64 / height as f64).clamp(0.0, 1.0);
        let wx = (rx as f64 + sway_x * t).round() as i32;
        let wz = (rz as f64 + sway_z * t).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, block_id::BIRCH_LOG);
        tx = wx as f64;
        tz = wz as f64;
    }

    // Slender feathery vertical crown
    fill_ellipsoid_canopy(
        section,
        seed ^ 0xB1,
        ox,
        oy,
        oz,
        tx,
        (ry + height) as f64,
        tz,
        2.3,
        3.2,
        2.3,
        block_id::BIRCH_LEAVES,
        None,
        0.84,
    );
    fill_ellipsoid_canopy(
        section,
        seed ^ 0xB2,
        ox,
        oy,
        oz,
        tx + sway_x * 0.4,
        (ry + height - 2) as f64,
        tz + sway_z * 0.4,
        2.5,
        1.8,
        2.5,
        block_id::BIRCH_LEAVES,
        None,
        0.78,
    );
}

fn grow_cherry_blossom(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let height = 6 + (cell_rand(seed, cx, cz, 831) * 3.0) as i32;
    let bend_ang = cell_rand(seed, cx, cz, 833) * std::f64::consts::TAU;
    let mut tx = rx as f64;
    let mut tz = rz as f64;

    for dy in -2..=height {
        let curve = ((dy.max(0) as f64 / height as f64).clamp(0.0, 1.0)).powf(1.5) * 1.6;
        let wx = (rx as f64 + bend_ang.cos() * curve).round() as i32;
        let wz = (rz as f64 + bend_ang.sin() * curve).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, block_id::CHERRY_LOG);
        tx = wx as f64;
        tz = wz as f64;
    }

    // Graceful spreading sakura boughs
    for b in 0..3 {
        let ang = bend_ang + (b as f64 - 1.0) * 1.85;
        let len = 3.5;
        for s in 1..=3 {
            let f = s as f64 / 3.0;
            let bx = (tx + ang.cos() * len * f).round() as i32;
            let by = ry + height + (s / 2);
            let bz = (tz + ang.sin() * len * f).round() as i32;
            set_wood(section, bx, by, bz, ox, oy, oz, block_id::CHERRY_LOG);
        }
        let ex = tx + ang.cos() * len;
        let ey = (ry + height + 1) as f64;
        let ez = tz + ang.sin() * len;
        fill_ellipsoid_canopy(
            section,
            seed ^ (b as u64).wrapping_mul(37),
            ox,
            oy,
            oz,
            ex,
            ey,
            ez,
            3.7,
            1.55,
            3.7,
            block_id::CHERRY_LEAVES,
            None,
            0.90,
        );

        // Weeping blossom tendrils around outer rim
        for t_idx in 0..5 {
            let tang = ang + (t_idx as f64 - 2.0) * 0.55;
            let px = (ex + tang.cos() * 2.4).round() as i32;
            let pz = (ez + tang.sin() * 2.4).round() as i32;
            let drop = 1 + (cell_rand(seed, px, pz, 839) * 2.4) as i32;
            for d in 0..drop {
                set_leaf_or_air(section, px, ry + height - d, pz, ox, oy, oz, block_id::CHERRY_LEAVES);
            }
        }
    }

    fill_ellipsoid_canopy(
        section,
        seed ^ 0xC9,
        ox,
        oy,
        oz,
        tx,
        (ry + height + 2) as f64,
        tz,
        2.9,
        1.8,
        2.9,
        block_id::CHERRY_LEAVES,
        None,
        0.92,
    );
}

fn grow_autumn_tree(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let variant = cell_rand(seed, cx, cz, 841);
    let (log, primary, secondary) = if variant < 0.42 {
        (block_id::LOG, block_id::AUTUMN_LEAVES_RED, Some(block_id::AUTUMN_LEAVES_GOLD))
    } else if variant < 0.80 {
        (block_id::BIRCH_LOG, block_id::AUTUMN_LEAVES_GOLD, None)
    } else {
        (block_id::LOG, block_id::AUTUMN_LEAVES_GOLD, Some(block_id::AUTUMN_LEAVES_RED))
    };

    let height = 6 + (cell_rand(seed, cx, cz, 843) * 4.0) as i32;
    let lean_x = (cell_rand(seed, cx, cz, 845) - 0.5) * 1.2;
    let lean_z = (cell_rand(seed, cx, cz, 847) - 0.5) * 1.2;
    let mut tx = rx as f64;
    let mut tz = rz as f64;
    for dy in -2..=height {
        let t = (dy.max(0) as f64 / height as f64).clamp(0.0, 1.0);
        let wx = (rx as f64 + lean_x * t).round() as i32;
        let wz = (rz as f64 + lean_z * t).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, log);
        tx = wx as f64;
        tz = wz as f64;
    }

    for b in 0..3 {
        let ang = cell_rand(seed, cx + b, cz, 849) * std::f64::consts::TAU;
        let ex = tx + ang.cos() * 2.6;
        let ey = (ry + height - 1 + (b % 2)) as f64;
        let ez = tz + ang.sin() * 2.6;
        fill_ellipsoid_canopy(
            section,
            seed ^ (b as u64).wrapping_mul(29),
            ox,
            oy,
            oz,
            ex,
            ey,
            ez,
            3.3,
            1.8,
            3.3,
            primary,
            secondary,
            0.88,
        );
    }
    fill_ellipsoid_canopy(
        section,
        seed ^ 0xAA,
        ox,
        oy,
        oz,
        tx,
        (ry + height + 1) as f64,
        tz,
        3.2,
        2.0,
        3.2,
        primary,
        secondary,
        0.90,
    );
}

fn grow_alpine_spruce(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
    snow_dusted: bool,
) {
    let height = 11 + (cell_rand(seed, cx, cz, 851) * 6.0) as i32;
    for dy in -2..=height {
        set_wood(section, rx, ry + dy, rz, ox, oy, oz, block_id::PINE_LOG);
    }

    // Tiered drooping needle whorls tapering upward to a crisp tip
    let whorl_start = 3;
    for dy in whorl_start..=(height + 2) {
        let progress = (dy - whorl_start) as f64 / (height + 2 - whorl_start).max(1) as f64;
        let tier_wave = ((dy - whorl_start) % 2 == 0) as i32;
        let max_r = ((1.0 - progress) * 3.8 + 0.6 + tier_wave as f64 * 0.7).round() as i32;
        if dy > height {
            set_leaf_or_air(section, rx, ry + dy, rz, ox, oy, oz, block_id::PINE_LEAVES);
            if snow_dusted && dy == height + 2 {
                set_prop(section, rx, ry + dy + 1, rz, ox, oy, oz, block_id::SNOW);
            }
            continue;
        }
        if dy % 2 == 1 && dy < height - 1 {
            // Alternate narrower gap layers for authentic layered pine silhouette
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if max_r >= 2 {
                    set_leaf_or_air(section, rx + dx, ry + dy, rz + dz, ox, oy, oz, block_id::PINE_LEAVES);
                }
            }
            continue;
        }
        for dz in -max_r..=max_r {
            for dx in -max_r..=max_r {
                let d2 = dx * dx + dz * dz;
                let star = (dx == 0 || dz == 0 || dx.abs() == dz.abs()) as i32;
                if d2 <= max_r * max_r + star
                    && cell_rand(seed, rx + dx, rz + dz, 857_u64.wrapping_add(dy as u64)) > 0.08
                {
                    set_leaf_or_air(section, rx + dx, ry + dy, rz + dz, ox, oy, oz, block_id::PINE_LEAVES);
                    if snow_dusted && d2 >= (max_r - 1).max(1) * (max_r - 1).max(1) && dy >= height / 2 {
                        if cell_rand(seed, rx + dx, rz + dz, 859_u64.wrapping_add(dy as u64)) > 0.45 {
                            set_prop(section, rx + dx, ry + dy + 1, rz + dz, ox, oy, oz, block_id::SNOW);
                        }
                    }
                }
            }
        }
    }
}

fn grow_savanna_acacia(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let trunk_h = 4 + (cell_rand(seed, cx, cz, 861) * 3.0) as i32;
    let main_ang = cell_rand(seed, cx, cz, 863) * std::f64::consts::TAU;
    let mut tx = rx as f64;
    let mut tz = rz as f64;
    for dy in -2..=trunk_h {
        let lean = ((dy.max(0) as f64 / trunk_h as f64).clamp(0.0, 1.0)) * 1.8;
        let wx = (rx as f64 + main_ang.cos() * lean).round() as i32;
        let wz = (rz as f64 + main_ang.sin() * lean).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, block_id::ACACIA_LOG);
        tx = wx as f64;
        tz = wz as f64;
    }

    // Two wide flat umbrella forks
    for f_idx in 0..2 {
        let ang = main_ang + (if f_idx == 0 { 0.85 } else { -1.25 });
        let arm_len = 2.8 + f_idx as f64 * 0.6;
        let arm_h = 2 + (f_idx as i32);
        let mut ax = tx;
        let mut az = tz;
        for s in 1..=arm_h {
            let frac = s as f64 / arm_h as f64;
            let wx = (tx + ang.cos() * arm_len * frac).round() as i32;
            let wz = (tz + ang.sin() * arm_len * frac).round() as i32;
            set_wood(section, wx, ry + trunk_h + s, wz, ox, oy, oz, block_id::ACACIA_LOG);
            ax = wx as f64;
            az = wz as f64;
        }
        let cy = (ry + trunk_h + arm_h) as f64;
        fill_ellipsoid_canopy(
            section,
            seed ^ (f_idx as u64).wrapping_mul(43),
            ox,
            oy,
            oz,
            ax,
            cy,
            az,
            3.6,
            1.15,
            3.6,
            block_id::ACACIA_LEAVES,
            None,
            0.90,
        );
    }
}

fn grow_misty_willow(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let height = 5 + (cell_rand(seed, cx, cz, 871) * 3.0) as i32;
    for dy in -2..=height {
        set_wood(section, rx, ry + dy, rz, ox, oy, oz, block_id::LOG);
    }
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        set_wood(section, rx + dx, ry + 1, rz + dz, ox, oy, oz, block_id::MOSS_BLOCK);
    }
    fill_ellipsoid_canopy(
        section,
        seed ^ 0x77,
        ox,
        oy,
        oz,
        rx as f64,
        (ry + height + 1) as f64,
        rz as f64,
        4.0,
        2.1,
        4.0,
        block_id::LEAVES,
        None,
        0.90,
    );
    // Hanging willow leaf curtains along perimeter
    for a in 0..10 {
        let ang = (a as f64 / 10.0) * std::f64::consts::TAU + cell_rand(seed, cx + a, cz, 873) * 0.4;
        let rad = 3.2 + cell_rand(seed, cx, cz + a, 875) * 0.8;
        let px = (rx as f64 + ang.cos() * rad).round() as i32;
        let pz = (rz as f64 + ang.sin() * rad).round() as i32;
        let curtain = 2 + (cell_rand(seed, px, pz, 877) * 3.2) as i32;
        for d in 0..curtain {
            set_leaf_or_air(section, px, ry + height - d, pz, ox, oy, oz, block_id::LEAVES);
        }
    }
}

fn grow_palm(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let height = 6 + (cell_rand(seed, cx, cz, 881) * 4.0) as i32;
    let lean_ang = cell_rand(seed, cx, cz, 883) * std::f64::consts::TAU;
    let mut tx = rx as f64;
    let mut tz = rz as f64;

    for dy in -2..=height {
        let t = (dy.max(0) as f64 / height as f64).clamp(0.0, 1.0);
        let curve = t * t * 2.2;
        let wx = (rx as f64 + lean_ang.cos() * curve).round() as i32;
        let wz = (rz as f64 + lean_ang.sin() * curve).round() as i32;
        set_wood(section, wx, ry + dy, wz, ox, oy, oz, block_id::PALM_LOG);
        tx = wx as f64;
        tz = wz as f64;
    }

    let crown_y = ry + height;
    set_leaf_or_air(section, tx.round() as i32, crown_y + 1, tz.round() as i32, ox, oy, oz, block_id::PALM_LEAVES);

    // 5 gracefully drooping arched tropical fronds
    for f in 0..5 {
        let ang = lean_ang + (f as f64) * (std::f64::consts::TAU / 5.0);
        for step in 1..=4 {
            let droop = match step {
                1 | 2 => 1,
                3 => 0,
                _ => -1,
            };
            let fx = (tx + ang.cos() * step as f64).round() as i32;
            let fz = (tz + ang.sin() * step as f64).round() as i32;
            set_leaf_or_air(section, fx, crown_y + droop, fz, ox, oy, oz, block_id::PALM_LEAVES);
            if step <= 3 {
                set_leaf_or_air(section, fx + 1, crown_y + droop, fz, ox, oy, oz, block_id::PALM_LEAVES);
            }
        }
    }
}

fn grow_branching_cactus(
    section: &mut Section,
    seed: u64,
    ox: i32,
    oy: i32,
    oz: i32,
    rx: i32,
    ry: i32,
    rz: i32,
    cx: i32,
    cz: i32,
) {
    let h = 3 + (cell_rand(seed, cx, cz, 891) * 3.0) as i32;
    for dy in 1..=h {
        set_prop(section, rx, ry + dy, rz, ox, oy, oz, block_id::CACTUS);
    }
    if h >= 4 && cell_rand(seed, cx, cz, 893) > 0.42 {
        let arm_dir = [(1, 0), (-1, 0), (0, 1), (0, -1)][(cell_rand(seed, cx, cz, 895) * 4.0) as usize & 3];
        let ay = ry + 2 + (h / 4);
        set_prop(section, rx + arm_dir.0, ay, rz + arm_dir.1, ox, oy, oz, block_id::CACTUS);
        set_prop(section, rx + arm_dir.0, ay + 1, rz + arm_dir.1, ox, oy, oz, block_id::CACTUS);
    }
}

pub fn populate_section_features(
    gen: &TerrainGenerator,
    section: &mut Section,
    ox: i32,
    oy: i32,
    oz: i32,
    reserved: &impl Fn(i32, i32, i32) -> bool,
) {
    let seed = gen.seed();

    // Candidate bounds include branches, dangling leaves, and the snow above the crown.
    let min_tx = floor_div(ox - TREE_REACH, 10);
    let max_tx = floor_div(ox + SECTION_SIZE_I32 - 1 + TREE_REACH, 10);
    let min_tz = floor_div(oz - TREE_REACH, 10);
    let max_tz = floor_div(oz + SECTION_SIZE_I32 - 1 + TREE_REACH, 10);

    for cz in min_tz..=max_tz {
        for cx in min_tx..=max_tx {
            let rx = cx * 10 + (cell_rand(seed, cx, cz, 601) * 10.0) as i32;
            let rz = cz * 10 + (cell_rand(seed, cx, cz, 607) * 10.0) as i32;
            let roll = cell_rand(seed, cx, cz, 613);
            if roll >= 0.56 || !root_reaches_section(rx, rz, ox, oz) {
                continue;
            }
            let col = gen.generated_column(rx, rz);
            let ry = gen.overworld_surface(rx, rz, col);
            let biome = col.biome;

            if oy > ry + TREE_HEIGHT || oy + SECTION_SIZE_I32 <= ry - 3 || reserved(rx, ry, rz) {
                continue;
            }
            if ry <= SEA_LEVEL - 3 || (col.water_level > SEA_LEVEL && ry <= col.water_level) || col.molten {
                continue;
            }

            // Slope & overhang guard so tree bases anchor cleanly and never float off cliffs
            let h_xp = gen.surface_height(rx + 2, rz);
            let h_xm = gen.surface_height(rx - 2, rz);
            let h_zp = gen.surface_height(rx, rz + 2);
            let h_zm = gen.surface_height(rx, rz - 2);
            let min_h = ry.min(h_xp).min(h_xm).min(h_zp).min(h_zm);
            let max_h = ry.max(h_xp).max(h_xm).max(h_zp).max(h_zm);
            if max_h - min_h > 3 || col.overhang_strength > 0.24 {
                continue;
            }

            let style = cell_rand(seed, cx, cz, 617);

            match biome {
                Biome::Meadow => {
                    if roll < 0.08 && ry >= SEA_LEVEL + 1 {
                        grow_grand_oak(section, seed, ox, oy, oz, rx, ry, rz, cx, cz, style > 0.65);
                    }
                }
                Biome::OakBirchForest => {
                    if roll < 0.56 && ry >= SEA_LEVEL + 1 {
                        if style < 0.40 {
                            grow_birch(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                        } else {
                            grow_grand_oak(section, seed, ox, oy, oz, rx, ry, rz, cx, cz, style > 0.72);
                        }
                    }
                }
                Biome::CherryHills => {
                    if roll < 0.34 && ry >= SEA_LEVEL + 1 {
                        grow_cherry_blossom(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::AutumnGrove => {
                    if roll < 0.48 && ry >= SEA_LEVEL + 1 {
                        grow_autumn_tree(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::AlpineTaiga => {
                    if roll < 0.42 && ry >= SEA_LEVEL + 1 {
                        grow_alpine_spruce(section, seed, ox, oy, oz, rx, ry, rz, cx, cz, ry > 128);
                    }
                }
                Biome::SnowyPeaks => {
                    if roll < 0.14 && ry >= SEA_LEVEL + 1 && ry < 168 {
                        grow_alpine_spruce(section, seed, ox, oy, oz, rx, ry, rz, cx, cz, true);
                    }
                }
                Biome::Savanna => {
                    if roll < 0.14 && ry >= SEA_LEVEL + 1 {
                        grow_savanna_acacia(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::Swamp => {
                    if roll < 0.28 && ry >= SEA_LEVEL - 2 {
                        grow_misty_willow(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::Beach | Biome::TropicalLagoon => {
                    if roll < 0.12 && col.chill < 0.2 && ry >= SEA_LEVEL + 1 && ry <= SEA_LEVEL + 5 {
                        grow_palm(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::Desert => {
                    if col.river_distance < 0.08 && ry >= SEA_LEVEL && ry <= SEA_LEVEL + 4 && roll < 0.36 {
                        grow_palm(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    } else if roll < 0.18 && ry >= SEA_LEVEL + 2 {
                        grow_branching_cactus(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
                    }
                }
                Biome::Ocean | Biome::Badlands | Biome::VolcanicCoast => {}
            }
        }
    }

    // 2. Natural details: mossy boulders, fallen logs, and underwater coral clusters across 9x9 cells
    let min_px = floor_div(ox - 5, 9);
    let max_px = floor_div(ox + SECTION_SIZE_I32 + 5, 9);
    let min_pz = floor_div(oz - 5, 9);
    let max_pz = floor_div(oz + SECTION_SIZE_I32 + 5, 9);

    for cz in min_pz..=max_pz {
        for cx in min_px..=max_px {
            let rx = cx * 9 + (cell_rand(seed, cx, cz, 901) * 9.0) as i32;
            let rz = cz * 9 + (cell_rand(seed, cx, cz, 907) * 9.0) as i32;
            let col = gen.generated_column(rx, rz);
            let ry = gen.overworld_surface(rx, rz, col);
            if oy > ry + 6 || oy + SECTION_SIZE_I32 < ry - 2 || reserved(rx, ry, rz) {
                continue;
            }
            let roll = cell_rand(seed, cx, cz, 911);

            if col.biome == Biome::TropicalLagoon && ry <= SEA_LEVEL - 2 && ry >= SEA_LEVEL - 10 && roll < 0.45 {
                let coral = if cell_rand(seed, cx, cz, 913) > 0.5 {
                    block_id::CORAL_WARM
                } else {
                    block_id::CORAL_TEAL
                };
                for dy in 1..=3 {
                    set_prop(section, rx, ry + dy, rz, ox, oy, oz, coral);
                }
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if cell_rand(seed, cx + dx, cz + dz, 919) > 0.4 {
                        set_prop(section, rx + dx, ry + 2, rz + dz, ox, oy, oz, coral);
                    }
                }
                continue;
            }

            if ry <= col.water_level + 1 || col.molten {
                continue;
            }

            match col.biome {
                Biome::OakBirchForest | Biome::AutumnGrove | Biome::AlpineTaiga | Biome::CherryHills => {
                    if roll < 0.14 {
                        // Mossy woodland boulder
                        for dz in -1..=1 {
                            for dx in -1..=1 {
                                if dx * dx + dz * dz <= 1 || cell_rand(seed, rx + dx, rz + dz, 923) > 0.45 {
                                    let b = if cell_rand(seed, rx + dx, rz + dz, 927) > 0.42 {
                                        block_id::COBBLESTONE
                                    } else {
                                        block_id::MOSS_BLOCK
                                    };
                                    set_prop(section, rx + dx, ry + 1, rz + dz, ox, oy, oz, b);
                                }
                            }
                        }
                        set_prop(section, rx, ry + 2, rz, ox, oy, oz, block_id::MOSS_BLOCK);
                    } else if roll < 0.24 {
                        // Pick a fully supported run once for all sections that the log crosses.
                        let directions = if cell_rand(seed, cx, cz, 931) > 0.5 {
                            [(1, 0), (0, 1), (-1, 0), (0, -1)]
                        } else {
                            [(0, 1), (1, 0), (0, -1), (-1, 0)]
                        };
                        let Some(dir) = directions.into_iter().find(|&(dx, dz)| {
                            (1..4).all(|step| {
                                let x = rx + dx * step;
                                let z = rz + dz * step;
                                gen.surface_height(x, z) == ry && !reserved(x, ry, z)
                            })
                        }) else { continue };
                        let log_id = if col.biome == Biome::AlpineTaiga {
                            block_id::PINE_LOG
                        } else {
                            block_id::LOG
                        };
                        for step in 0..4 {
                            let wx = rx + dir.0 * step;
                            let wz = rz + dir.1 * step;
                            set_prop(section, wx, ry + 1, wz, ox, oy, oz, log_id);
                            if step == 1 || step == 2 {
                                set_prop(section, wx, ry + 2, wz, ox, oy, oz, block_id::MOSS_BLOCK);
                            }
                        }
                    }
                }
                Biome::VolcanicCoast => {
                    if roll < 0.20 {
                        // Basalt sea stack spire
                        let h = 2 + (cell_rand(seed, cx, cz, 941) * 3.0) as i32;
                        for dy in 1..=h {
                            set_prop(section, rx, ry + dy, rz, ox, oy, oz, block_id::BASALT);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Populates lush cherry blossom, silverleaf, and birch groves atop Aether Isles floating islands.
pub fn populate_aether_features(
    gen: &TerrainGenerator,
    section: &mut Section,
    ox: i32,
    oy: i32,
    oz: i32,
    reserved: &impl Fn(i32, i32, i32) -> bool,
) {
    let seed = gen.seed() ^ 0xAE74;
    let min_tx = floor_div(ox - TREE_REACH, 12);
    let max_tx = floor_div(ox + SECTION_SIZE_I32 - 1 + TREE_REACH, 12);
    let min_tz = floor_div(oz - TREE_REACH, 12);
    let max_tz = floor_div(oz + SECTION_SIZE_I32 - 1 + TREE_REACH, 12);

    for cz in min_tz..=max_tz {
        for cx in min_tx..=max_tx {
            let rx = cx * 12 + (cell_rand(seed, cx, cz, 601) * 12.0) as i32;
            let rz = cz * 12 + (cell_rand(seed, cx, cz, 607) * 12.0) as i32;
            if cell_rand(seed, cx, cz, 613) >= 0.34 || !root_reaches_section(rx, rz, ox, oz) {
                continue;
            }
            let island = gen.fbm2(rx as f64 / 170.0, rz as f64 / 170.0, 911, 3);
            if island <= 0.14 {
                continue;
            }
            let Some(ry) = gen.aether_surface(rx, rz) else { continue };
            if oy > ry + TREE_HEIGHT || oy + SECTION_SIZE_I32 <= ry - 3 || reserved(rx, ry, rz) {
                continue;
            }
            let variant = cell_rand(seed, cx, cz, 617);
            if variant < 0.45 {
                grow_cherry_blossom(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
            } else if variant < 0.78 {
                grow_birch(section, seed, ox, oy, oz, rx, ry, rz, cx, cz);
            } else {
                grow_grand_oak(section, seed, ox, oy, oz, rx, ry, rz, cx, cz, false);
            }
        }
    }
}

fn root_reaches_section(x: i32, z: i32, ox: i32, oz: i32) -> bool {
    (ox - TREE_REACH..ox + SECTION_SIZE_I32 + TREE_REACH).contains(&x)
        && (oz - TREE_REACH..oz + SECTION_SIZE_I32 + TREE_REACH).contains(&z)
}

/// Stamps real breakable/support-checked flora voxels into a terrain section (Overworld or AetherIsles).
pub fn populate_section_flora(
    gen: &TerrainGenerator,
    section: &mut Section,
    coord: SectionCoord,
    aether: bool,
) {
    let ox = coord.x * SECTION_SIZE_I32;
    let oy = coord.y * SECTION_SIZE_I32;
    let oz = coord.z * SECTION_SIZE_I32;
    let col_data = if aether { None } else { Some(gen.column_chunk(coord.x, coord.z)) };

    for z in 0..SECTION_SIZE {
        let wz = oz + z as i32;
        for x in 0..SECTION_SIZE {
            let wx = ox + x as i32;
            let patch_h = hash64(
                ((wx >> 3) as u32 as u64).wrapping_mul(0xbf58476d1ce4e5b9)
                    ^ ((wz >> 3) as u32 as u64).wrapping_mul(0x94d049bb133111eb),
            );
            let patch = ((patch_h >> 12) & 0xFF) as f32 / 255.0;

            for y in 0..SECTION_SIZE {
                let wy = oy + y as i32;
                let cur = section.get(x, y, z);
                if cur != block_id::AIR && cur != block_id::WATER {
                    continue;
                }
                let below = if y > 0 {
                    section.get(x, y - 1, z)
                } else if let Some(cd) = &col_data {
                    let col = cd.get(x + 1, z + 1);
                    if gen.preset().grand() {
                        let slope = (cd.get(x, z + 1).surface - cd.get(x + 2, z + 1).surface).abs()
                            .max((cd.get(x + 1, z).surface - cd.get(x + 1, z + 2).surface).abs()) as f64 * 0.5;
                        if oy - 1 == col.surface && col.overhang_strength <= 0.06 {
                            gen.ground_block(&col, slope, true, wx, oy - 1, wz)
                        } else {
                            block_id::AIR
                        }
                    } else if oy - 1 == col.surface && col.overhang_strength <= 0.06
                        && (cd.get(x, z + 1).surface - cd.get(x + 2, z + 1).surface).abs() < 4
                        && (cd.get(x + 1, z).surface - cd.get(x + 1, z + 2).surface).abs() < 4
                    {
                        match col.biome {
                            Biome::Savanna => block_id::SAVANNA_GRASS,
                            Biome::Desert if oy - 1 <= SEA_LEVEL + 2 && col.river_distance < 0.08 => {
                                block_id::GRASS
                            }
                            Biome::Desert | Biome::Beach | Biome::TropicalLagoon => block_id::SAND,
                            Biome::Swamp => block_id::MUD,
                            Biome::Badlands => block_id::TERRACOTTA_RED,
                            Biome::SnowyPeaks | Biome::VolcanicCoast => block_id::AIR,
                            Biome::AlpineTaiga if oy - 1 > 134 => block_id::AIR,
                            _ if oy - 1 > 158 => block_id::AIR,
                            _ => block_id::GRASS,
                        }
                    } else {
                        block_id::AIR
                    }
                } else {
                    block_id::AIR
                };
                if below == block_id::AIR {
                    continue;
                }

                let h = hash64(
                    (wx as u32 as u64).wrapping_mul(0x9e3779b185ebca87)
                        ^ (wz as u32 as u64).wrapping_mul(0xc2b2ae3d27d4eb4f)
                        ^ ((wy - 1) as u32 as u64).wrapping_mul(0x165667b19e3779f9),
                );
                let roll = ((h >> 16) & 0xFFFF) as f32 / 65535.0;

                if aether {
                    if cur == block_id::AIR
                        && (below == block_id::GRASS || below == block_id::MOSS_BLOCK)
                    {
                        if roll < 0.09 {
                            let id = if roll < 0.035 {
                                block_id::PETAL_CARPET
                            } else if patch > 0.55 {
                                block_id::WILDFLOWER_BLUE
                            } else {
                                block_id::TALL_GRASS
                            };
                            section.set(x, y, z, id);
                        }
                    }
                    continue;
                }

                // 1. Floating lily pads atop calm shallow swamp/mud ponds
                if cur == block_id::AIR && is_water(below) && roll < 0.045 {
                    let shallow_mud = (2..=4).any(|d| {
                        y >= d && {
                            let b = section.get(x, y - d, z);
                            b == block_id::MUD || b == block_id::MOSS_BLOCK
                        }
                    }) || col_data
                        .as_ref()
                        .is_some_and(|cd| cd.get(x + 1, z + 1).biome == Biome::Swamp);
                    if shallow_mud {
                        section.set(x, y, z, block_id::LILY_PAD);
                        continue;
                    }
                }

                // 2. Underwater kelp in sandy/coral lagoon beds (requires water space above)
                if cur == block_id::WATER
                    && y + 1 < SECTION_SIZE
                    && is_water(section.get(x, y + 1, z))
                    && matches!(
                        below,
                        block_id::SAND
                            | block_id::GRAVEL
                            | block_id::CLAY
                            | block_id::CORAL_WARM
                            | block_id::CORAL_TEAL
                            | block_id::KELP
                    )
                    && ((below == block_id::KELP && roll < 0.45) || (below != block_id::KELP && roll < 0.095))
                {
                    section.set(x, y, z, block_id::KELP);
                    continue;
                }

                if cur != block_id::AIR
                    || !matches!(
                        below,
                        block_id::GRASS | block_id::SAVANNA_GRASS | block_id::MUD | block_id::FOREST_FLOOR | block_id::RED_SAND
                            | block_id::MOSS_BLOCK | block_id::SAND | block_id::TERRACOTTA_RED
                            | block_id::TERRACOTTA_OCHRE
                    )
                {
                    continue;
                }

                // Check canopy overhead within this section for seasonal petals or shaded forest ferns/mushrooms
                let mut under_seasonal = false;
                let mut under_shade = false;
                let max_dy = (SECTION_SIZE - 1 - y).min(10);
                for dy in 2..=max_dy {
                    let b = section.get(x, y + dy, z);
                    if matches!(
                        b,
                        block_id::CHERRY_LEAVES
                            | block_id::AUTUMN_LEAVES_RED
                            | block_id::AUTUMN_LEAVES_GOLD
                    ) {
                        under_seasonal = true;
                        under_shade = true;
                        break;
                    } else if matches!(
                        b,
                        block_id::LEAVES
                            | block_id::PINE_LEAVES
                            | block_id::BIRCH_LEAVES
                            | block_id::ACACIA_LEAVES
                    ) {
                        under_shade = true;
                        break;
                    }
                }

                let flora = if under_seasonal && below == block_id::GRASS && roll < 0.16 {
                    Some(block_id::PETAL_CARPET)
                } else if below == block_id::MUD || below == block_id::MOSS_BLOCK {
                    if roll < 0.14 {
                        Some(block_id::REED)
                    } else if roll < 0.24 {
                        Some(block_id::FOREST_FERN)
                    } else if roll < 0.28 && under_shade {
                        Some(block_id::MUSHROOM)
                    } else {
                        None
                    }
                } else if below == block_id::SAVANNA_GRASS {
                    if roll < 0.28 {
                        Some(block_id::SAVANNA_TALL_GRASS)
                    } else {
                        None
                    }
                } else if matches!(
                    below,
                    block_id::SAND | block_id::RED_SAND | block_id::TERRACOTTA_RED | block_id::TERRACOTTA_OCHRE
                ) {
                    if roll < 0.024 {
                        Some(block_id::DRY_SHRUB)
                    } else {
                        None
                    }
                } else if below == block_id::FOREST_FLOOR {
                    if under_seasonal && roll < 0.12 {
                        Some(block_id::PETAL_CARPET)
                    } else if roll < 0.13 {
                        Some(block_id::FOREST_FERN)
                    } else if roll < 0.15 {
                        Some(block_id::MUSHROOM)
                    } else {
                        None
                    }
                } else if below == block_id::GRASS {
                    if under_shade && roll < 0.045 {
                        Some(block_id::MUSHROOM)
                    } else if under_shade && roll < 0.16 {
                        Some(block_id::FOREST_FERN)
                    } else if roll < 0.22 {
                        Some(block_id::TALL_GRASS)
                    } else if roll < 0.30 && patch > 0.48 {
                        if patch < 0.66 {
                            Some(block_id::WILDFLOWER_GOLD)
                        } else if patch < 0.83 {
                            Some(block_id::WILDFLOWER_BLUE)
                        } else {
                            Some(block_id::WILDFLOWER_CORAL)
                        }
                    } else if roll < 0.33 {
                        Some(block_id::FOREST_FERN)
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(fid) = flora {
                    section.set(x, y, z, fid);
                }
            }
        }
    }
}
