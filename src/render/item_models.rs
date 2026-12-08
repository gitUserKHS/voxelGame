use crate::game::drops::DroppedStack;
use crate::game::entities::EntityVertex;
use crate::game::items::{self, item, ItemId};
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
        item::HOE | item::PICKAXE | item::AXE => {
            piece([0.0, -0.12, 0.0], [0.07, 0.43, 0.07], wood);
            piece([0.0, -0.39, 0.0], [0.088, 0.13, 0.085], [94, 61, 47]);
            match id {
                item::HOE => {
                    piece([0.12, 0.28, 0.0], [0.23, 0.065, 0.092], steel);
                    piece([0.34, 0.18, 0.0], [0.075, 0.16, 0.077], edge);
                }
                item::PICKAXE => {
                    piece([0.0, 0.29, 0.0], [0.31, 0.07, 0.075], [183, 132, 76]);
                    piece([-0.33, 0.20, 0.0], [0.065, 0.14, 0.070], [220, 169, 98]);
                    piece([0.33, 0.20, 0.0], [0.065, 0.14, 0.070], [220, 169, 98]);
                }
                _ => {
                    piece([0.15, 0.22, 0.0], [0.14, 0.14, 0.084], steel);
                    piece([0.30, 0.25, 0.0], [0.082, 0.21, 0.071], edge);
                }
            }
        }
        item::SWORD => {
            piece([0.0, -0.45, 0.0], [0.065, 0.19, 0.063], wood);
            piece([0.0, -0.63, 0.0], [0.094, 0.045, 0.080], [141, 104, 66]);
            piece([0.0, -0.25, 0.0], [0.22, 0.048, 0.075], [179, 143, 80]);
            piece([0.0, 0.07, 0.0], [0.11, 0.28, 0.044], steel);
            piece([0.0, 0.39, 0.0], [0.082, 0.084, 0.036], edge);
            piece([0.0, 0.49, 0.0], [0.05, 0.056, 0.026], edge);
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
        let layer = texture.map_or(u32::MAX, |def| u32::from(def.layer_for_face(face as u32)));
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
                if pose.item == item::SWORD {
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
