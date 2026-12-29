use crate::game::drops::DroppedStack;
use crate::game::entities::EntityVertex;
use crate::game::items::{self, item, ItemId};
use crate::world::rail::{is_booster, is_rail};
use crate::world::block::{block_id, is_bucket, is_flora, BlockDefinition, BlockRegistry};
use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ItemVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub uv: [f32; 2],
    pub layer: u32,
}

#[derive(Default)]
pub struct ItemMesh {
    pub vertices: Vec<ItemVertex>,
    pub indices: Vec<u32>,
}

pub struct HeldView {
    pub item: ItemId,
    pub bob_phase: f32,
    pub bob_amount: f32,
    pub swing: f32,
    pub guard: bool,
}

/// Boxes the held-item buffers have room for, the four of the arm included.
pub const HELD_BOXES: usize = 64;
/// Texture layer value telling `held_item.wgsl` that a part gives off its own light.
const GLOW_LAYER: u32 = u32::MAX - 1;
/// Blade and tip of the dawn blade.
const DAWN_GLOW: [[u8; 3]; 2] = [[255, 186, 82], [255, 242, 184]];

/// Plate and trim colours of iron or diamond armor.
fn armor_colors(iron: bool) -> ([u8; 3], [u8; 3]) {
    if iron { ([188, 188, 186], [226, 224, 220]) } else { ([70, 196, 206], [160, 242, 246]) }
}

#[derive(Clone, Copy)]
struct Part {
    center: Vec3,
    half: Vec3,
    color: [u8; 3],
}

