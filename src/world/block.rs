use crate::world::types::BlockId;

pub mod block_id {
    use super::BlockId;

    pub const AIR: BlockId = 0;
    pub const STONE: BlockId = 1;
    pub const DIRT: BlockId = 2;
    pub const GRASS: BlockId = 3;
    pub const SAND: BlockId = 4;
    pub const WATER: BlockId = 5;
    pub const SNOW: BlockId = 6;
    pub const BEDROCK: BlockId = 7;
    pub const COAL_ORE: BlockId = 8;
    pub const IRON_ORE: BlockId = 9;
    pub const LOG: BlockId = 10;
    pub const LEAVES: BlockId = 11;
    pub const CLAY: BlockId = 12;
    pub const GRAVEL: BlockId = 13;
    pub const GLOW_CRYSTAL: BlockId = 14;
    pub const DEEPSLATE: BlockId = 15;
    pub const GRANITE: BlockId = 16;
    pub const LIMESTONE: BlockId = 17;
    pub const COPPER_ORE: BlockId = 18;
    pub const GOLD_ORE: BlockId = 19;
    pub const DIAMOND_ORE: BlockId = 20;
    pub const ICE: BlockId = 21;
    pub const MUD: BlockId = 22;
    pub const PINE_LOG: BlockId = 23;
    pub const PINE_LEAVES: BlockId = 24;
    pub const CACTUS: BlockId = 25;
    // Append-only adventure decorations (26..37)
    pub const MOONSTONE: BlockId = 26;
    pub const STAR_GLASS: BlockId = 27;
    pub const TIDEGLASS: BlockId = 28;
    pub const SUN_TILE: BlockId = 29;
    pub const MOSS_BRICK: BlockId = 30;
    pub const RUNE_WOOD: BlockId = 31;
    pub const CLOUDSTONE: BlockId = 32;
    pub const PRISM_TILE: BlockId = 33;
    pub const AMBER_LANTERN: BlockId = 34;
    pub const BLOOMING_VINE: BlockId = 35;
    pub const SILVERLEAF: BlockId = 36;
    pub const DREAM_SAND: BlockId = 37;
    // Append-only Earth biome & architectural blocks (38..59)
    pub const BIRCH_LOG: BlockId = 38;
    pub const BIRCH_LEAVES: BlockId = 39;
    pub const CHERRY_LOG: BlockId = 40;
    pub const CHERRY_LEAVES: BlockId = 41;
    pub const AUTUMN_LEAVES_RED: BlockId = 42;
    pub const AUTUMN_LEAVES_GOLD: BlockId = 43;
    pub const ACACIA_LOG: BlockId = 44;
    pub const ACACIA_LEAVES: BlockId = 45;
    pub const PALM_LOG: BlockId = 46;
    pub const PALM_LEAVES: BlockId = 47;
    pub const TERRACOTTA_RED: BlockId = 48;
    pub const TERRACOTTA_OCHRE: BlockId = 49;
    pub const TERRACOTTA_CREAM: BlockId = 50;
    pub const SANDSTONE: BlockId = 51;
    pub const BASALT: BlockId = 52;
    pub const SAVANNA_GRASS: BlockId = 53;
    pub const CORAL_WARM: BlockId = 54;
    pub const CORAL_TEAL: BlockId = 55;
    pub const MOSS_BLOCK: BlockId = 56;
    pub const OAK_PLANKS: BlockId = 57;
    pub const COBBLESTONE: BlockId = 58;
    pub const CLEAR_GLASS: BlockId = 59;
    // Append-only dimension & portal blocks (60..63)
    pub const MAGMA: BlockId = 60;
    pub const OBSIDIAN: BlockId = 61;
    pub const RIFT_PORTAL: BlockId = 62;
    pub const AETHER_PORTAL: BlockId = 63;
    // Append-only flowing fluids & buckets (64..83)
    pub const WATER_FLOW_1: BlockId = 64;
    pub const WATER_FLOW_2: BlockId = 65;
    pub const WATER_FLOW_3: BlockId = 66;
    pub const WATER_FLOW_4: BlockId = 67;
    pub const WATER_FLOW_5: BlockId = 68;
    pub const WATER_FLOW_6: BlockId = 69;
    pub const WATER_FLOW_7: BlockId = 70;
    pub const WATER_FALLING: BlockId = 71;
    pub const LAVA: BlockId = 72;
    pub const LAVA_FLOW_1: BlockId = 73;
    pub const LAVA_FLOW_2: BlockId = 74;
    pub const LAVA_FLOW_3: BlockId = 75;
    pub const LAVA_FLOW_4: BlockId = 76;
    pub const LAVA_FLOW_5: BlockId = 77;
    pub const LAVA_FLOW_6: BlockId = 78;
    pub const LAVA_FLOW_7: BlockId = 79;
    pub const LAVA_FALLING: BlockId = 80;
    pub const BUCKET_EMPTY: BlockId = 81;
    pub const BUCKET_WATER: BlockId = 82;
    pub const BUCKET_LAVA: BlockId = 83;
    // Append-only real flora blocks (84..95)
    pub const TALL_GRASS: BlockId = 84;
    pub const WILDFLOWER_GOLD: BlockId = 85;
    pub const WILDFLOWER_BLUE: BlockId = 86;
    pub const WILDFLOWER_CORAL: BlockId = 87;
    pub const FOREST_FERN: BlockId = 88;
    pub const REED: BlockId = 89;
    pub const SAVANNA_TALL_GRASS: BlockId = 90;
    pub const DRY_SHRUB: BlockId = 91;
    pub const MUSHROOM: BlockId = 92;
    pub const LILY_PAD: BlockId = 93;
    pub const KELP: BlockId = 94;
    pub const PETAL_CARPET: BlockId = 95;
    pub const GARDEN_SOIL: BlockId = 96;
    pub const SUNGRAIN_SEEDLING: BlockId = 97;
    pub const SUNGRAIN_GREEN: BlockId = 98;
    pub const SUNGRAIN_RIPE: BlockId = 99;
    pub const BLOCK_COUNT: usize = 100;
}

