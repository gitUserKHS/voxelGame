//! The Sun Garden. Four open gates make the approach independent of rotation.
use super::{hash64, BoxWriter, TerrainGenerator};
use crate::world::block::block_id::*;

pub(super) fn fits(gen: &TerrainGenerator, x: i32, y: i32, z: i32) -> bool {
    [
        (17, 0),
        (-17, 0),
        (0, 17),
        (0, -17),
        (12, 12),
        (-12, 12),
        (12, -12),
        (-12, -12),
    ]
    .into_iter()
    .all(|(dx, dz)| gen.surface_height(x + dx, z + dz).abs_diff(y) <= 6)
}

pub(super) fn build(w: &mut BoxWriter<'_>, seed: u64) {
    let (leaves, flower) = match (seed >> 30) % 3 {
        0 => (AUTUMN_LEAVES_GOLD, WILDFLOWER_CORAL),
        1 => (CHERRY_LEAVES, WILDFLOWER_BLUE),
        _ => (CHERRY_LEAVES, WILDFLOWER_GOLD),
    };
    // Two concentric terraces and four stepped garden paths. Use the same
    // world-relative sample for each column even when stamping across sections.
    for z in -19_i32..=19 {
        for x in -19_i32..=19 {
            let r2 = x * x + z * z;
            let noise = hash64(seed ^ ((z + 19) * 43 + x + 19) as u64);
            let axis = x.abs().min(z.abs());
            if r2 > 320 + (noise % 42) as i32 && (axis > 2 || r2 > 365) {
                continue;
            }
            let level = if r2 <= 15 * 15 {
                0
            } else if r2 <= 17 * 17 {
                -1
            } else {
                -2
            };
            let path = axis <= 1 || (65..=85).contains(&r2);
            let ground = if path {
                if axis == 0 && (x + z) % 4 == 0 {
                    SUN_TILE
                } else {
                    LIMESTONE
                }
            } else if (122..=146).contains(&r2) {
                MOSS_BRICK
            } else {
                GRASS
            };
            w.fill(x, -10, z, x, level - 1, z, MOSS_BRICK);
            w.set(x, level, z, ground);
            w.fill(x, level + 1, z, x, if r2 <= 146 { 18 } else { 8 }, z, AIR);
            if ground == GRASS {
                match noise % 9 {
                    0 | 1 => w.set(x, level + 1, z, flower),
                    2 => w.set(x, level + 1, z, WILDFLOWER_CORAL),
                    3 if (170..=204).contains(&r2) => w.set(x, level + 1, z, LEAVES),
                    _ => {}
                }
            }
            if r2 > 146 {
                continue;
            }
            // Ribbed glass hemisphere on a vertical drum. The shell is thick
            // enough to close every axial step at the crown.
            for y in 1_i32..=17 {
                let d = r2 + (y - 5).max(0).pow(2);
                if d < 122 || (y <= 4 && axis <= 1) {
                    continue;
                }
                if d > 146 {
                    break;
                }
                let diagonal = x.abs().abs_diff(z.abs()) <= 1;
                let rib = axis == 0 || diagonal || (y <= 5 && axis == 2);
                let id = if y >= 16 || (y == 5 && rib) {
                    SUN_TILE
                } else if y == 5 || y == 14 {
                    LIMESTONE
                } else if rib {
                    RUNE_WOOD
                } else if y == 1 {
                    MOSS_BRICK
                } else if y > 5 {
                    TIDEGLASS
                } else {
                    CLEAR_GLASS
                };
                w.set(x, y, z, id);
            }
        }
    }
    // Tie the arch segments together where the upper shell steps inward.
    for side in [-1, 1] {
        for (y, inner, outer) in [(9, 10, 11), (11, 9, 10), (12, 8, 9), (13, 7, 8), (15, 4, 6)] {
            for i in inner..=outer {
                w.set(side * i, y, 0, RUNE_WOOD);
                w.set(0, y, side * i, RUNE_WOOD);
            }
        }
    }
    w.fill(-1, 17, -1, 1, 17, 1, LIMESTONE);
    w.set(0, 18, 0, GLOW_CRYSTAL);
    for (x, z) in [
        (15, 2),
        (15, -2),
        (-15, 2),
        (-15, -2),
        (2, 15),
        (-2, 15),
        (2, -15),
        (-2, -15),
    ] {
        w.fill(x, 0, z, x, 2, z, RUNE_WOOD);
        w.set(x, 3, z, AMBER_LANTERN);
    }
    // The sun tiles under the soil are functional heat beds.
    for side in [-1, 1] {
        for x in 3_i32..=7 {
            for z in 2..=6 {
                let x: i32 = x * side;
                let d = (x.abs() - 5_i32).pow(2) + (z - 4_i32).pow(2);
                if d > 5 {
                    continue;
                }
                w.set(x, -1, z, if d == 0 { CLAY } else { SUN_TILE });
                w.set(x, 0, z, if d == 0 { WATER } else { GARDEN_SOIL });
                w.set(
                    x,
                    1,
                    z,
                    match d {
                        0 => AIR,
                        1 => SUNGRAIN_SEEDLING,
                        2 => SUNGRAIN_GREEN,
                        _ => SUNGRAIN_RIPE,
                    },
                );
            }
        }
        w.set(side * 5, 0, 7, SUN_TILE);
        w.set(
            side * 5,
            1,
            7,
            if side == 1 { HERB_CAULDRON } else { WORKBENCH },
        );
    }
    // Umbrella crown, lateral branches and hanging amber lights.
    for (cx, cy, cz, r) in [
        (0, 12, -3, 4),
        (-4, 10, -3, 3),
        (4, 10, -3, 3),
        (0, 10, 1, 3),
    ] {
        for dy in -1..=2 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz + 3 * dy * dy <= r * r + 1 {
                        w.set(cx + dx, cy + dy, cz + dz, leaves);
                    }
                }
            }
        }
    }
    w.fill(-1, 1, -5, 1, 9, -3, CHERRY_LOG);
    for side in [-1, 1] {
        for step in 2..=5 {
            w.fill(
                step * side,
                3 + step,
                -4,
                step * side,
                4 + step,
                -4,
                CHERRY_LOG,
            );
        }
        w.fill(side * 5, 6, -4, side * 5, 8, -4, RUNE_WOOD);
        w.set(side * 5, 5, -4, AMBER_LANTERN);
        w.set(side * 2, 8, 1, AMBER_LANTERN);
    }
    // A climbable tree house tucked under the canopy.
    w.fill(-3, 5, -6, 3, 5, -1, OAK_PLANKS);
    w.fill(-2, 6, -2, 2, 8, -1, AIR);
    for side in [-1, 1] {
        w.fill(3 * side, 6, -6, 3 * side, 6, -1, OAK_PLANKS);
        w.set(3 * side, 7, -1, AMBER_LANTERN);
        w.set(3 * side, 4, -1, BLOOMING_VINE);
    }
    w.fill(0, 1, -2, 0, 6, -2, LADDER);
    w.set(2, 5, -2, PRISM_TILE);
    w.set(2, 6, -2, TREASURE_CHEST);
}