fn parts(id: ItemId, blocks: &BlockRegistry, mut add: impl FnMut(Part, Option<&BlockDefinition>)) {
    let mut piece = |center: [f32; 3], half: [f32; 3], color| {
        add(
            Part {
                center: center.into(),
                half: half.into(),
                color,
            },
            None,
        );
    };
    let wood = [130, 78, 45];
    let steel = [169, 189, 192];
    let edge = [211, 227, 223];
    match id {
        item::HOE | item::PICKAXE | item::AXE | item::IRON_AXE | item::DIAMOND_AXE | item::STONE_PICKAXE | item::IRON_PICKAXE | item::DIAMOND_PICKAXE => {
            piece([0.0, -0.12, 0.0], [0.07, 0.43, 0.07], wood);
            piece([0.0, -0.39, 0.0], [0.088, 0.13, 0.085], [94, 61, 47]);
            match id {
                item::HOE => {
                    piece([0.12, 0.28, 0.0], [0.23, 0.065, 0.092], steel);
                    piece([0.34, 0.18, 0.0], [0.075, 0.16, 0.077], edge);
                }
                item::AXE | item::IRON_AXE | item::DIAMOND_AXE => {
                    let (head, tip) = match id {
                        item::IRON_AXE => ([196, 192, 186], [240, 238, 234]),
                        item::DIAMOND_AXE => ([76, 196, 206], [160, 246, 250]),
                        _ => (steel, edge),
                    };
                    piece([0.15, 0.22, 0.0], [0.14, 0.14, 0.084], head);
                    piece([0.30, 0.25, 0.0], [0.082, 0.21, 0.071], tip);
                }
                _ => {
                    let (head, tip) = match id {
                        item::STONE_PICKAXE => ([128, 133, 138], [168, 172, 176]),
                        item::IRON_PICKAXE => ([196, 192, 186], [236, 233, 228]),
                        item::DIAMOND_PICKAXE => ([76, 196, 206], [150, 244, 248]),
                        _ => ([183, 132, 76], [220, 169, 98]),
                    };
                    piece([0.0, 0.29, 0.0], [0.31, 0.07, 0.075], head);
                    piece([-0.33, 0.20, 0.0], [0.065, 0.14, 0.070], tip);
                    piece([0.33, 0.20, 0.0], [0.065, 0.14, 0.070], tip);
                }
            }
        }
        item::SWORD | item::IRON_SWORD | item::DIAMOND_SWORD | item::DAWN_BLADE => {
            let (blade, tip) = match id {
                item::IRON_SWORD => ([214, 212, 208], [242, 240, 236]),
                item::DIAMOND_SWORD => ([84, 204, 214], [160, 246, 250]),
                item::DAWN_BLADE => (DAWN_GLOW[0], DAWN_GLOW[1]),
                _ => (steel, edge),
            };
            piece([0.0, -0.45, 0.0], [0.065, 0.19, 0.063], wood);
            piece([0.0, -0.63, 0.0], [0.094, 0.045, 0.080], [141, 104, 66]);
            piece([0.0, -0.25, 0.0], [0.22, 0.048, 0.075], [179, 143, 80]);
            piece([0.0, 0.07, 0.0], [0.11, 0.28, 0.044], blade);
            piece([0.0, 0.39, 0.0], [0.082, 0.084, 0.036], tip);
            piece([0.0, 0.49, 0.0], [0.05, 0.056, 0.026], tip);
        }
        item::COAL => {
            piece([0.0, -0.04, 0.0], [0.22, 0.17, 0.19], [38, 37, 41]);
            piece([0.13, 0.12, 0.05], [0.14, 0.12, 0.13], [56, 54, 60]);
            piece([-0.14, 0.08, -0.06], [0.12, 0.11, 0.12], [28, 27, 31]);
        }
        item::IRON_INGOT | item::COPPER_INGOT | item::GOLD_INGOT => {
            let (base, shine) = match id {
                item::COPPER_INGOT => ([186, 98, 56], [232, 150, 104]),
                item::GOLD_INGOT => ([222, 168, 46], [255, 222, 112]),
                _ => ([176, 170, 164], [228, 224, 218]),
            };
            piece([0.0, -0.06, 0.0], [0.34, 0.10, 0.17], base);
            piece([0.0, 0.07, 0.0], [0.27, 0.05, 0.12], shine);
        }
        item::DIAMOND => {
            piece([0.0, 0.10, 0.0], [0.24, 0.08, 0.24], [140, 238, 244]);
            piece([0.0, -0.04, 0.0], [0.17, 0.08, 0.17], [92, 214, 224]);
            piece([0.0, -0.15, 0.0], [0.08, 0.06, 0.08], [64, 180, 196]);
            piece([0.0, 0.19, 0.0], [0.15, 0.025, 0.15], [210, 252, 255]);
        }
        item::RAW_MEAT | item::COOKED_MEAT => {
            let (flesh, fat) = if id == item::RAW_MEAT {
                ([200, 82, 84], [240, 198, 186])
            } else {
                ([150, 78, 40], [206, 140, 78])
            };
            piece([-0.05, 0.0, 0.0], [0.26, 0.15, 0.16], flesh);
            piece([0.02, 0.12, 0.0], [0.20, 0.05, 0.13], fat);
            piece([0.30, -0.02, 0.0], [0.12, 0.045, 0.045], [238, 232, 214]);
            piece([0.41, -0.02, 0.0], [0.04, 0.07, 0.07], [238, 232, 214]);
        }
        item::DUSK_SHARD => {
            piece([0.0, 0.02, 0.0], [0.08, 0.30, 0.08], [126, 98, 204]);
            piece([0.14, -0.08, 0.03], [0.06, 0.20, 0.06], [94, 70, 168]);
            piece([-0.13, -0.10, -0.02], [0.05, 0.17, 0.05], [160, 132, 236]);
        }
        item::RECALL_CHARM => {
            piece([0.0, 0.0, 0.0], [0.24, 0.30, 0.05], [214, 160, 60]);
            piece([0.0, 0.0, 0.04], [0.17, 0.23, 0.03], [246, 206, 108]);
            piece([0.0, 0.03, 0.08], [0.075, 0.075, 0.03], [136, 104, 222]);
            piece([0.0, 0.36, 0.0], [0.05, 0.06, 0.03], [196, 146, 54]);
        }
        item::STEEL_PLATE => {
            piece([0.0, 0.0, 0.0], [0.30, 0.03, 0.22], [150, 160, 172]);
            piece([0.0, 0.035, 0.0], [0.26, 0.01, 0.18], [196, 204, 214]);
        }
        item::MICROCHIP => {
            piece([0.0, 0.0, 0.0], [0.20, 0.03, 0.20], [40, 110, 70]);
            piece([0.0, 0.04, 0.0], [0.10, 0.02, 0.10], [30, 30, 34]);
            for i in -2..=2 {
                let o = i as f32 * 0.07;
                piece([o, 0.0, 0.23], [0.015, 0.012, 0.04], [214, 180, 90]);
                piece([o, 0.0, -0.23], [0.015, 0.012, 0.04], [214, 180, 90]);
            }
        }
        item::BATTERY => {
            piece([0.0, 0.0, 0.0], [0.11, 0.22, 0.11], [70, 110, 200]);
            piece([0.0, 0.10, 0.0], [0.115, 0.05, 0.115], [220, 220, 226]);
            piece([0.0, 0.26, 0.0], [0.04, 0.04, 0.04], [200, 170, 90]);
        }
        item::ROBOT_CORE => {
            piece([0.0, 0.0, 0.0], [0.18, 0.18, 0.18], [220, 226, 236]);
            piece([0.0, 0.0, 0.17], [0.10, 0.10, 0.03], [80, 200, 255]);
            piece([0.0, 0.22, 0.0], [0.02, 0.08, 0.02], [150, 160, 172]);
        }
        item::GLASS_VIAL..=item::POTION_STONESKIN => {
            // A round flask with a neck and cork; the liquid shows the potion's colour.
            let liquid = items::EQUIPMENT_AND_RESOURCES.iter().find(|d| d.id == id).map_or([200, 226, 236], |d| d.color);
            let glass = [208, 226, 236];
            if id == item::GLASS_VIAL {
                piece([0.0, -0.06, 0.0], [0.15, 0.14, 0.15], glass);
            } else {
                piece([0.0, -0.08, 0.0], [0.15, 0.12, 0.15], liquid);
                piece([0.0, 0.06, 0.0], [0.13, 0.03, 0.13], glass);
            }
            piece([0.0, 0.14, 0.0], [0.055, 0.07, 0.055], glass);
            piece([0.0, 0.23, 0.0], [0.045, 0.03, 0.045], [150, 104, 62]);
        }
        item::GLIDER => {
            // A pair of feathered wings on a leather harness.
            piece([0.0, 0.02, 0.0], [0.05, 0.20, 0.05], [130, 78, 45]);
            for side in [-1.0_f32, 1.0] {
                for (x, y, h, c) in [(0.10, 0.10, 0.20, [96, 178, 220]), (0.21, 0.14, 0.27, [126, 198, 232]),
                    (0.32, 0.12, 0.26, [170, 218, 240]), (0.42, 0.06, 0.20, [236, 240, 244])]
                {
                    piece([side * x, y - h * 0.5 + 0.12, 0.0], [0.06, h, 0.025], c);
                }
                piece([side * 0.25, 0.27, 0.01], [0.21, 0.035, 0.035], [70, 132, 178]);
            }
        }
        item::THORN => {
            piece([0.0, -0.18, 0.0], [0.09, 0.14, 0.09], [120, 146, 76]);
            piece([0.02, 0.06, 0.0], [0.06, 0.14, 0.06], [172, 196, 120]);
            piece([0.05, 0.26, 0.0], [0.03, 0.10, 0.03], [226, 236, 190]);
        }
        item::SPORE_DUST => {
            for (x, y, z, r) in [(0.0, -0.10, 0.0, 0.20), (0.16, 0.04, 0.05, 0.11), (-0.15, 0.03, -0.04, 0.12), (0.02, 0.16, 0.03, 0.09)] {
                piece([x, y, z], [r, r * 0.8, r], [196, 120, 210]);
            }
            piece([0.05, 0.02, 0.20], [0.05, 0.05, 0.03], [250, 214, 120]);
        }
        item::CAVE_SILK => {
            piece([0.0, 0.0, 0.0], [0.20, 0.20, 0.10], [214, 222, 232]);
            piece([0.0, 0.0, 0.0], [0.24, 0.05, 0.13], [246, 250, 255]);
            piece([0.0, 0.0, 0.0], [0.05, 0.24, 0.13], [234, 240, 248]);
        }
        item::FEATHER => {
            piece([0.0, 0.0, 0.0], [0.018, 0.42, 0.018], [206, 190, 158]);
            piece([0.05, 0.10, 0.0], [0.07, 0.26, 0.012], [246, 242, 232]);
            piece([-0.05, 0.14, 0.0], [0.05, 0.22, 0.012], [226, 220, 206]);
        }
        item::DUSK_HEART => {
            piece([-0.10, 0.08, 0.0], [0.12, 0.12, 0.10], [168, 46, 190]);
            piece([0.10, 0.08, 0.0], [0.12, 0.12, 0.10], [206, 70, 220]);
            piece([0.0, -0.06, 0.0], [0.17, 0.09, 0.10], [186, 56, 204]);
            piece([0.0, -0.19, 0.0], [0.08, 0.06, 0.08], [140, 36, 164]);
            piece([-0.06, 0.12, 0.10], [0.05, 0.05, 0.02], [255, 190, 250]);
        }
        item::FIREWORK => {
            piece([0.0, -0.22, 0.0], [0.02, 0.28, 0.02], [150, 110, 70]);
            piece([0.0, 0.10, 0.0], [0.10, 0.20, 0.10], [226, 60, 72]);
            piece([0.0, 0.10, 0.0], [0.105, 0.04, 0.105], [255, 226, 140]);
            piece([0.0, 0.34, 0.0], [0.06, 0.06, 0.06], [255, 206, 90]);
        }
        item::BUILD_ROD => {
            piece([0.0, -0.10, 0.0], [0.04, 0.40, 0.04], [54, 66, 84]);
            piece([0.0, 0.34, 0.0], [0.13, 0.13, 0.13], [70, 190, 240]);
            piece([0.0, 0.34, 0.0], [0.16, 0.03, 0.16], [226, 246, 255]);
            piece([0.0, 0.34, 0.0], [0.03, 0.17, 0.17], [226, 246, 255]);
        }
        item::BOW => {
            // Curved limbs as stacked segments, a grip and a taut string.
            for (y, x) in [(0.48, 0.02), (0.36, 0.09), (0.22, 0.14), (0.08, 0.16), (-0.08, 0.16), (-0.22, 0.14), (-0.36, 0.09), (-0.48, 0.02)] {
                piece([x, y, 0.0], [0.05, 0.075, 0.05], [150, 98, 52]);
            }
            piece([0.17, 0.0, 0.0], [0.065, 0.10, 0.065], [96, 62, 40]);
            piece([-0.03, 0.0, 0.0], [0.012, 0.50, 0.012], [236, 230, 214]);
        }
        item::ARROW => {
            piece([0.0, 0.0, 0.0], [0.025, 0.40, 0.025], [150, 110, 70]);
            piece([0.0, 0.43, 0.0], [0.06, 0.06, 0.035], [180, 182, 186]);
            piece([0.0, -0.36, 0.0], [0.08, 0.08, 0.012], [238, 236, 228]);
        }
        item::SPYGLASS => {
            piece([0.0, -0.10, 0.0], [0.085, 0.30, 0.085], [196, 132, 70]);
            piece([0.0, 0.26, 0.0], [0.11, 0.10, 0.11], [214, 164, 84]);
            piece([0.0, -0.42, 0.0], [0.065, 0.05, 0.065], [120, 84, 52]);
            piece([0.0, 0.37, 0.0], [0.07, 0.012, 0.07], [150, 210, 236]);
        }
        item::EXPLORER_COMPASS => {
            piece([0.0, 0.0, 0.0], [0.27, 0.27, 0.06], [150, 154, 160]);
            piece([0.0, 0.0, 0.05], [0.21, 0.21, 0.02], [232, 226, 206]);
            piece([0.0, 0.09, 0.075], [0.035, 0.11, 0.012], [208, 56, 50]);
            piece([0.0, -0.09, 0.075], [0.035, 0.11, 0.012], [74, 84, 96]);
        }
        item::BUILDER_WAND => {
            piece([0.0, -0.10, 0.0], [0.045, 0.42, 0.045], [130, 78, 45]);
            piece([0.0, 0.38, 0.0], [0.11, 0.11, 0.11], [246, 206, 96]);
            piece([0.0, 0.38, 0.0], [0.07, 0.15, 0.07], [255, 238, 168]);
        }
        item::IRON_HELMET | item::DIAMOND_HELMET => {
            let (base, trim) = armor_colors(id == item::IRON_HELMET);
            piece([0.0, 0.14, 0.0], [0.27, 0.10, 0.25], base);
            piece([0.0, 0.26, 0.0], [0.19, 0.04, 0.18], base);
            piece([-0.23, -0.08, 0.0], [0.05, 0.16, 0.25], base);
            piece([0.23, -0.08, 0.0], [0.05, 0.16, 0.25], base);
            piece([0.0, 0.05, 0.26], [0.27, 0.035, 0.03], trim);
            piece([0.0, -0.04, 0.26], [0.035, 0.10, 0.03], trim);
        }
        item::IRON_LEGGINGS | item::DIAMOND_LEGGINGS => {
            let (base, trim) = armor_colors(id == item::IRON_LEGGINGS);
            piece([0.0, 0.26, 0.0], [0.25, 0.08, 0.12], base);
            piece([0.0, 0.33, 0.0], [0.26, 0.03, 0.13], trim);
            for x in [-0.14, 0.14] {
                piece([x, -0.10, 0.0], [0.105, 0.30, 0.11], base);
                piece([x, -0.06, 0.11], [0.075, 0.06, 0.03], trim);
            }
        }
        item::IRON_BOOTS | item::DIAMOND_BOOTS => {
            let (base, trim) = armor_colors(id == item::IRON_BOOTS);
            for x in [-0.17, 0.17] {
                piece([x, 0.02, -0.03], [0.11, 0.22, 0.12], base);
                piece([x, -0.16, 0.10], [0.115, 0.07, 0.24], base);
                piece([x, 0.23, -0.03], [0.125, 0.035, 0.135], trim);
            }
        }
        item::IRON_ARMOR | item::DIAMOND_ARMOR => {
            let (base, trim) = armor_colors(id == item::IRON_ARMOR);
            piece([0.0, -0.02, 0.0], [0.24, 0.30, 0.11], base);
            piece([-0.30, 0.17, 0.0], [0.09, 0.12, 0.10], base);
            piece([0.30, 0.17, 0.0], [0.09, 0.12, 0.10], base);
            piece([0.0, 0.24, 0.07], [0.10, 0.05, 0.05], trim);
            piece([0.0, -0.10, 0.10], [0.17, 0.03, 0.03], trim);
        }
        item::APPLE | item::GOLDEN_APPLE => {
            let (skin, shine) = if id == item::APPLE {
                ([200, 42, 40], [240, 96, 84])
            } else {
                ([236, 182, 46], [255, 230, 126])
            };
            piece([0.0, -0.04, 0.0], [0.24, 0.22, 0.24], skin);
            piece([-0.08, 0.06, 0.12], [0.08, 0.08, 0.04], shine);
            piece([0.0, 0.24, 0.0], [0.025, 0.07, 0.025], [96, 62, 36]);
            piece([0.08, 0.27, 0.0], [0.07, 0.03, 0.04], [92, 164, 70]);
        }
        item::FISHING_ROD => {
            piece([0.0, 0.0, 0.0], [0.03, 0.50, 0.03], [164, 112, 62]);
            piece([0.0, -0.30, 0.0], [0.05, 0.10, 0.05], [96, 62, 40]);
            piece([0.09, -0.18, 0.0], [0.06, 0.06, 0.04], [140, 142, 148]);
            piece([0.10, 0.10, 0.0], [0.006, 0.38, 0.006], [230, 230, 222]);
            piece([0.10, -0.30, 0.0], [0.045, 0.045, 0.045], [210, 48, 40]);
        }
        item::RAW_FISH | item::COOKED_FISH => {
            let (body, belly) = if id == item::RAW_FISH {
                ([108, 152, 186], [200, 214, 224])
            } else {
                ([186, 124, 66], [222, 168, 102])
            };
            piece([0.0, 0.0, 0.0], [0.28, 0.12, 0.08], body);
            piece([0.0, -0.07, 0.0], [0.22, 0.05, 0.075], belly);
            piece([-0.36, 0.0, 0.0], [0.08, 0.12, 0.03], body);
            piece([0.20, 0.04, 0.085], [0.025, 0.025, 0.01], [20, 20, 24]);
        }
        item::GRAIN | item::SEED => {
            let (height, spread) = if id == item::SEED {
                (0.18, 0.27)
            } else {
                (0.56, 0.16)
            };
            for n in -1..=1 {
                let x = n as f32 * spread;
                piece(
                    [x, -0.08, 0.0],
                    [0.033, height * 0.54, 0.042],
                    [151, 116, 45],
                );
                piece(
                    [x + 0.02, height * 0.42, 0.0],
                    [0.076, 0.12, 0.066],
                    [235, 176, 62],
                );
                if id == item::GRAIN {
                    piece(
                        [x - 0.053, height * 0.28, 0.052],
                        [0.058, 0.11, 0.024],
                        [207, 141, 43],
                    );
                }
            }
        }
        item::RATION => {
            piece([0.0, -0.09, 0.0], [0.31, 0.14, 0.17], [174, 90, 43]);
            piece([0.0, 0.06, 0.0], [0.28, 0.091, 0.15], [228, 158, 74]);
            for x in [-0.15, 0.03, 0.20] {
                piece([x, 0.15, 0.01], [0.018, 0.014, 0.094], [247, 191, 106]);
            }
        }
        item::FLEECE => {
            piece([0.0, 0.0, 0.0], [0.26, 0.19, 0.18], [236, 216, 176]);
            piece([0.12, 0.15, 0.04], [0.16, 0.12, 0.16], [251, 234, 200]);
            piece([-0.16, 0.10, -0.03], [0.15, 0.13, 0.15], [249, 226, 190]);
        }
        item::TOKEN => {
            piece([0.0, 0.0, 0.0], [0.25, 0.22, 0.075], [185, 106, 37]);
            piece([0.0, 0.0, 0.015], [0.197, 0.28, 0.075], [240, 169, 53]);
            piece([0.0, 0.0, 0.095], [0.070, 0.11, 0.022], [255, 217, 113]);
        }
        id if is_bucket(id) => {
            piece([0.0, -0.11, 0.0], [0.25, 0.23, 0.24], [136, 153, 162]);
            piece([0.0, 0.13, 0.0], [0.28, 0.036, 0.265], [191, 205, 209]);
            let fill = match id {
                block_id::BUCKET_WATER => [65, 156, 204],
                block_id::BUCKET_LAVA => [252, 112, 42],
                _ => [71, 92, 103],
            };
            piece([0.0, 0.165, 0.0], [0.22, 0.009, 0.207], fill);
            for x in [-0.243, 0.243] {
                piece([x, 0.26, 0.0], [0.025, 0.105, 0.023], steel);
            }
            piece([0.0, 0.35, 0.0], [0.247, 0.027, 0.024], steel);
        }
        block_id::BEDROLL => {
            let linen = [248, 236, 205];
            piece([0.0, -0.06, 0.0], [0.48, 0.036, 0.245], wood);
            piece([0.0, 0.0, 0.0], [0.46, 0.032, 0.23], linen);
            piece([0.105, 0.06, 0.0], [0.36, 0.043, 0.24], [196, 57, 49]);
            piece([-0.35, 0.079, 0.0], [0.088, 0.05, 0.19], linen);
            piece([-0.467, 0.06, 0.0], [0.022, 0.105, 0.24], wood);
            for x in [-0.42, 0.42] {
                for z in [-0.19, 0.19] {
                    piece([x, -0.137, z], [0.038, 0.044, 0.038], wood);
                }
            }
        }
        // Rails are shown standing up so their shape reads at a glance.
        id if is_rail(id) => {
            let booster = is_booster(id);
            for y in [-0.34, -0.115, 0.115, 0.34] {
                piece([0.0, y, 0.0], [0.38, 0.055, 0.035], wood);
            }
            let (bed, top) = if booster { ([176, 122, 36], [246, 196, 78]) } else { ([112, 120, 130], [206, 214, 222]) };
            for x in [-0.23, 0.23] {
                piece([x, 0.0, 0.05], [0.055, 0.46, 0.02], bed);
                piece([x, 0.0, 0.085], [0.032, 0.46, 0.03], top);
            }
            if booster {
                piece([0.0, 0.0, 0.05], [0.05, 0.46, 0.022], [150, 84, 214]);
                for y in [-0.23, 0.0, 0.23] {
                    piece([0.0, y, 0.055], [0.13, 0.035, 0.026], [206, 150, 255]);
                }
            }
        }
        item::CURVED_RAIL => {
            let at = |r: f32, k: f32| {
                let (s, c) = (k * std::f32::consts::FRAC_PI_2).sin_cos();
                (0.44 - r * c, -0.44 + r * s)
            };
            for k in [0.12, 0.5, 0.88] {
                for i in 0..5 {
                    let (x, y) = at(0.20 + 0.155 * i as f32, k);
                    piece([x, y, 0.0], [0.082, 0.082, 0.035], wood);
                }
            }
            for (r, n) in [(0.29, 6), (0.75, 13)] {
                for i in 0..n {
                    let (x, y) = at(r, i as f32 / (n - 1) as f32);
                    piece([x, y, 0.07], [0.046, 0.046, 0.04], [196, 204, 214]);
                }
            }
        }
        item::MINE_CART => {
            piece([0.0, 0.02, 0.0], [0.42, 0.20, 0.27], [74, 86, 98]);
            piece([0.0, 0.03, 0.275], [0.35, 0.12, 0.012], [106, 120, 134]);
            piece([0.0, 0.23, 0.0], [0.47, 0.035, 0.31], [184, 194, 204]);
            piece([0.0, 0.262, 0.0], [0.38, 0.006, 0.23], [58, 38, 28]);
            piece([0.0, -0.20, 0.0], [0.45, 0.04, 0.24], [52, 58, 66]);
            for x in [-0.25, 0.25] {
                piece([x, 0.02, 0.29], [0.03, 0.20, 0.016], [206, 146, 58]);
                for z in [-0.24, 0.24] {
                    piece([x, -0.29, z], [0.10, 0.10, 0.045], [62, 68, 76]);
                    piece([x, -0.29, z * 1.2], [0.05, 0.05, 0.02], [206, 146, 58]);
                }
            }
        }
        id if items::placeable_block(id).is_some() => {
            let def = blocks.get(id);
            let half = if is_flora(id) {
                Vec3::new(0.30, 0.41, 0.028)
            } else {
                Vec3::splat(0.34)
            };
            add(
                Part {
                    center: Vec3::ZERO,
                    half,
                    color: def.swatch_rgb,
                },
                Some(def),
            );
        }
        _ => {}
    }
}