pub mod tex_layer {
    pub const GRASS_TOP: u16 = 60;
    pub const GRASS_SIDE: u16 = 61;
    pub const LOG_TOP: u16 = 62;
    pub const PINE_LOG_TOP: u16 = 63;
    pub const CACTUS_TOP: u16 = 64;
    pub const AMBER_LANTERN_TOP: u16 = 65;
    pub const BIRCH_LOG_TOP: u16 = 66;
    pub const CHERRY_LOG_TOP: u16 = 67;
    pub const ACACIA_LOG_TOP: u16 = 68;
    pub const PALM_LOG_TOP: u16 = 69;
    pub const SANDSTONE_TOP: u16 = 70;
    pub const BASALT_TOP: u16 = 71;
    pub const SAVANNA_GRASS_TOP: u16 = 72;
    pub const SAVANNA_GRASS_SIDE: u16 = 73;
    pub const FLORA_TALL_GRASS: u16 = 74;
    pub const FLORA_WILDFLOWER_GOLD: u16 = 75;
    pub const FLORA_WILDFLOWER_BLUE: u16 = 76;
    pub const FLORA_WILDFLOWER_CORAL: u16 = 77;
    pub const FLORA_FOREST_FERN: u16 = 78;
    pub const FLORA_REED: u16 = 79;
    pub const FLORA_SAVANNA_GRASS: u16 = 80;
    pub const FLORA_DRY_SHRUB: u16 = 81;
    pub const FLORA_MUSHROOM: u16 = 82;
    pub const FLORA_LILY_PAD: u16 = 83;
    pub const FLORA_KELP: u16 = 84;
    pub const FLORA_PETAL_CARPET: u16 = 85;
    pub const MAGMA: u16 = 86;
    pub const OBSIDIAN: u16 = 87;
    pub const RIFT_PORTAL: u16 = 88;
    pub const AETHER_PORTAL: u16 = 89;
    pub const LAVA: u16 = 90;
    pub const TEXTURE_LAYER_COUNT: u32 = 91;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockCategory {
    Nature,
    Building,
    Decorative,
}

#[derive(Clone, Debug)]
pub struct BlockDefinition {
    pub id: BlockId,
    pub name: &'static str,
    pub display_ko: &'static str,
    pub display_en: &'static str,
    pub category: BlockCategory,
    pub solid: bool,
    pub opaque: bool,
    pub liquid: bool,
    pub collidable: bool,
    pub is_leaf: bool,
    pub is_glass: bool,
    pub roughness: f32,
    pub metallic: f32,
    pub specular: f32,
    pub emission: f32,
    pub light_level: u8,
    pub top_layer: u16,
    pub side_layer: u16,
    pub bottom_layer: u16,
    pub swatch_rgb: [u8; 3],
}

impl BlockDefinition {
    #[inline]
    pub fn layer_for_face(&self, normal_idx: u32) -> u16 {
        match normal_idx {
            2 => self.top_layer,    // +Y
            3 => self.bottom_layer, // -Y
            _ => self.side_layer,
        }
    }
}

#[inline]
pub const fn is_water(id: BlockId) -> bool {
    id == block_id::WATER
        || (id >= block_id::WATER_FLOW_1 && id <= block_id::WATER_FALLING)
}

#[inline]
pub const fn is_lava(id: BlockId) -> bool {
    id >= block_id::LAVA && id <= block_id::LAVA_FALLING
}

#[inline]
pub const fn is_fluid(id: BlockId) -> bool {
    is_water(id) || is_lava(id)
}

#[inline]
pub const fn is_water_source(id: BlockId) -> bool {
    id == block_id::WATER
}

#[inline]
pub const fn is_lava_source(id: BlockId) -> bool {
    id == block_id::LAVA
}

#[inline]
pub const fn is_bucket(id: BlockId) -> bool {
    id >= block_id::BUCKET_EMPTY && id <= block_id::BUCKET_LAVA
}

#[inline]
pub const fn is_flora(id: BlockId) -> bool {
    (id >= block_id::TALL_GRASS && id <= block_id::PETAL_CARPET) || is_sungrain(id)
}

pub const fn is_sungrain(id: BlockId) -> bool {
    id >= block_id::SUNGRAIN_SEEDLING && id <= block_id::SUNGRAIN_RIPE
}

#[inline]
pub const fn is_replaceable_flora(id: BlockId) -> bool {
    matches!(
        id,
        block_id::TALL_GRASS
            | block_id::SAVANNA_TALL_GRASS
            | block_id::FOREST_FERN
            | block_id::DRY_SHRUB
            | block_id::PETAL_CARPET
    )
}

#[inline]
pub const fn is_waterlogged(id: BlockId) -> bool {
    id == block_id::KELP
}

#[inline]
pub const fn is_water_or_waterlogged(id: BlockId) -> bool {
    is_water(id) || is_waterlogged(id)
}

#[inline]
pub const fn needs_support(id: BlockId) -> bool {
    is_flora(id) || id == block_id::CACTUS
}

pub fn has_valid_ground_support(id: BlockId, below: BlockId) -> bool {
    match id {
        block_id::SUNGRAIN_SEEDLING..=block_id::SUNGRAIN_RIPE => below == block_id::GARDEN_SOIL,
        block_id::TALL_GRASS
        | block_id::WILDFLOWER_GOLD
        | block_id::WILDFLOWER_BLUE
        | block_id::WILDFLOWER_CORAL
        | block_id::FOREST_FERN
        | block_id::SAVANNA_TALL_GRASS
        | block_id::PETAL_CARPET => matches!(
            below,
            block_id::GRASS
                | block_id::DIRT
                | block_id::SAVANNA_GRASS
                | block_id::MOSS_BLOCK
                | block_id::MUD
                | block_id::DREAM_SAND
        ),
        block_id::REED => matches!(
            below,
            block_id::GRASS
                | block_id::DIRT
                | block_id::SAND
                | block_id::MUD
                | block_id::MOSS_BLOCK
                | block_id::CLAY
                | block_id::REED
        ),
        block_id::DRY_SHRUB => matches!(
            below,
            block_id::SAND
                | block_id::TERRACOTTA_RED
                | block_id::TERRACOTTA_OCHRE
                | block_id::TERRACOTTA_CREAM
                | block_id::DIRT
                | block_id::DREAM_SAND
        ),
        block_id::MUSHROOM => matches!(
            below,
            block_id::GRASS
                | block_id::DIRT
                | block_id::MOSS_BLOCK
                | block_id::MUD
                | block_id::STONE
                | block_id::DEEPSLATE
                | block_id::LOG
                | block_id::PINE_LOG
                | block_id::BIRCH_LOG
                | block_id::BASALT
                | block_id::COBBLESTONE
        ),
        block_id::LILY_PAD => is_water(below) || below == block_id::ICE,
        block_id::KELP => matches!(
            below,
            block_id::SAND
                | block_id::GRAVEL
                | block_id::CLAY
                | block_id::DIRT
                | block_id::MUD
                | block_id::STONE
                | block_id::CORAL_WARM
                | block_id::CORAL_TEAL
                | block_id::KELP
        ),
        block_id::CACTUS => matches!(
            below,
            block_id::SAND | block_id::DREAM_SAND | block_id::CACTUS
        ),
        _ => true,
    }
}

/// Returns fluid distance level (`0` = source, `1..=7` = flowing distance, `8` = falling stream).
#[inline]
pub const fn fluid_level(id: BlockId) -> Option<u8> {
    if id == block_id::WATER || id == block_id::LAVA {
        Some(0)
    } else if id >= block_id::WATER_FLOW_1 && id <= block_id::WATER_FLOW_7 {
        Some((id - block_id::WATER_FLOW_1 + 1) as u8)
    } else if id == block_id::WATER_FALLING {
        Some(8)
    } else if id >= block_id::LAVA_FLOW_1 && id <= block_id::LAVA_FLOW_7 {
        Some((id - block_id::LAVA_FLOW_1 + 1) as u8)
    } else if id == block_id::LAVA_FALLING {
        Some(8)
    } else {
        None
    }
}

#[inline]
pub const fn water_block_for_level(lvl: u8) -> BlockId {
    match lvl {
        0 => block_id::WATER,
        1..=7 => block_id::WATER_FLOW_1 + (lvl as BlockId - 1),
        _ => block_id::WATER_FALLING,
    }
}

#[inline]
pub const fn lava_block_for_level(lvl: u8) -> BlockId {
    match lvl {
        0 => block_id::LAVA,
        1..=7 => block_id::LAVA_FLOW_1 + (lvl as BlockId - 1),
        _ => block_id::LAVA_FALLING,
    }
}

#[inline]
pub const fn is_adventure_decoration(id: BlockId) -> bool {
    id >= block_id::MOONSTONE && id <= block_id::DREAM_SAND
}

#[inline]
pub const fn is_placeable(id: BlockId) -> bool {
    id != block_id::AIR
        && id != block_id::BEDROCK
        && id != block_id::RIFT_PORTAL
        && id != block_id::AETHER_PORTAL
        && id != block_id::GARDEN_SOIL
        && !is_sungrain(id)
        && !is_fluid(id)
        && (id as usize) < block_id::BLOCK_COUNT
}

pub struct BlockRegistry {
    blocks: Vec<BlockDefinition>,
}

impl Default for BlockRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockRegistry {
    pub fn new() -> Self {
        use block_id::*;
        use tex_layer::*;
        let mut blocks = Vec::with_capacity(BLOCK_COUNT);

        let mut push = |def: BlockDefinition| {
            debug_assert_eq!(def.id as usize, blocks.len());
            blocks.push(def);
        };

        push(BlockDefinition {
            id: AIR,
            name: "air",
            display_ko: "공기",
            display_en: "Air",
            category: BlockCategory::Nature,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: false,
            roughness: 1.0,
            metallic: 0.0,
            specular: 0.0,
            emission: 0.0,
            light_level: 0,
            top_layer: 0,
            side_layer: 0,
            bottom_layer: 0,
            swatch_rgb: [0, 0, 0],
        });
        push(BlockDefinition {
            id: STONE,
            name: "stone",
            display_ko: "돌",
            display_en: "Stone",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.80,
            metallic: 0.0,
            specular: 0.25,
            emission: 0.0,
            light_level: 0,
            top_layer: STONE,
            side_layer: STONE,
            bottom_layer: STONE,
            swatch_rgb: [132, 136, 140],
        });
        push(BlockDefinition {
            id: DIRT,
            name: "dirt",
            display_ko: "흙",
            display_en: "Dirt",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.94,
            metallic: 0.0,
            specular: 0.14,
            emission: 0.0,
            light_level: 0,
            top_layer: DIRT,
            side_layer: DIRT,
            bottom_layer: DIRT,
            swatch_rgb: [126, 89, 59],
        });
        push(BlockDefinition {
            id: GRASS,
            name: "grass",
            display_ko: "잔디 블록",
            display_en: "Grass Block",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.86,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: GRASS_TOP,
            side_layer: GRASS_SIDE,
            bottom_layer: DIRT,
            swatch_rgb: [108, 168, 78],
        });
        push(BlockDefinition {
            id: SAND,
            name: "sand",
            display_ko: "모래",
            display_en: "Sand",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: SAND,
            side_layer: SAND,
            bottom_layer: SAND,
            swatch_rgb: [224, 206, 158],
        });
        push(BlockDefinition {
            id: WATER,
            name: "water",
            display_ko: "물",
            display_en: "Water",
            category: BlockCategory::Nature,
            solid: false,
            opaque: false,
            liquid: true,
            collidable: false,
            is_leaf: false,
            is_glass: false,
            roughness: 0.05,
            metallic: 0.0,
            specular: 1.0,
            emission: 0.0,
            light_level: 0,
            top_layer: WATER,
            side_layer: WATER,
            bottom_layer: WATER,
            swatch_rgb: [52, 165, 198],
        });
        push(BlockDefinition {
            id: SNOW,
            name: "snow",
            display_ko: "눈",
            display_en: "Snow",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.66,
            metallic: 0.0,
            specular: 0.44,
            emission: 0.0,
            light_level: 0,
            top_layer: SNOW,
            side_layer: SNOW,
            bottom_layer: SNOW,
            swatch_rgb: [238, 244, 250],
        });
        push(BlockDefinition {
            id: BEDROCK,
            name: "bedrock",
            display_ko: "기반암",
            display_en: "Bedrock",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.92,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: BEDROCK,
            side_layer: BEDROCK,
            bottom_layer: BEDROCK,
            swatch_rgb: [48, 48, 52],
        });
        push(BlockDefinition {
            id: COAL_ORE,
            name: "coal_ore",
            display_ko: "석탄 광석",
            display_en: "Coal Ore",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.04,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: COAL_ORE,
            side_layer: COAL_ORE,
            bottom_layer: COAL_ORE,
            swatch_rgb: [72, 74, 78],
        });
        push(BlockDefinition {
            id: IRON_ORE,
            name: "iron_ore",
            display_ko: "철 광석",
            display_en: "Iron Ore",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.72,
            metallic: 0.22,
            specular: 0.45,
            emission: 0.0,
            light_level: 0,
            top_layer: IRON_ORE,
            side_layer: IRON_ORE,
            bottom_layer: IRON_ORE,
            swatch_rgb: [176, 148, 128],
        });
        push(BlockDefinition {
            id: LOG,
            name: "log",
            display_ko: "참나무 원목",
            display_en: "Oak Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.90,
            metallic: 0.0,
            specular: 0.16,
            emission: 0.0,
            light_level: 0,
            top_layer: LOG_TOP,
            side_layer: LOG,
            bottom_layer: LOG_TOP,
            swatch_rgb: [118, 86, 54],
        });
        push(BlockDefinition {
            id: LEAVES,
            name: "leaves",
            display_ko: "참나무 나뭇잎",
            display_en: "Oak Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.82,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: LEAVES,
            side_layer: LEAVES,
            bottom_layer: LEAVES,
            swatch_rgb: [84, 146, 64],
        });
        push(BlockDefinition {
            id: CLAY,
            name: "clay",
            display_ko: "점토",
            display_en: "Clay",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.20,
            emission: 0.0,
            light_level: 0,
            top_layer: CLAY,
            side_layer: CLAY,
            bottom_layer: CLAY,
            swatch_rgb: [152, 160, 174],
        });
        push(BlockDefinition {
            id: GRAVEL,
            name: "gravel",
            display_ko: "자갈",
            display_en: "Gravel",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.92,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: GRAVEL,
            side_layer: GRAVEL,
            bottom_layer: GRAVEL,
            swatch_rgb: [142, 138, 134],
        });
        push(BlockDefinition {
            id: GLOW_CRYSTAL,
            name: "glow_crystal",
            display_ko: "발광 수정",
            display_en: "Glow Crystal",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.16,
            metallic: 0.05,
            specular: 0.84,
            emission: 4.8,
            light_level: 15,
            top_layer: GLOW_CRYSTAL,
            side_layer: GLOW_CRYSTAL,
            bottom_layer: GLOW_CRYSTAL,
            swatch_rgb: [255, 212, 128],
        });
        push(BlockDefinition {
            id: DEEPSLATE,
            name: "deepslate",
            display_ko: "심층암",
            display_en: "Deepslate",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: DEEPSLATE,
            side_layer: DEEPSLATE,
            bottom_layer: DEEPSLATE,
            swatch_rgb: [76, 80, 88],
        });
        push(BlockDefinition {
            id: GRANITE,
            name: "granite",
            display_ko: "화강암",
            display_en: "Granite",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.80,
            metallic: 0.0,
            specular: 0.26,
            emission: 0.0,
            light_level: 0,
            top_layer: GRANITE,
            side_layer: GRANITE,
            bottom_layer: GRANITE,
            swatch_rgb: [158, 114, 102],
        });
        push(BlockDefinition {
            id: LIMESTONE,
            name: "limestone",
            display_ko: "석회암",
            display_en: "Limestone",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.78,
            metallic: 0.0,
            specular: 0.26,
            emission: 0.0,
            light_level: 0,
            top_layer: LIMESTONE,
            side_layer: LIMESTONE,
            bottom_layer: LIMESTONE,
            swatch_rgb: [204, 196, 178],
        });
        push(BlockDefinition {
            id: COPPER_ORE,
            name: "copper_ore",
            display_ko: "구리 광석",
            display_en: "Copper Ore",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.70,
            metallic: 0.30,
            specular: 0.50,
            emission: 0.0,
            light_level: 0,
            top_layer: COPPER_ORE,
            side_layer: COPPER_ORE,
            bottom_layer: COPPER_ORE,
            swatch_rgb: [192, 118, 86],
        });
        push(BlockDefinition {
            id: GOLD_ORE,
            name: "gold_ore",
            display_ko: "금 광석",
            display_en: "Gold Ore",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.35,
            metallic: 0.60,
            specular: 0.78,
            emission: 0.0,
            light_level: 0,
            top_layer: GOLD_ORE,
            side_layer: GOLD_ORE,
            bottom_layer: GOLD_ORE,
            swatch_rgb: [228, 190, 74],
        });
        push(BlockDefinition {
            id: DIAMOND_ORE,
            name: "diamond_ore",
            display_ko: "다이아몬드 광석",
            display_en: "Diamond Ore",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.30,
            metallic: 0.15,
            specular: 0.80,
            emission: 0.15,
            light_level: 0,
            top_layer: DIAMOND_ORE,
            side_layer: DIAMOND_ORE,
            bottom_layer: DIAMOND_ORE,
            swatch_rgb: [96, 218, 224],
        });
        push(BlockDefinition {
            id: ICE,
            name: "ice",
            display_ko: "얼음",
            display_en: "Ice",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: true,
            roughness: 0.08,
            metallic: 0.0,
            specular: 0.96,
            emission: 0.0,
            light_level: 0,
            top_layer: ICE,
            side_layer: ICE,
            bottom_layer: ICE,
            swatch_rgb: [164, 212, 238],
        });
        push(BlockDefinition {
            id: MUD,
            name: "mud",
            display_ko: "진흙",
            display_en: "Mud",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.76,
            metallic: 0.0,
            specular: 0.34,
            emission: 0.0,
            light_level: 0,
            top_layer: MUD,
            side_layer: MUD,
            bottom_layer: MUD,
            swatch_rgb: [88, 72, 62],
        });
        push(BlockDefinition {
            id: PINE_LOG,
            name: "pine_log",
            display_ko: "소나무 원목",
            display_en: "Pine Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.90,
            metallic: 0.0,
            specular: 0.16,
            emission: 0.0,
            light_level: 0,
            top_layer: PINE_LOG_TOP,
            side_layer: PINE_LOG,
            bottom_layer: PINE_LOG_TOP,
            swatch_rgb: [84, 58, 40],
        });
        push(BlockDefinition {
            id: PINE_LEAVES,
            name: "pine_leaves",
            display_ko: "소나무 잎",
            display_en: "Pine Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.85,
            metallic: 0.0,
            specular: 0.20,
            emission: 0.0,
            light_level: 0,
            top_layer: PINE_LEAVES,
            side_layer: PINE_LEAVES,
            bottom_layer: PINE_LEAVES,
            swatch_rgb: [52, 96, 62],
        });
        push(BlockDefinition {
            id: CACTUS,
            name: "cactus",
            display_ko: "선인장",
            display_en: "Cactus",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.82,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: CACTUS_TOP,
            side_layer: CACTUS,
            bottom_layer: CACTUS_TOP,
            swatch_rgb: [86, 144, 72],
        });
        // Adventure decorations (26..37)
        push(BlockDefinition {
            id: MOONSTONE,
            name: "moonstone",
            display_ko: "월광석",
            display_en: "Moonstone",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.38,
            metallic: 0.05,
            specular: 0.56,
            emission: 1.5,
            light_level: 10,
            top_layer: MOONSTONE,
            side_layer: MOONSTONE,
            bottom_layer: MOONSTONE,
            swatch_rgb: [152, 178, 232],
        });
        push(BlockDefinition {
            id: STAR_GLASS,
            name: "star_glass",
            display_ko: "별빛 유리",
            display_en: "Star Glass",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: true,
            roughness: 0.08,
            metallic: 0.08,
            specular: 0.96,
            emission: 2.4,
            light_level: 12,
            top_layer: STAR_GLASS,
            side_layer: STAR_GLASS,
            bottom_layer: STAR_GLASS,
            swatch_rgb: [108, 162, 242],
        });
        push(BlockDefinition {
            id: TIDEGLASS,
            name: "tideglass",
            display_ko: "물결 유리",
            display_en: "Tideglass",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: true,
            roughness: 0.06,
            metallic: 0.02,
            specular: 0.98,
            emission: 0.7,
            light_level: 7,
            top_layer: TIDEGLASS,
            side_layer: TIDEGLASS,
            bottom_layer: TIDEGLASS,
            swatch_rgb: [64, 198, 206],
        });
        push(BlockDefinition {
            id: SUN_TILE,
            name: "sun_tile",
            display_ko: "태양 타일",
            display_en: "Sun Tile",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.34,
            metallic: 0.20,
            specular: 0.56,
            emission: 1.9,
            light_level: 12,
            top_layer: SUN_TILE,
            side_layer: SUN_TILE,
            bottom_layer: SUN_TILE,
            swatch_rgb: [240, 174, 82],
        });
        push(BlockDefinition {
            id: MOSS_BRICK,
            name: "moss_brick",
            display_ko: "이끼 벽돌",
            display_en: "Moss Brick",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: MOSS_BRICK,
            side_layer: MOSS_BRICK,
            bottom_layer: MOSS_BRICK,
            swatch_rgb: [108, 128, 92],
        });
        push(BlockDefinition {
            id: RUNE_WOOD,
            name: "rune_wood",
            display_ko: "룬 목재",
            display_en: "Rune Wood",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.74,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.45,
            light_level: 4,
            top_layer: RUNE_WOOD,
            side_layer: RUNE_WOOD,
            bottom_layer: RUNE_WOOD,
            swatch_rgb: [132, 98, 76],
        });
        push(BlockDefinition {
            id: CLOUDSTONE,
            name: "cloudstone",
            display_ko: "구름석",
            display_en: "Cloudstone",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.62,
            metallic: 0.0,
            specular: 0.34,
            emission: 0.0,
            light_level: 0,
            top_layer: CLOUDSTONE,
            side_layer: CLOUDSTONE,
            bottom_layer: CLOUDSTONE,
            swatch_rgb: [228, 232, 240],
        });
        push(BlockDefinition {
            id: PRISM_TILE,
            name: "prism_tile",
            display_ko: "프리즘 타일",
            display_en: "Prism Tile",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.22,
            metallic: 0.24,
            specular: 0.80,
            emission: 1.2,
            light_level: 10,
            top_layer: PRISM_TILE,
            side_layer: PRISM_TILE,
            bottom_layer: PRISM_TILE,
            swatch_rgb: [174, 134, 238],
        });
        push(BlockDefinition {
            id: AMBER_LANTERN,
            name: "amber_lantern",
            display_ko: "호박 등불",
            display_en: "Amber Lantern",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.22,
            metallic: 0.12,
            specular: 0.72,
            emission: 6.5,
            light_level: 15,
            top_layer: AMBER_LANTERN_TOP,
            side_layer: AMBER_LANTERN,
            bottom_layer: AMBER_LANTERN_TOP,
            swatch_rgb: [255, 172, 68],
        });
        push(BlockDefinition {
            id: BLOOMING_VINE,
            name: "blooming_vine",
            display_ko: "꽃덩굴",
            display_en: "Blooming Vine",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: true,
            is_glass: false,
            roughness: 0.80,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.85,
            light_level: 8,
            top_layer: BLOOMING_VINE,
            side_layer: BLOOMING_VINE,
            bottom_layer: BLOOMING_VINE,
            swatch_rgb: [228, 138, 176],
        });
        push(BlockDefinition {
            id: SILVERLEAF,
            name: "silverleaf",
            display_ko: "은빛 잎",
            display_en: "Silverleaf",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.58,
            metallic: 0.08,
            specular: 0.52,
            emission: 0.5,
            light_level: 6,
            top_layer: SILVERLEAF,
            side_layer: SILVERLEAF,
            bottom_layer: SILVERLEAF,
            swatch_rgb: [176, 214, 212],
        });
        push(BlockDefinition {
            id: DREAM_SAND,
            name: "dream_sand",
            display_ko: "꿈결 모래",
            display_en: "Dream Sand",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.70,
            metallic: 0.02,
            specular: 0.34,
            emission: 0.4,
            light_level: 5,
            top_layer: DREAM_SAND,
            side_layer: DREAM_SAND,
            bottom_layer: DREAM_SAND,
            swatch_rgb: [232, 198, 224],
        });

        // Earth biome & architectural blocks (38..59)
        push(BlockDefinition {
            id: BIRCH_LOG,
            name: "birch_log",
            display_ko: "자작나무 원목",
            display_en: "Birch Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: BIRCH_LOG_TOP,
            side_layer: BIRCH_LOG,
            bottom_layer: BIRCH_LOG_TOP,
            swatch_rgb: [224, 218, 206],
        });
        push(BlockDefinition {
            id: BIRCH_LEAVES,
            name: "birch_leaves",
            display_ko: "자작나무 잎",
            display_en: "Birch Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.78,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: BIRCH_LEAVES,
            side_layer: BIRCH_LEAVES,
            bottom_layer: BIRCH_LEAVES,
            swatch_rgb: [128, 178, 72],
        });
        push(BlockDefinition {
            id: CHERRY_LOG,
            name: "cherry_log",
            display_ko: "벚나무 원목",
            display_en: "Cherry Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: CHERRY_LOG_TOP,
            side_layer: CHERRY_LOG,
            bottom_layer: CHERRY_LOG_TOP,
            swatch_rgb: [94, 58, 62],
        });
        push(BlockDefinition {
            id: CHERRY_LEAVES,
            name: "cherry_leaves",
            display_ko: "벚꽃 잎",
            display_en: "Cherry Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.76,
            metallic: 0.0,
            specular: 0.26,
            emission: 0.0,
            light_level: 0,
            top_layer: CHERRY_LEAVES,
            side_layer: CHERRY_LEAVES,
            bottom_layer: CHERRY_LEAVES,
            swatch_rgb: [246, 178, 206],
        });
        push(BlockDefinition {
            id: AUTUMN_LEAVES_RED,
            name: "autumn_leaves_red",
            display_ko: "붉은 단풍잎",
            display_en: "Crimson Maple Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.80,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: AUTUMN_LEAVES_RED,
            side_layer: AUTUMN_LEAVES_RED,
            bottom_layer: AUTUMN_LEAVES_RED,
            swatch_rgb: [212, 74, 48],
        });
        push(BlockDefinition {
            id: AUTUMN_LEAVES_GOLD,
            name: "autumn_leaves_gold",
            display_ko: "황금 은행잎",
            display_en: "Golden Ginkgo Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.78,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: AUTUMN_LEAVES_GOLD,
            side_layer: AUTUMN_LEAVES_GOLD,
            bottom_layer: AUTUMN_LEAVES_GOLD,
            swatch_rgb: [238, 176, 52],
        });
        push(BlockDefinition {
            id: ACACIA_LOG,
            name: "acacia_log",
            display_ko: "아카시아 원목",
            display_en: "Acacia Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: ACACIA_LOG_TOP,
            side_layer: ACACIA_LOG,
            bottom_layer: ACACIA_LOG_TOP,
            swatch_rgb: [122, 114, 104],
        });
        push(BlockDefinition {
            id: ACACIA_LEAVES,
            name: "acacia_leaves",
            display_ko: "아카시아 잎",
            display_en: "Acacia Leaves",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.82,
            metallic: 0.0,
            specular: 0.20,
            emission: 0.0,
            light_level: 0,
            top_layer: ACACIA_LEAVES,
            side_layer: ACACIA_LEAVES,
            bottom_layer: ACACIA_LEAVES,
            swatch_rgb: [122, 148, 66],
        });
        push(BlockDefinition {
            id: PALM_LOG,
            name: "palm_log",
            display_ko: "야자나무 원목",
            display_en: "Palm Log",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: PALM_LOG_TOP,
            side_layer: PALM_LOG,
            bottom_layer: PALM_LOG_TOP,
            swatch_rgb: [138, 108, 76],
        });
        push(BlockDefinition {
            id: PALM_LEAVES,
            name: "palm_leaves",
            display_ko: "야자나무 잎",
            display_en: "Palm Fronds",
            category: BlockCategory::Nature,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: true,
            is_glass: false,
            roughness: 0.78,
            metallic: 0.0,
            specular: 0.26,
            emission: 0.0,
            light_level: 0,
            top_layer: PALM_LEAVES,
            side_layer: PALM_LEAVES,
            bottom_layer: PALM_LEAVES,
            swatch_rgb: [72, 162, 74],
        });
        push(BlockDefinition {
            id: TERRACOTTA_RED,
            name: "terracotta_red",
            display_ko: "붉은 테라코타",
            display_en: "Red Terracotta",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: TERRACOTTA_RED,
            side_layer: TERRACOTTA_RED,
            bottom_layer: TERRACOTTA_RED,
            swatch_rgb: [176, 86, 62],
        });
        push(BlockDefinition {
            id: TERRACOTTA_OCHRE,
            name: "terracotta_ochre",
            display_ko: "황토 테라코타",
            display_en: "Ochre Terracotta",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: TERRACOTTA_OCHRE,
            side_layer: TERRACOTTA_OCHRE,
            bottom_layer: TERRACOTTA_OCHRE,
            swatch_rgb: [204, 134, 78],
        });
        push(BlockDefinition {
            id: TERRACOTTA_CREAM,
            name: "terracotta_cream",
            display_ko: "크림 테라코타",
            display_en: "Cream Terracotta",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.82,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: TERRACOTTA_CREAM,
            side_layer: TERRACOTTA_CREAM,
            bottom_layer: TERRACOTTA_CREAM,
            swatch_rgb: [226, 198, 166],
        });
        push(BlockDefinition {
            id: SANDSTONE,
            name: "sandstone",
            display_ko: "사암",
            display_en: "Sandstone",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.84,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: SANDSTONE_TOP,
            side_layer: SANDSTONE,
            bottom_layer: SANDSTONE_TOP,
            swatch_rgb: [214, 190, 136],
        });
        push(BlockDefinition {
            id: BASALT,
            name: "basalt",
            display_ko: "현무암",
            display_en: "Basalt",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.86,
            metallic: 0.0,
            specular: 0.26,
            emission: 0.0,
            light_level: 0,
            top_layer: BASALT_TOP,
            side_layer: BASALT,
            bottom_layer: BASALT_TOP,
            swatch_rgb: [64, 68, 76],
        });
        push(BlockDefinition {
            id: SAVANNA_GRASS,
            name: "savanna_grass",
            display_ko: "사바나 잔디",
            display_en: "Savanna Grass",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.88,
            metallic: 0.0,
            specular: 0.18,
            emission: 0.0,
            light_level: 0,
            top_layer: SAVANNA_GRASS_TOP,
            side_layer: SAVANNA_GRASS_SIDE,
            bottom_layer: DIRT,
            swatch_rgb: [174, 162, 74],
        });
        push(BlockDefinition {
            id: CORAL_WARM,
            name: "coral_warm",
            display_ko: "산호석 (코랄)",
            display_en: "Warm Coral Block",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.72,
            metallic: 0.0,
            specular: 0.28,
            emission: 0.25,
            light_level: 3,
            top_layer: CORAL_WARM,
            side_layer: CORAL_WARM,
            bottom_layer: CORAL_WARM,
            swatch_rgb: [238, 118, 128],
        });
        push(BlockDefinition {
            id: CORAL_TEAL,
            name: "coral_teal",
            display_ko: "바다 산호석",
            display_en: "Teal Coral Block",
            category: BlockCategory::Decorative,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.72,
            metallic: 0.0,
            specular: 0.28,
            emission: 0.25,
            light_level: 3,
            top_layer: CORAL_TEAL,
            side_layer: CORAL_TEAL,
            bottom_layer: CORAL_TEAL,
            swatch_rgb: [64, 198, 184],
        });
        push(BlockDefinition {
            id: MOSS_BLOCK,
            name: "moss_block",
            display_ko: "이끼 블록",
            display_en: "Moss Block",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.92,
            metallic: 0.0,
            specular: 0.16,
            emission: 0.0,
            light_level: 0,
            top_layer: MOSS_BLOCK,
            side_layer: MOSS_BLOCK,
            bottom_layer: MOSS_BLOCK,
            swatch_rgb: [88, 134, 62],
        });
        push(BlockDefinition {
            id: OAK_PLANKS,
            name: "oak_planks",
            display_ko: "참나무 판자",
            display_en: "Oak Planks",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.78,
            metallic: 0.0,
            specular: 0.24,
            emission: 0.0,
            light_level: 0,
            top_layer: OAK_PLANKS,
            side_layer: OAK_PLANKS,
            bottom_layer: OAK_PLANKS,
            swatch_rgb: [178, 136, 86],
        });
        push(BlockDefinition {
            id: COBBLESTONE,
            name: "cobblestone",
            display_ko: "조약돌",
            display_en: "Cobblestone",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.86,
            metallic: 0.0,
            specular: 0.22,
            emission: 0.0,
            light_level: 0,
            top_layer: COBBLESTONE,
            side_layer: COBBLESTONE,
            bottom_layer: COBBLESTONE,
            swatch_rgb: [122, 126, 132],
        });
        push(BlockDefinition {
            id: CLEAR_GLASS,
            name: "clear_glass",
            display_ko: "투명 유리",
            display_en: "Clear Glass",
            category: BlockCategory::Building,
            solid: true,
            opaque: false,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: true,
            roughness: 0.04,
            metallic: 0.0,
            specular: 1.0,
            emission: 0.0,
            light_level: 0,
            top_layer: CLEAR_GLASS,
            side_layer: CLEAR_GLASS,
            bottom_layer: CLEAR_GLASS,
            swatch_rgb: [204, 232, 246],
        });

        // Dimension & portal blocks (60..63)
        push(BlockDefinition {
            id: block_id::MAGMA,
            name: "magma",
            display_ko: "용암석",
            display_en: "Ember Magma",
            category: BlockCategory::Nature,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.48,
            metallic: 0.0,
            specular: 0.35,
            emission: 5.5,
            light_level: 14,
            top_layer: tex_layer::MAGMA,
            side_layer: tex_layer::MAGMA,
            bottom_layer: tex_layer::MAGMA,
            swatch_rgb: [244, 112, 34],
        });
        push(BlockDefinition {
            id: block_id::OBSIDIAN,
            name: "obsidian",
            display_ko: "흑요석",
            display_en: "Obsidian",
            category: BlockCategory::Building,
            solid: true,
            opaque: true,
            liquid: false,
            collidable: true,
            is_leaf: false,
            is_glass: false,
            roughness: 0.24,
            metallic: 0.08,
            specular: 0.80,
            emission: 0.0,
            light_level: 0,
            top_layer: tex_layer::OBSIDIAN,
            side_layer: tex_layer::OBSIDIAN,
            bottom_layer: tex_layer::OBSIDIAN,
            swatch_rgb: [42, 26, 68],
        });
        push(BlockDefinition {
            id: block_id::RIFT_PORTAL,
            name: "rift_portal",
            display_ko: "심연 차원문",
            display_en: "Ember Rift Portal",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: true,
            roughness: 0.12,
            metallic: 0.0,
            specular: 0.90,
            emission: 0.0,
            light_level: 0,
            top_layer: tex_layer::RIFT_PORTAL,
            side_layer: tex_layer::RIFT_PORTAL,
            bottom_layer: tex_layer::RIFT_PORTAL,
            swatch_rgb: [192, 68, 224],
        });
        push(BlockDefinition {
            id: block_id::AETHER_PORTAL,
            name: "aether_portal",
            display_ko: "천공 차원문",
            display_en: "Aether Sky Portal",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: true,
            roughness: 0.10,
            metallic: 0.0,
            specular: 0.92,
            emission: 0.0,
            light_level: 0,
            top_layer: tex_layer::AETHER_PORTAL,
            side_layer: tex_layer::AETHER_PORTAL,
            bottom_layer: tex_layer::AETHER_PORTAL,
            swatch_rgb: [88, 224, 248],
        });

        // Flowing water levels (64..=71)
        let water_names = [
            (WATER_FLOW_1, "water_flow_1"),
            (WATER_FLOW_2, "water_flow_2"),
            (WATER_FLOW_3, "water_flow_3"),
            (WATER_FLOW_4, "water_flow_4"),
            (WATER_FLOW_5, "water_flow_5"),
            (WATER_FLOW_6, "water_flow_6"),
            (WATER_FLOW_7, "water_flow_7"),
            (WATER_FALLING, "water_falling"),
        ];
        for (id, nm) in water_names {
            push(BlockDefinition {
                id,
                name: nm,
                display_ko: "흐르는 물",
                display_en: "Flowing Water",
                category: BlockCategory::Nature,
                solid: false,
                opaque: false,
                liquid: true,
                collidable: false,
                is_leaf: false,
                is_glass: false,
                roughness: 0.05,
                metallic: 0.0,
                specular: 0.90,
                emission: 0.0,
                light_level: 0,
                top_layer: WATER as u16,
                side_layer: WATER as u16,
                bottom_layer: WATER as u16,
                swatch_rgb: [36, 136, 178],
            });
        }

        // Lava source & flowing states (72..=80)
        let lava_names = [
            (block_id::LAVA, "lava", "용암", "Lava"),
            (LAVA_FLOW_1, "lava_flow_1", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_2, "lava_flow_2", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_3, "lava_flow_3", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_4, "lava_flow_4", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_5, "lava_flow_5", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_6, "lava_flow_6", "흐르는 용암", "Flowing Lava"),
            (LAVA_FLOW_7, "lava_flow_7", "흐르는 용암", "Flowing Lava"),
            (LAVA_FALLING, "lava_falling", "떨어지는 용암", "Falling Lava"),
        ];
        for (id, nm, ko, en) in lava_names {
            push(BlockDefinition {
                id,
                name: nm,
                display_ko: ko,
                display_en: en,
                category: BlockCategory::Nature,
                solid: false,
                opaque: false,
                liquid: true,
                collidable: false,
                is_leaf: false,
                is_glass: false,
                roughness: 0.25,
                metallic: 0.0,
                specular: 0.40,
                emission: 7.2,
                light_level: 15,
                top_layer: tex_layer::LAVA,
                side_layer: tex_layer::LAVA,
                bottom_layer: tex_layer::LAVA,
                swatch_rgb: [255, 118, 22],
            });
        }

        // Buckets (81..=83)
        push(BlockDefinition {
            id: BUCKET_EMPTY,
            name: "bucket",
            display_ko: "빈 양동이",
            display_en: "Bucket",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: false,
            roughness: 0.30,
            metallic: 0.85,
            specular: 0.80,
            emission: 0.0,
            light_level: 0,
            top_layer: IRON_ORE as u16,
            side_layer: IRON_ORE as u16,
            bottom_layer: IRON_ORE as u16,
            swatch_rgb: [192, 198, 208],
        });
        push(BlockDefinition {
            id: BUCKET_WATER,
            name: "water_bucket",
            display_ko: "물 양동이",
            display_en: "Water Bucket",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: false,
            roughness: 0.25,
            metallic: 0.70,
            specular: 0.85,
            emission: 0.0,
            light_level: 0,
            top_layer: WATER as u16,
            side_layer: WATER as u16,
            bottom_layer: IRON_ORE as u16,
            swatch_rgb: [64, 178, 232],
        });
        push(BlockDefinition {
            id: BUCKET_LAVA,
            name: "lava_bucket",
            display_ko: "용암 양동이",
            display_en: "Lava Bucket",
            category: BlockCategory::Decorative,
            solid: false,
            opaque: false,
            liquid: false,
            collidable: false,
            is_leaf: false,
            is_glass: false,
            roughness: 0.25,
            metallic: 0.70,
            specular: 0.85,
            emission: 3.5,
            light_level: 0,
            top_layer: tex_layer::LAVA,
            side_layer: tex_layer::LAVA,
            bottom_layer: IRON_ORE as u16,
            swatch_rgb: [255, 134, 38],
        });

        // Real flora blocks (84..=95)
        let flora_defs: [(BlockId, &str, &str, &str, u16, [u8; 3]); 12] = [
            (TALL_GRASS, "tall_grass", "들풀", "Tall Grass", FLORA_TALL_GRASS, [96, 158, 66]),
            (WILDFLOWER_GOLD, "wildflower_gold", "황금 들꽃", "Gold Wildflower", FLORA_WILDFLOWER_GOLD, [242, 204, 62]),
            (WILDFLOWER_BLUE, "wildflower_blue", "푸른 들꽃", "Blue Wildflower", FLORA_WILDFLOWER_BLUE, [92, 164, 240]),
            (WILDFLOWER_CORAL, "wildflower_coral", "산호 들꽃", "Coral Wildflower", FLORA_WILDFLOWER_CORAL, [242, 118, 128]),
            (FOREST_FERN, "forest_fern", "숲 고사리", "Forest Fern", FLORA_FOREST_FERN, [74, 136, 58]),
            (REED, "reed", "갈대", "Reed", FLORA_REED, [166, 152, 92]),
            (SAVANNA_TALL_GRASS, "savanna_tall_grass", "사바나 풀", "Savanna Grass", FLORA_SAVANNA_GRASS, [186, 162, 74]),
            (DRY_SHRUB, "dry_shrub", "마른 관목", "Dry Shrub", FLORA_DRY_SHRUB, [154, 124, 78]),
            (MUSHROOM, "mushroom", "버섯", "Mushroom", FLORA_MUSHROOM, [206, 86, 68]),
            (LILY_PAD, "lily_pad", "연잎", "Lily Pad", FLORA_LILY_PAD, [66, 146, 74]),
            (KELP, "kelp", "다시마", "Kelp", FLORA_KELP, [48, 128, 86]),
            (PETAL_CARPET, "petal_carpet", "꽃잎 양탄자", "Petal Carpet", FLORA_PETAL_CARPET, [246, 178, 206]),
        ];
        for (id, nm, ko, en, layer, swatch) in flora_defs {
            push(BlockDefinition {
                id,
                name: nm,
                display_ko: ko,
                display_en: en,
                category: BlockCategory::Nature,
                solid: false,
                opaque: false,
                liquid: false,
                collidable: false,
                is_leaf: false,
                is_glass: false,
                roughness: 0.85,
                metallic: 0.0,
                specular: 0.14,
                emission: 0.0,
                light_level: 0,
                top_layer: layer,
                side_layer: layer,
                bottom_layer: layer,
                swatch_rgb: swatch,
            });
        }

        drop(push);
        blocks.push(BlockDefinition {
            id: GARDEN_SOIL, name: "garden_soil", display_ko: "고른 밭흙", display_en: "Garden Soil",
            swatch_rgb: [105, 65, 40],
            ..blocks[DIRT as usize].clone()
        });
        for (id, name, ko, en, texture, swatch) in [
            (SUNGRAIN_SEEDLING, "sungrain_seedling", "햇곡 싹", "Sungrain Sprout", FLORA_TALL_GRASS, [111, 170, 76]),
            (SUNGRAIN_GREEN, "sungrain_green", "자라는 햇곡", "Young Sungrain", FLORA_REED, [154, 174, 82]),
            (SUNGRAIN_RIPE, "sungrain_ripe", "익은 햇곡", "Ripe Sungrain", FLORA_SAVANNA_GRASS, [225, 184, 89]),
        ] {
            blocks.push(BlockDefinition {
                id, name, display_ko: ko, display_en: en, swatch_rgb: swatch,
                top_layer: texture, side_layer: texture, bottom_layer: texture,
                ..blocks[TALL_GRASS as usize].clone()
            });
        }
        Self { blocks }
    }

