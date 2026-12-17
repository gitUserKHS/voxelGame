use crate::world::block::block_id;
use crate::world::terrain::{hash64, Biome, TerrainGenerator, TerrainPreset};
use crate::world::types::{
    BlockId, IVec3, Section, SECTION_SIZE_I32, SEA_LEVEL, WORLD_MAX_Y, WORLD_MIN_Y,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum LandmarkKind {
    DawnShrine = 0,
    MoonWell = 1,
    SkyArch = 2,
    RuinedObservatory = 3,
    ElderTreeSanctuary = 4,
    LanternLighthouse = 5,
}

impl LandmarkKind {
    pub const ALL: [LandmarkKind; 6] = [
        LandmarkKind::DawnShrine,
        LandmarkKind::MoonWell,
        LandmarkKind::SkyArch,
        LandmarkKind::RuinedObservatory,
        LandmarkKind::ElderTreeSanctuary,
        LandmarkKind::LanternLighthouse,
    ];

    pub fn name_ko(self) -> &'static str {
        match self {
            LandmarkKind::DawnShrine => "여명의 제단",
            LandmarkKind::MoonWell => "달빛 샘",
            LandmarkKind::SkyArch => "하늘 아치",
            LandmarkKind::RuinedObservatory => "고대 관측소",
            LandmarkKind::ElderTreeSanctuary => "고목 성소",
            LandmarkKind::LanternLighthouse => "등불 등대",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LandmarkPlacement {
    pub kind: LandmarkKind,
    pub anchor: IVec3,
    pub index: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LandmarkManifest {
    pub seed: u64,
    pub preset: TerrainPreset,
    pub landmarks: Vec<LandmarkPlacement>,
}

impl LandmarkManifest {
    pub fn generate(seed: u64, preset: TerrainPreset, spawn: IVec3) -> Self {
        let gen = TerrainGenerator::new(seed, preset);
        let mut landmarks = Vec::with_capacity(12);
        for (idx, &kind) in LandmarkKind::ALL.iter().enumerate() {
            for copy in 0..2 {
                let slot = idx * 2 + copy;
                let h = hash64(seed ^ (slot as u64).wrapping_mul(0x9e3779b97f4a7c15));
                let angle = ((h & 0xffff) as f64 / 65535.0) * std::f64::consts::TAU;
                let dist = 90.0 + (((h >> 16) & 0xffff) as f64 / 65535.0) * 260.0;
                let x = spawn.x + (angle.cos() * dist).round() as i32;
                let z = spawn.z + (angle.sin() * dist).round() as i32;
                let y = gen.surface_height(x, z).max(SEA_LEVEL + 1);
                landmarks.push(LandmarkPlacement {
                    kind,
                    anchor: IVec3::new(x, y, z),
                    index: slot,
                });
            }
        }
        Self {
            seed,
            preset,
            landmarks,
        }
    }
}

struct RelVoxel {
    x: i32,
    y: i32,
    z: i32,
    block: BlockId,
}

fn template_for(kind: LandmarkKind, seed: u64) -> Vec<RelVoxel> {
    let mut v = Vec::new();
    let rot = (seed % 4) as i32;
    let mut put = |x: i32, y: i32, z: i32, block: BlockId| {
        let (rx, rz) = match rot {
            0 => (x, z),
            1 => (-z, x),
            2 => (-x, -z),
            _ => (z, -x),
        };
        v.push(RelVoxel { x: rx, y, z: rz, block });
    };
    let h_var = ((seed >> 4) % 3) as i32;
    let accent_alt = (seed >> 8) % 2 == 0;
    match kind {
        LandmarkKind::DawnShrine => {
            let rad = 3 + ((seed >> 2) % 2) as i32;
            let ph = 4 + h_var;
            for z in -rad - 1..=rad + 1 {
                for x in -rad - 1..=rad + 1 {
                    let rim = x.abs() == rad + 1 || z.abs() == rad + 1;
                    put(x, 0, z, if rim { block_id::SUN_TILE } else { block_id::LIMESTONE });
                }
            }
            for &(px, pz) in &[(-rad, -rad), (rad, -rad), (-rad, rad), (rad, rad)] {
                for y in 1..=ph {
                    put(px, y, pz, if y == ph / 2 + 1 { block_id::SUN_TILE } else { block_id::RUNE_WOOD });
                }
            }
            for x in -rad..=rad {
                put(x, ph + 1, -rad, block_id::SUN_TILE);
                put(x, ph + 1, rad, block_id::SUN_TILE);
            }
            for z in -rad..=rad {
                put(-rad, ph + 1, z, block_id::SUN_TILE);
                put(rad, ph + 1, z, block_id::SUN_TILE);
            }
            put(0, 1, 0, if accent_alt { block_id::GLOW_CRYSTAL } else { block_id::MOONSTONE });
            put(0, ph - 1, 0, block_id::AMBER_LANTERN);
        }
        LandmarkKind::MoonWell => {
            let rim_col = if accent_alt { block_id::MOONSTONE } else { block_id::CLOUDSTONE };
            for z in -5..=5 {
                for x in -5..=5 {
                    let r2 = x * x + z * z;
                    if (15..=25).contains(&r2) {
                        put(x, 0, z, rim_col);
                    } else if r2 < 15 {
                        put(x, -1, z, block_id::CLAY);
                        put(x, 0, z, block_id::WATER);
                    }
                }
            }
            let ph = 2 + h_var;
            for &(px, pz) in &[(-4, 0), (4, 0), (0, -4), (0, 4)] {
                for y in 1..=ph {
                    put(px, y, pz, block_id::STAR_GLASS);
                }
                put(px, ph + 1, pz, block_id::MOONSTONE);
            }
            put(0, 1, 0, block_id::TIDEGLASS);
        }
        LandmarkKind::SkyArch => {
            let span = 4 + ((seed >> 3) % 3) as i32; // 4..6
            let arch_h = 6 + h_var;
            for y in 0..=arch_h {
                put(-span, y, 0, block_id::CLOUDSTONE);
                put(span, y, 0, block_id::CLOUDSTONE);
                if y < arch_h / 2 + 1 {
                    put(-span + 1, y, 0, block_id::CLOUDSTONE);
                    put(span - 1, y, 0, block_id::CLOUDSTONE);
                }
            }
            for x in -span..=span {
                let rise = (((span * span - x * x).max(0) as f64).sqrt()) * 0.55;
                put(
                    x,
                    arch_h + 1 + rise.round() as i32,
                    0,
                    if x == 0 { block_id::PRISM_TILE } else { block_id::CLOUDSTONE },
                );
            }
            for x in (-span - 2)..=(span + 2) {
                put(x, 0, 0, block_id::CLOUDSTONE);
            }
        }
        LandmarkKind::RuinedObservatory => {
            let rad = 5 + ((seed >> 3) % 2) as i32;
            for z in (-rad - 1)..=(rad + 1) {
                for x in (-rad - 1)..=(rad + 1) {
                    let r2 = x * x + z * z;
                    if r2 <= rad * rad {
                        put(
                            x,
                            0,
                            z,
                            if (x + z).rem_euclid(5) == 0 {
                                block_id::PRISM_TILE
                            } else {
                                block_id::MOSS_BRICK
                            },
                        );
                    }
                    if (rad * rad - 4..=rad * rad + 5).contains(&r2) && !(x > 1 && z < -1) {
                        let gap = hash64(seed ^ (x as u64) * 31 ^ (z as u64) * 17) % 5 == 0;
                        if !gap {
                            put(x, 1, z, block_id::LIMESTONE);
                            if (x + 2 * z + h_var).rem_euclid(3) != 0 {
                                put(x, 2, z, block_id::LIMESTONE);
                            }
                        }
                    }
                }
            }
            for y in 1..=(4 + h_var) {
                put(0, y, 0, block_id::RUNE_WOOD);
            }
            for i in 0..=5 {
                put(i, 4 + h_var + i / 2, 0, block_id::STAR_GLASS);
            }
        }
        LandmarkKind::ElderTreeSanctuary => {
            let th = 6 + h_var * 2;
            for z in -5..=5 {
                for x in -5..=5 {
                    if x * x + z * z <= 25 {
                        put(x, 0, z, block_id::MOSS_BRICK);
                    }
                }
            }
            for y in 1..=th {
                for dz in -1..=1_i32 {
                    for dx in -1..=1_i32 {
                        if dx.abs() + dz.abs() <= 1 {
                            put(dx, y, dz, if accent_alt { block_id::LOG } else { block_id::PINE_LOG });
                        }
                    }
                }
            }
            for dy in (th - 2)..=(th + 2) {
                let rad = 4 - (dy - th).abs();
                for dz in -rad..=rad {
                    for dx in -rad..=rad {
                        if dx * dx + dz * dz <= rad * rad + 1 {
                            put(
                                dx,
                                dy,
                                dz,
                                if (dx + dy + dz).rem_euclid(7) == 0 {
                                    block_id::SILVERLEAF
                                } else if accent_alt {
                                    block_id::CHERRY_LEAVES
                                } else {
                                    block_id::LEAVES
                                },
                            );
                        }
                    }
                }
            }
            put(0, 2, 2, block_id::AMBER_LANTERN);
        }
        LandmarkKind::LanternLighthouse => {
            let th = 9 + h_var * 2;
            for z in -3..=3 {
                for x in -3..=3 {
                    if x * x + z * z <= 9 {
                        put(x, 0, z, block_id::GRANITE);
                    }
                }
            }
            for y in 1..=th {
                for z in -2..=2_i32 {
                    for x in -2..=2_i32 {
                        let rim = x.abs() == 2 || z.abs() == 2;
                        if rim {
                            put(
                                x,
                                y,
                                z,
                                if y >= th - 2 {
                                    block_id::STAR_GLASS
                                } else if y % 3 == 0 {
                                    block_id::CLOUDSTONE
                                } else {
                                    block_id::LIMESTONE
                                },
                            );
                        }
                    }
                }
            }
            put(0, th - 1, 0, block_id::AMBER_LANTERN);
            put(0, th, 0, block_id::GLOW_CRYSTAL);
            for z in -2..=2 {
                for x in -2..=2 {
                    put(x, th + 1, z, block_id::SUN_TILE);
                }
            }
        }
    }
    v
}

pub fn apply_landmarks_to_section(section: &mut Section, manifest: &LandmarkManifest) {
    let ox = section.coord.x * SECTION_SIZE_I32;
    let oy = section.coord.y * SECTION_SIZE_I32;
    let oz = section.coord.z * SECTION_SIZE_I32;

    for lm in &manifest.landmarks {
        // Quick bounding reject (max template radius ~12 blocks)
        if (lm.anchor.x - ox > SECTION_SIZE_I32 + 12)
            || (lm.anchor.x - ox < -12)
            || (lm.anchor.z - oz > SECTION_SIZE_I32 + 12)
            || (lm.anchor.z - oz < -12)
            || (lm.anchor.y - oy > SECTION_SIZE_I32 + 14)
            || (lm.anchor.y - oy < -14)
        {
            continue;
        }
        let lm_seed = hash64(manifest.seed ^ (lm.index as u64).wrapping_mul(0xbf58476d1ce4e5b9));
        for v in template_for(lm.kind, lm_seed) {
            let wx = lm.anchor.x + v.x;
            let wy = lm.anchor.y + v.y;
            let wz = lm.anchor.z + v.z;
            if wy < WORLD_MIN_Y + 1 || wy > WORLD_MAX_Y {
                continue;
            }
            if wx >= ox
                && wx < ox + SECTION_SIZE_I32
                && wy >= oy
                && wy < oy + SECTION_SIZE_I32
                && wz >= oz
                && wz < oz + SECTION_SIZE_I32
            {
                section.set(
                    (wx - ox) as usize,
                    (wy - oy) as usize,
                    (wz - oz) as usize,
                    v.block,
                );
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhotoRecord {
    pub path: String,
    pub timestamp_secs: u64,
    pub biome: String,
    pub world_ticks: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JournalState {
    pub discovered_biomes: BTreeSet<u8>,
    pub discovered_landmarks: BTreeSet<usize>,
    pub blocks_placed: u64,
    pub blocks_broken: u64,
    pub travel_distance: f64,
    pub photos: Vec<PhotoRecord>,
    pub unlocked_rewards: BTreeSet<BlockId>,
    #[serde(default)]
    pub items_crafted: u64,
    #[serde(default)]
    pub creatures_defeated: u64,
    #[serde(default)]
    pub challenges: crate::game::quests::ChallengeBook,
    #[serde(default)]
    pub treasures_opened: u64,
    #[serde(default)]
    pub fish_caught: u64,
    #[serde(default)]
    pub market_trades: u64,
}

impl JournalState {
    pub fn record_biome(&mut self, biome: Biome) -> bool {
        let inserted = self.discovered_biomes.insert(biome as u8);
        if self.discovered_biomes.len() >= 3 {
            self.unlocked_rewards.insert(block_id::MOSS_BRICK);
            self.unlocked_rewards.insert(block_id::BLOOMING_VINE);
        }
        if self.discovered_biomes.len() >= 5 {
            self.unlocked_rewards.insert(block_id::DREAM_SAND);
            self.unlocked_rewards.insert(block_id::SILVERLEAF);
        }
        inserted
    }

    pub fn record_landmark(&mut self, idx: usize) -> bool {
        let inserted = self.discovered_landmarks.insert(idx);
        if inserted {
            self.unlocked_rewards.insert(block_id::MOONSTONE);
            self.unlocked_rewards.insert(block_id::SUN_TILE);
            self.unlocked_rewards.insert(block_id::AMBER_LANTERN);
        }
        inserted
    }

    pub fn unlock_all_creative(&mut self) {
        for id in block_id::MOONSTONE..=block_id::DREAM_SAND {
            self.unlocked_rewards.insert(id);
        }
    }

    pub fn is_unlocked(&self, id: BlockId) -> bool {
        if id < block_id::MOONSTONE {
            return true;
        }
        // In Creative-first sandbox, make all decorations available by default or via journal
        self.unlocked_rewards.contains(&id)
    }
}