fn faces(part: Part, texture: Option<&BlockDefinition>, mut output: impl FnMut([ItemVertex; 4])) {
    let axes = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
    ];
    for (face, (normal, u, v)) in axes.into_iter().enumerate() {
        let plain = if part.color == DAWN_GLOW[0] || part.color == DAWN_GLOW[1] { GLOW_LAYER } else { u32::MAX };
        let layer = texture.map_or(plain, |def| u32::from(def.layer_for_face(face as u32)));
        let color = part.color.map(|c| f32::from(c) / 255.0);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        output(corners.map(|(x, y)| ItemVertex {
            pos: (part.center + part.half * (normal + u * x + v * y)).to_array(),
            normal: normal.to_array(),
            color,
            uv: [x * 0.5 + 0.5, 0.5 - y * 0.5],
            layer,
        }));
    }
}

impl ItemMesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
    }

    fn add(
        &mut self,
        part: Part,
        texture: Option<&BlockDefinition>,
        offset: Vec3,
        rotation: Quat,
        scale: f32,
    ) {
        faces(part, texture, |quad| {
            let first = self.vertices.len() as u32;
            self.vertices.extend(quad.map(|mut vertex| {
                vertex.pos = (offset + rotation * (Vec3::from(vertex.pos) * scale)).to_array();
                vertex.normal = (rotation * Vec3::from(vertex.normal)).to_array();
                vertex
            }));
            self.indices
                .extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        });
    }

    pub fn held(&mut self, blocks: &BlockRegistry, pose: HeldView) {
        self.clear();
        let swing = (pose.swing * std::f32::consts::PI).sin();
        let bob_x = pose.bob_phase.sin() * 0.019 * pose.bob_amount;
        let bob_y = (pose.bob_phase * 2.0).cos() * 0.018 * pose.bob_amount;
        let wrist = Vec3::new(
            0.37 + bob_x - swing * 0.16,
            -0.28 + bob_y + swing * 0.065,
            -0.65 - swing * 0.13,
        ) + if pose.guard {
            Vec3::new(-0.19, 0.095, -0.07)
        } else {
            Vec3::ZERO
        };
        let arm_rotation =
            Quat::from_rotation_arc(Vec3::Y, Vec3::new(-0.55, 0.54, -0.62).normalize());
        for (center, half, color) in [
            ([0.0, -0.29, 0.0], [0.087, 0.28, 0.081], [63, 99, 99]),
            ([0.0, -0.086, 0.0], [0.090, 0.042, 0.085], [214, 176, 115]),
            ([0.0, -0.008, 0.0], [0.075, 0.068, 0.060], [223, 173, 138]),
            (
                [-0.056, 0.021, 0.044],
                [0.032, 0.054, 0.027],
                [208, 147, 115],
            ),
        ] {
            self.add(
                Part {
                    center: center.into(),
                    half: half.into(),
                    color,
                },
                None,
                wrist,
                arm_rotation,
                1.0,
            );
        }
        let item_rotation = Quat::from_rotation_y(0.47 - swing * 0.48)
            * Quat::from_rotation_z(0.29 + swing * 0.66 + if pose.guard { 0.32 } else { 0.0 });
        let held_offset = wrist
            + Vec3::new(
                -0.032,
                if items::is_sword(pose.item) {
                    0.133
                } else {
                    0.107
                },
                -0.097,
            );
        parts(pose.item, blocks, |part, def| {
            self.add(part, def, held_offset, item_rotation, 0.28)
        });
    }

    pub fn icon(&mut self, item: ItemId, blocks: &BlockRegistry) {
        self.clear();
        let rotation = Quat::from_rotation_x(-0.22)
            * Quat::from_rotation_y(-0.43)
            * Quat::from_rotation_z(-0.46);
        parts(item, blocks, |part, def| {
            self.add(part, def, Vec3::ZERO, rotation, 1.0)
        });
    }
}

pub fn emit_drop(
    drop: &DroppedStack,
    blocks: &BlockRegistry,
    vertices: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let [x, y, z] = drop.position;
    let spin = drop.age * 1.45;
    let offset = Vec3::new(
        x as f32,
        y as f32 + 0.18 + (spin * 1.7).sin() * 0.055,
        z as f32,
    );
    let rotation = Quat::from_rotation_y(spin) * Quat::from_rotation_z(0.17);
    parts(drop.stack.item, blocks, |part, _| {
        faces(part, None, |quad| {
            let first = vertices.len() as u32;
            vertices.extend(quad.map(|v| {
                let [r, g, b] = v.color.map(|c| c.powf(2.2));
                EntityVertex {
                    pos: (offset + rotation * (Vec3::from(v.pos) * 0.29)).to_array(),
                    normal: (rotation * Vec3::from(v.normal)).to_array(),
                    color: [r, g, b, 0.15],
                }
            }));
            indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        });
    });
}