    #[inline]
    pub fn get(&self, id: BlockId) -> &BlockDefinition {
        self.blocks.get(id as usize).unwrap_or(&self.blocks[0])
    }

    pub fn find(&self, name: &str) -> BlockId {
        self.blocks
            .iter()
            .find(|b| b.name == name)
            .map(|b| b.id)
            .unwrap_or(block_id::AIR)
    }

    pub fn find_fuzzy(&self, query: &str) -> Option<BlockId> {
        let q = query.trim().to_lowercase();
        let stripped = q.strip_prefix("minecraft:").unwrap_or(&q);
        let mapped = match stripped {
            "grass_block" => "grass",
            "bucket" | "empty_bucket" => "bucket",
            "water_bucket" => "water_bucket",
            "lava_bucket" => "lava_bucket",
            "tall_grass" | "short_grass" => "tall_grass",
            "oak_log" => "log",
            "oak_leaves" => "leaves",
            "glass" => "clear_glass",
            "lantern" => "amber_lantern",
            "glowstone" => "glow_crystal",
            other => other,
        };
        if let Some(b) = self.blocks.iter().find(|b| b.name == mapped) {
            return Some(b.id);
        }
        if let Some(b) = self
            .blocks
            .iter()
            .find(|b| b.display_en.eq_ignore_ascii_case(mapped) || b.display_ko == query.trim())
        {
            return Some(b.id);
        }
        self.blocks
            .iter()
            .find(|b| {
                b.name.contains(mapped)
                    || b.display_en.to_lowercase().contains(mapped)
                    || b.display_ko.contains(query.trim())
            })
            .map(|b| b.id)
    }

    pub fn all(&self) -> &[BlockDefinition] {
        &self.blocks
    }

    pub fn placeable_blocks(&self) -> impl Iterator<Item = &BlockDefinition> {
        self.blocks.iter().filter(|b| is_placeable(b.id))
    }
}
