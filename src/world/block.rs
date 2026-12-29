use crate::world::rail::{is_booster, is_rail};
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
    // Survival crafting stations and furnishings (100..=103)
    pub const WORKBENCH: BlockId = 100;
    pub const KILN: BlockId = 101;
    pub const BEDROLL: BlockId = 102;
    pub const WOOL: BlockId = 103;
    // Adventure blocks (104..=106)
    pub const TREASURE_CHEST: BlockId = 104;
    pub const CRATE: BlockId = 105;
    pub const BRICKS: BlockId = 106;
    pub const SPRING_PAD: BlockId = 107;
    pub const BLAST_BARREL: BlockId = 108;
    pub const CONCRETE: BlockId = 109;
    pub const ASPHALT: BlockId = 110;
    pub const ROAD_MARKING: BlockId = 111;
    pub const STEEL_FRAME: BlockId = 112;
    pub const CURTAIN_WALL: BlockId = 113;
    pub const LIT_WINDOW: BlockId = 114;
    pub const NEON_SIGN: BlockId = 115;
    pub const SOLAR_PANEL: BlockId = 116;
    pub const SERVER_RACK: BlockId = 117;
    pub const MACHINE_BLOCK: BlockId = 118;
    pub const SCAFFOLD: BlockId = 119;
    // Homesteading and resonance circuits (120..=133)
    pub const STORAGE_BOX: BlockId = 120;
    pub const DOOR_CLOSED: BlockId = 121;
    pub const DOOR_OPEN: BlockId = 122;
    pub const LADDER: BlockId = 123;
    pub const LEVER_OFF: BlockId = 124;
    pub const LEVER_ON: BlockId = 125;
    pub const WIRE_OFF: BlockId = 126;
    pub const WIRE_ON: BlockId = 127;
    pub const PLATE_OFF: BlockId = 128;
    pub const PLATE_ON: BlockId = 129;
    pub const LAMP_OFF: BlockId = 130;
    pub const LAMP_ON: BlockId = 131;
    pub const HERB_CAULDRON: BlockId = 132;
    pub const INSCRIPTION_TABLE: BlockId = 133;
    pub const BOOKSHELF: BlockId = 134;
    // Metropolis facades, streets and lifts (135..=145)
    pub const GLASS_DARK: BlockId = 135;
    pub const GLASS_BRONZE: BlockId = 136;
    pub const GLASS_TEAL: BlockId = 137;
    pub const HOME_WINDOW: BlockId = 138;
    pub const PANEL_WHITE: BlockId = 139;
    pub const PANEL_DARK: BlockId = 140;
    pub const NEON_CYAN: BlockId = 141;
    pub const NEON_AMBER: BlockId = 142;
    pub const ROAD_LINE_X: BlockId = 143;
    pub const ROAD_LINE_Z: BlockId = 144;
    pub const LIFT: BlockId = 145;
    // Adventure and building staples (146..=161)
    pub const TORCH: BlockId = 146;
    pub const FENCE: BlockId = 147;
    pub const DUSK_ALTAR: BlockId = 148;
    pub const DUSK_CORE: BlockId = 149;
    /// First of twelve painted blocks.
    pub const PAINT: BlockId = 150;
    /// First of the slab and stair states: six per material, see `shape_of`.
    pub const SHAPED: BlockId = 162;
    /// First id after the slabs and stairs.
    pub const SHAPED_END: BlockId = 210;
    // Natural rock and ground (210..216)
    pub const PALE_ROCK: BlockId = 210;
    pub const MOSSY_ROCK: BlockId = 211;
    pub const SLATE: BlockId = 212;
    pub const SNOWY_GRASS: BlockId = 213;
    pub const FOREST_FLOOR: BlockId = 214;
    pub const RED_SAND: BlockId = 215;
    pub const GLACIER_ICE: BlockId = 216;
    // Paired beds, clockwise from +X. BEDROLL remains the item and legacy single bed.
    pub const BED_FOOT: BlockId = 217;
    pub const BED_HEAD: BlockId = 221;
    /// First of ten rail pieces: two level, four rising, four curved. See `world::rail`.
    pub const RAIL: BlockId = 225;
    /// First of six unpowered and six powered booster pieces.
    pub const BOOSTER_RAIL: BlockId = 235;
    pub const BLOCK_COUNT: usize = 247;
}

pub const PAINT_COUNT: usize = 12;
/// Linear-ish display colors of the painted blocks, in block order.
pub const PAINTS: [(&str, &str, &str, [u8; 3]); PAINT_COUNT] = [
    ("white_paint", "하얀 색블록", "White Block", [236, 238, 240]),
    ("gray_paint", "회색 색블록", "Gray Block", [138, 144, 152]),
    ("black_paint", "검은 색블록", "Black Block", [34, 36, 42]),
    ("red_paint", "빨간 색블록", "Red Block", [206, 54, 50]),
    ("orange_paint", "주황 색블록", "Orange Block", [238, 126, 40]),
    ("yellow_paint", "노란 색블록", "Yellow Block", [246, 204, 62]),
    ("lime_paint", "연두 색블록", "Lime Block", [142, 206, 66]),
    ("green_paint", "초록 색블록", "Green Block", [50, 134, 76]),
    ("cyan_paint", "청록 색블록", "Cyan Block", [48, 178, 190]),
    ("blue_paint", "파란 색블록", "Blue Block", [54, 98, 206]),
    ("purple_paint", "보라 색블록", "Purple Block", [136, 78, 196]),
    ("pink_paint", "분홍 색블록", "Pink Block", [240, 142, 184]),
];

/// Materials that come as slabs and stairs.
pub const SHAPE_MATERIALS: [(BlockId, &str, &str, &str, &str, &str, &str); 8] = [
    (block_id::OAK_PLANKS, "plank_slab", "판자 반블록", "Plank Slab", "plank_stairs", "판자 계단", "Plank Stairs"),
    (block_id::COBBLESTONE, "cobble_slab", "조약돌 반블록", "Cobble Slab", "cobble_stairs", "조약돌 계단", "Cobble Stairs"),
    (block_id::BRICKS, "brick_slab", "벽돌 반블록", "Brick Slab", "brick_stairs", "벽돌 계단", "Brick Stairs"),
    (block_id::LIMESTONE, "limestone_slab", "석회암 반블록", "Limestone Slab", "limestone_stairs", "석회암 계단", "Limestone Stairs"),
    (block_id::CONCRETE, "concrete_slab", "콘크리트 반블록", "Concrete Slab", "concrete_stairs", "콘크리트 계단", "Concrete Stairs"),
    (block_id::SANDSTONE, "sandstone_slab", "사암 반블록", "Sandstone Slab", "sandstone_stairs", "사암 계단", "Sandstone Stairs"),
    (block_id::MOSS_BRICK, "moss_slab", "이끼벽돌 반블록", "Moss Brick Slab", "moss_stairs", "이끼벽돌 계단", "Moss Brick Stairs"),
    (block_id::DEEPSLATE, "deepslate_slab", "심층암 반블록", "Deepslate Slab", "deepslate_stairs", "심층암 계단", "Deepslate Stairs"),
];

/// Form of a slab or stair block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    LowSlab,
    HighSlab,
    /// Stairs that climb toward +X, -X, +Z or -Z.
    Stairs(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedPart {
    pub head: bool,
    pub turns: u8,
}

impl BedPart {
    pub fn facing(yaw: f64) -> Self {
        let turns = (yaw / std::f64::consts::FRAC_PI_2).round().rem_euclid(4.0) as u8;
        Self { head: false, turns }
    }

    pub fn from_id(id: BlockId) -> Option<Self> {
        (block_id::BED_FOOT..=block_id::BED_HEAD + 3).contains(&id).then(|| Self {
            head: id >= block_id::BED_HEAD,
            turns: ((id - block_id::BED_FOOT) % 4) as u8,
        })
    }

    pub fn id(self) -> BlockId {
        (if self.head { block_id::BED_HEAD } else { block_id::BED_FOOT }) + BlockId::from(self.turns % 4)
    }

    pub fn partner(self, p: super::types::IVec3) -> (super::types::IVec3, BlockId) {
        let (dx, dz) = [(1, 0), (0, 1), (-1, 0), (0, -1)][usize::from(self.turns % 4)];
        let sign = if self.head { -1 } else { 1 };
        (super::types::IVec3::new(p.x + sign * dx, p.y, p.z + sign * dz), Self { head: !self.head, ..self }.id())
    }
}

#[inline]
pub const fn is_bed(id: BlockId) -> bool {
    id == block_id::BEDROLL || (id >= block_id::BED_FOOT && id <= block_id::BED_HEAD + 3)
}

/// Material index and form of a slab or stair state.
#[inline]
pub const fn shape_of(id: BlockId) -> Option<(usize, Shape)> {
    if id < block_id::SHAPED || id >= block_id::SHAPED_END {
        return None;
    }
    let n = id - block_id::SHAPED;
    let form = n % 6;
    Some((
        (n / 6) as usize,
        match form {
            0 => Shape::LowSlab,
            1 => Shape::HighSlab,
            _ => Shape::Stairs(form as u8 - 2),
        },
    ))
}

/// Whether the half-block cell (each axis 0 or 1) of a collidable block is solid.
#[inline]
pub const fn half_solid(id: BlockId, hx: i32, hy: i32, hz: i32) -> bool {
    if is_bed(id) { return hy == 0; }
    match shape_of(id) {
        None => true,
        Some((_, Shape::LowSlab)) => hy == 0,
        Some((_, Shape::HighSlab)) => hy == 1,
        Some((_, Shape::Stairs(dir))) => {
            hy == 0 || match dir {
                0 => hx == 1,
                1 => hx == 0,
                2 => hz == 1,
                _ => hz == 0,
            }
        }
    }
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
    pub const WORKBENCH_TOP: u16 = 91;
    pub const WORKBENCH_SIDE: u16 = 92;
    pub const KILN_TOP: u16 = 93;
    pub const KILN_SIDE: u16 = 94;
    pub const BEDROLL_TOP: u16 = 95;
    pub const BEDROLL_SIDE: u16 = 96;
    pub const WOOL_FIBER: u16 = 97;
    pub const CHEST_TOP: u16 = 98;
    pub const CHEST_SIDE: u16 = 99;
    pub const CRATE_SIDE: u16 = 100;
    pub const BRICKS: u16 = 101;
    pub const SPRING_TOP: u16 = 102;
    pub const SPRING_SIDE: u16 = 103;
    pub const BARREL_TOP: u16 = 104;
    pub const BARREL_SIDE: u16 = 105;
    pub const CONCRETE: u16 = 106;
    pub const ASPHALT: u16 = 107;
    pub const ROAD_MARKING: u16 = 108;
    pub const STEEL_FRAME: u16 = 109;
    pub const CURTAIN_WALL: u16 = 110;
    pub const LIT_WINDOW: u16 = 111;
    pub const NEON_SIGN: u16 = 112;
    pub const SOLAR_PANEL: u16 = 113;
    pub const SERVER_RACK: u16 = 114;
    pub const MACHINE_SIDE: u16 = 115;
    pub const SCAFFOLD: u16 = 116;
    pub const STORAGE_TOP: u16 = 117;
    pub const STORAGE_SIDE: u16 = 118;
    pub const DOOR: u16 = 119;
    pub const LADDER: u16 = 120;
    pub const LEVER_HANDLE: u16 = 121;
    pub const WIRE_OFF: u16 = 122;
    pub const WIRE_ON: u16 = 123;
    pub const LAMP_OFF: u16 = 124;
    pub const LAMP_ON: u16 = 125;
    pub const CAULDRON_TOP: u16 = 126;
    pub const CAULDRON_SIDE: u16 = 127;
    pub const INSCRIBE_TOP: u16 = 128;
    pub const INSCRIBE_SIDE: u16 = 129;
    pub const BOOKSHELF: u16 = 130;
    pub const GLASS_DARK: u16 = 131;
    pub const GLASS_BRONZE: u16 = 132;
    pub const GLASS_TEAL: u16 = 133;
    pub const HOME_WINDOW: u16 = 134;
    pub const PANEL_WHITE: u16 = 135;
    pub const PANEL_DARK: u16 = 136;
    pub const NEON_CYAN: u16 = 137;
    pub const NEON_AMBER: u16 = 138;
    pub const ROAD_LINE_X: u16 = 139;
    pub const ROAD_LINE_Z: u16 = 140;
    pub const LIFT: u16 = 141;
    pub const TORCH_FLAME: u16 = 142;
    pub const ALTAR_TOP: u16 = 143;
    pub const ALTAR_SIDE: u16 = 144;
    pub const DUSK_CORE: u16 = 145;
    pub const PAINT: u16 = 146;
    pub const PALE_ROCK: u16 = 158;
    pub const MOSSY_ROCK: u16 = 159;
    pub const SLATE: u16 = 160;
    pub const SNOWY_GRASS_SIDE: u16 = 161;
    pub const FOREST_FLOOR_TOP: u16 = 162;
    pub const FOREST_FLOOR_SIDE: u16 = 163;
    pub const RED_SAND: u16 = 164;
    pub const GLACIER_ICE: u16 = 165;
    pub const PALE_ROCK_TOP: u16 = 166;
    pub const TERRACOTTA_RED_TOP: u16 = 167;
    pub const TERRACOTTA_OCHRE_TOP: u16 = 168;
    pub const TERRACOTTA_CREAM_TOP: u16 = 169;
    pub const RAIL_STEEL: u16 = 170;
    pub const RAIL_GOLD: u16 = 171;
    pub const TEXTURE_LAYER_COUNT: u32 = 172;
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

/// Blocks drawn as small boxes instead of full cubes (doors, ladders, circuit parts).
#[inline]
pub const fn is_shaped(id: BlockId) -> bool {
    (id >= block_id::DOOR_CLOSED && id <= block_id::PLATE_ON)
        || (id >= block_id::LIFT && id <= block_id::FENCE)
        || is_bed(id) || is_rail(id) || shape_of(id).is_some()
}

/// Shaft blocks the player climbs: ladders by hand, lifts at speed.
#[inline]
pub const fn is_climbable(id: BlockId) -> bool {
    id == block_id::LADDER || id == block_id::LIFT
}

/// Parts of a resonance circuit: they carry, emit or react to a signal.
#[inline]
pub const fn is_circuit(id: BlockId) -> bool {
    matches!(
        id,
        block_id::LEVER_OFF
            | block_id::LEVER_ON
            | block_id::WIRE_OFF
            | block_id::WIRE_ON
            | block_id::PLATE_OFF
            | block_id::PLATE_ON
            | block_id::LAMP_OFF
            | block_id::LAMP_ON
            | block_id::DOOR_CLOSED
            | block_id::DOOR_OPEN
            | block_id::BLAST_BARREL
    ) || is_rail(id)
}

/// The item a block state stands for (lit, open or powered variants map to their base).
#[inline]
pub const fn base_state(id: BlockId) -> BlockId {
    match id {
        id if is_bed(id) => block_id::BEDROLL,
        id if is_booster(id) => block_id::BOOSTER_RAIL,
        id if is_rail(id) => block_id::RAIL,
        block_id::DOOR_OPEN => block_id::DOOR_CLOSED,
        block_id::LEVER_ON => block_id::LEVER_OFF,
        block_id::WIRE_ON => block_id::WIRE_OFF,
        block_id::PLATE_ON => block_id::PLATE_OFF,
        block_id::LAMP_ON => block_id::LAMP_OFF,
        other => match shape_of(other) {
            Some((_, Shape::HighSlab)) => other - 1,
            Some((_, Shape::Stairs(dir))) => other - dir as BlockId,
            _ => other,
        },
    }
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
    is_flora(id)
        || id == block_id::CACTUS
        || is_rail(id)
        || matches!(
            id,
            block_id::LEVER_OFF | block_id::LEVER_ON | block_id::WIRE_OFF | block_id::WIRE_ON | block_id::PLATE_OFF | block_id::PLATE_ON | block_id::TORCH
        )
}

pub fn has_valid_ground_support(id: BlockId, below: BlockId) -> bool {
    let id = if is_rail(id) { block_id::TORCH } else { id };
    match id {
        block_id::LEVER_OFF
        | block_id::LEVER_ON
        | block_id::WIRE_OFF
        | block_id::WIRE_ON
        | block_id::PLATE_OFF
        | block_id::PLATE_ON
        | block_id::TORCH => {
            below != block_id::AIR && !is_flora(below) && !is_shaped(below) && !is_fluid(below) && !is_bucket(below)
        }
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
                | block_id::FOREST_FLOOR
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
                | block_id::RED_SAND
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
                | block_id::FOREST_FLOOR
                | block_id::MOSSY_ROCK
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
            block_id::SAND | block_id::RED_SAND | block_id::DREAM_SAND | block_id::CACTUS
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
        && base_state(id) == id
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
            top_layer: TERRACOTTA_RED_TOP,
            side_layer: TERRACOTTA_RED,
            bottom_layer: TERRACOTTA_RED_TOP,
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
            top_layer: TERRACOTTA_OCHRE_TOP,
            side_layer: TERRACOTTA_OCHRE,
            bottom_layer: TERRACOTTA_OCHRE_TOP,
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
            top_layer: TERRACOTTA_CREAM_TOP,
            side_layer: TERRACOTTA_CREAM,
            bottom_layer: TERRACOTTA_CREAM_TOP,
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
        let plank = blocks[OAK_PLANKS as usize].clone();
        blocks.push(BlockDefinition {
            id: WORKBENCH, name: "workbench", display_ko: "작업대", display_en: "Workbench",
            category: BlockCategory::Building,
            top_layer: WORKBENCH_TOP, side_layer: WORKBENCH_SIDE, bottom_layer: OAK_PLANKS as u16,
            swatch_rgb: [168, 118, 70],
            ..plank.clone()
        });
        blocks.push(BlockDefinition {
            id: KILN, name: "kiln", display_ko: "화덕", display_en: "Kiln",
            category: BlockCategory::Building,
            roughness: 0.82, metallic: 0.02, specular: 0.30, emission: 2.4, light_level: 13,
            top_layer: KILN_TOP, side_layer: KILN_SIDE, bottom_layer: COBBLESTONE as u16,
            swatch_rgb: [126, 112, 104],
            ..blocks[COBBLESTONE as usize].clone()
        });
        blocks.push(BlockDefinition {
            id: BEDROLL, name: "bedroll", display_ko: "잠자리", display_en: "Bedroll",
            category: BlockCategory::Decorative,
            roughness: 0.94, specular: 0.10,
            opaque: false,
            top_layer: BEDROLL_TOP, side_layer: BEDROLL_SIDE, bottom_layer: OAK_PLANKS as u16,
            swatch_rgb: [184, 72, 64],
            ..plank.clone()
        });
        blocks.push(BlockDefinition {
            id: WOOL, name: "wool", display_ko: "양털 블록", display_en: "Wool",
            category: BlockCategory::Decorative,
            roughness: 0.97, specular: 0.08,
            top_layer: WOOL_FIBER, side_layer: WOOL_FIBER, bottom_layer: WOOL_FIBER,
            swatch_rgb: [236, 226, 206],
            ..plank.clone()
        });
        blocks.push(BlockDefinition {
            id: TREASURE_CHEST, name: "treasure_chest", display_ko: "보물 상자", display_en: "Treasure Chest",
            category: BlockCategory::Decorative,
            metallic: 0.18, specular: 0.45,
            top_layer: CHEST_TOP, side_layer: CHEST_SIDE, bottom_layer: OAK_PLANKS as u16,
            swatch_rgb: [196, 138, 56],
            ..plank.clone()
        });
        blocks.push(BlockDefinition {
            id: CRATE, name: "crate", display_ko: "나무 상자", display_en: "Crate",
            category: BlockCategory::Building,
            top_layer: CRATE_SIDE, side_layer: CRATE_SIDE, bottom_layer: CRATE_SIDE,
            swatch_rgb: [150, 104, 60],
            ..plank
        });
        blocks.push(BlockDefinition {
            id: block_id::BRICKS, name: "bricks", display_ko: "벽돌", display_en: "Bricks",
            category: BlockCategory::Building,
            top_layer: tex_layer::BRICKS, side_layer: tex_layer::BRICKS, bottom_layer: tex_layer::BRICKS,
            swatch_rgb: [168, 84, 64],
            ..blocks[COBBLESTONE as usize].clone()
        });
        let wood = blocks[OAK_PLANKS as usize].clone();
        blocks.push(BlockDefinition {
            id: SPRING_PAD, name: "spring_pad", display_ko: "탄성 발판", display_en: "Spring Pad",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::SPRING_TOP, side_layer: tex_layer::SPRING_SIDE, bottom_layer: OAK_PLANKS as u16,
            swatch_rgb: [70, 196, 178],
            ..wood.clone()
        });
        blocks.push(BlockDefinition {
            id: BLAST_BARREL, name: "blast_barrel", display_ko: "폭약 통", display_en: "Blast Barrel",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::BARREL_TOP, side_layer: tex_layer::BARREL_SIDE, bottom_layer: tex_layer::BARREL_TOP,
            swatch_rgb: [178, 64, 48],
            ..wood
        });
        let stone = blocks[COBBLESTONE as usize].clone();
        let city = |id: BlockId, name: &'static str, ko: &'static str, en: &'static str, top: u16, side: u16,
                    rgb: [u8; 3], rough: f32, metal: f32, emission: f32, light: u8| BlockDefinition {
            id, name, display_ko: ko, display_en: en, category: BlockCategory::Building,
            top_layer: top, side_layer: side, bottom_layer: if top == tex_layer::SOLAR_PANEL { tex_layer::STEEL_FRAME } else { top },
            swatch_rgb: rgb, roughness: rough, metallic: metal, specular: if metal > 0.5 { 0.9 } else { 0.5 },
            emission, light_level: light,
            ..stone.clone()
        };
        blocks.push(city(block_id::CONCRETE, "concrete", "콘크리트", "Concrete", tex_layer::CONCRETE, tex_layer::CONCRETE,
            [176, 176, 170], 0.85, 0.0, 0.0, 0));
        blocks.push(city(block_id::ASPHALT, "asphalt", "아스팔트", "Asphalt", tex_layer::ASPHALT, tex_layer::ASPHALT,
            [52, 54, 58], 0.9, 0.0, 0.0, 0));
        blocks.push(city(block_id::ROAD_MARKING, "road_marking", "차선 아스팔트", "Lane Asphalt", tex_layer::ROAD_MARKING, tex_layer::ASPHALT,
            [70, 68, 56], 0.85, 0.0, 0.0, 0));
        blocks.push(city(block_id::STEEL_FRAME, "steel_frame", "강철 골조", "Steel Frame", tex_layer::STEEL_FRAME, tex_layer::STEEL_FRAME,
            [118, 126, 136], 0.38, 0.85, 0.0, 0));
        blocks.push(city(block_id::CURTAIN_WALL, "curtain_wall", "유리 외벽", "Curtain Wall", tex_layer::CURTAIN_WALL, tex_layer::CURTAIN_WALL,
            [92, 140, 176], 0.08, 0.7, 0.0, 0));
        blocks.push(city(block_id::LIT_WINDOW, "lit_window", "불 켜진 창", "Lit Window", tex_layer::LIT_WINDOW, tex_layer::LIT_WINDOW,
            [236, 206, 140], 0.2, 0.1, 1.6, 0));
        blocks.push(city(block_id::NEON_SIGN, "neon_sign", "네온 간판", "Neon Sign", tex_layer::NEON_SIGN, tex_layer::NEON_SIGN,
            [236, 82, 176], 0.3, 0.0, 5.0, 10));
        blocks.push(city(block_id::SOLAR_PANEL, "solar_panel", "태양광 패널", "Solar Panel", tex_layer::SOLAR_PANEL, tex_layer::STEEL_FRAME,
            [38, 58, 108], 0.12, 0.6, 0.0, 0));
        blocks.push(city(block_id::SERVER_RACK, "server_rack", "서버 랙", "Server Rack", tex_layer::STEEL_FRAME, tex_layer::SERVER_RACK,
            [40, 44, 52], 0.3, 0.7, 2.0, 4));
        blocks.push(city(block_id::MACHINE_BLOCK, "machine_block", "공장 기계", "Factory Machine", tex_layer::STEEL_FRAME, tex_layer::MACHINE_SIDE,
            [196, 150, 54], 0.45, 0.7, 0.0, 0));
        blocks.push(city(block_id::SCAFFOLD, "scaffold", "공사 비계", "Scaffold", tex_layer::SCAFFOLD, tex_layer::SCAFFOLD,
            [214, 170, 60], 0.6, 0.5, 0.0, 0));
        // Homesteading furniture and resonance-circuit parts.
        let plank = blocks[OAK_PLANKS as usize].clone();
        let stone = blocks[COBBLESTONE as usize].clone();
        let shaped = |id: BlockId, name: &'static str, ko: &'static str, en: &'static str, layer: u16, rgb: [u8; 3],
                      collidable: bool, emission: f32, light: u8| BlockDefinition {
            id, name, display_ko: ko, display_en: en, category: BlockCategory::Decorative,
            solid: collidable, opaque: false, collidable,
            top_layer: layer, side_layer: layer, bottom_layer: layer,
            swatch_rgb: rgb, emission, light_level: light,
            ..plank.clone()
        };
        blocks.push(BlockDefinition {
            id: block_id::STORAGE_BOX, name: "storage_box", display_ko: "보관함", display_en: "Storage Box",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::STORAGE_TOP, side_layer: tex_layer::STORAGE_SIDE, bottom_layer: tex_layer::STORAGE_TOP,
            swatch_rgb: [168, 116, 62],
            ..plank.clone()
        });
        blocks.push(shaped(block_id::DOOR_CLOSED, "door", "나무 문", "Wooden Door", tex_layer::DOOR, [150, 100, 58], true, 0.0, 0));
        blocks.push(shaped(block_id::DOOR_OPEN, "door_open", "열린 나무 문", "Open Wooden Door", tex_layer::DOOR, [150, 100, 58], false, 0.0, 0));
        blocks.push(shaped(block_id::LADDER, "ladder", "사다리", "Ladder", tex_layer::LADDER, [160, 116, 70], false, 0.0, 0));
        blocks.push(shaped(block_id::LEVER_OFF, "lever", "레버", "Lever", tex_layer::LEVER_HANDLE, [120, 104, 88], false, 0.0, 0));
        blocks.push(shaped(block_id::LEVER_ON, "lever_on", "켜진 레버", "Lever (On)", tex_layer::LEVER_HANDLE, [120, 104, 88], false, 0.6, 0));
        blocks.push(shaped(block_id::WIRE_OFF, "resonance_wire", "공명선", "Resonance Wire", tex_layer::WIRE_OFF, [96, 64, 140], false, 0.0, 0));
        blocks.push(shaped(block_id::WIRE_ON, "resonance_wire_on", "빛나는 공명선", "Resonance Wire (On)", tex_layer::WIRE_ON, [190, 120, 255], false, 2.2, 3));
        blocks.push(shaped(block_id::PLATE_OFF, "pressure_plate", "누름판", "Pressure Plate", block_id::LIMESTONE as u16, [196, 190, 176], false, 0.0, 0));
        blocks.push(shaped(block_id::PLATE_ON, "pressure_plate_on", "눌린 누름판", "Pressure Plate (On)", block_id::LIMESTONE as u16, [196, 190, 176], false, 0.0, 0));
        blocks.push(BlockDefinition {
            id: block_id::LAMP_OFF, name: "resonance_lamp", display_ko: "공명 램프", display_en: "Resonance Lamp",
            category: BlockCategory::Decorative, is_glass: false,
            top_layer: tex_layer::LAMP_OFF, side_layer: tex_layer::LAMP_OFF, bottom_layer: tex_layer::LAMP_OFF,
            swatch_rgb: [120, 96, 70], roughness: 0.4, specular: 0.6,
            ..stone.clone()
        });
        blocks.push(BlockDefinition {
            id: block_id::LAMP_ON, name: "resonance_lamp_on", display_ko: "켜진 공명 램프", display_en: "Resonance Lamp (On)",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::LAMP_ON, side_layer: tex_layer::LAMP_ON, bottom_layer: tex_layer::LAMP_ON,
            swatch_rgb: [255, 214, 140], roughness: 0.4, specular: 0.6, emission: 3.2, light_level: 15,
            ..stone.clone()
        });
        blocks.push(BlockDefinition {
            id: block_id::HERB_CAULDRON, name: "herb_cauldron", display_ko: "약초 가마솥", display_en: "Herb Cauldron",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::CAULDRON_TOP, side_layer: tex_layer::CAULDRON_SIDE, bottom_layer: tex_layer::CAULDRON_SIDE,
            swatch_rgb: [64, 66, 72], metallic: 0.7, roughness: 0.45, specular: 0.7, emission: 0.4, light_level: 6,
            ..stone.clone()
        });
        blocks.push(BlockDefinition {
            id: block_id::INSCRIPTION_TABLE, name: "inscription_table", display_ko: "각인대", display_en: "Inscription Table",
            category: BlockCategory::Decorative,
            top_layer: tex_layer::INSCRIBE_TOP, side_layer: tex_layer::INSCRIBE_SIDE, bottom_layer: tex_layer::OBSIDIAN,
            swatch_rgb: [70, 46, 90], emission: 0.8, light_level: 7,
            ..stone
        });
        blocks.push(BlockDefinition {
            id: block_id::BOOKSHELF, name: "bookshelf", display_ko: "서가", display_en: "Bookshelf",
            category: BlockCategory::Decorative,
            top_layer: OAK_PLANKS as u16, side_layer: tex_layer::BOOKSHELF, bottom_layer: OAK_PLANKS as u16,
            swatch_rgb: [140, 90, 60],
            ..plank
        });
        // Metropolis facades, streets and lifts.
        let base = blocks[COBBLESTONE as usize].clone();
        let solid = |id: BlockId, name: &'static str, ko: &'static str, en: &'static str, layer: u16, rgb: [u8; 3],
                     rough: f32, metal: f32, emission: f32, light: u8| BlockDefinition {
            id, name, display_ko: ko, display_en: en, category: BlockCategory::Building,
            top_layer: layer, side_layer: layer, bottom_layer: layer, swatch_rgb: rgb,
            roughness: rough, metallic: metal, specular: 0.6, emission, light_level: light,
            ..base.clone()
        };
        blocks.push(solid(block_id::GLASS_DARK, "dark_glass_wall", "검은 유리벽", "Dark Glass Wall", tex_layer::GLASS_DARK, [40, 48, 62], 0.08, 0.7, 0.0, 0));
        blocks.push(solid(block_id::GLASS_BRONZE, "bronze_glass_wall", "청동빛 유리벽", "Bronze Glass Wall", tex_layer::GLASS_BRONZE, [158, 112, 70], 0.08, 0.7, 0.0, 0));
        blocks.push(solid(block_id::GLASS_TEAL, "teal_glass_wall", "비취 유리벽", "Teal Glass Wall", tex_layer::GLASS_TEAL, [70, 158, 150], 0.08, 0.7, 0.0, 0));
        blocks.push(solid(block_id::HOME_WINDOW, "home_window", "아파트 창문", "Apartment Window", tex_layer::HOME_WINDOW, [150, 178, 196], 0.15, 0.3, 0.0, 0));
        blocks.push(solid(block_id::PANEL_WHITE, "white_panel", "흰 외장 패널", "White Panel", tex_layer::PANEL_WHITE, [226, 230, 234], 0.35, 0.2, 0.0, 0));
        blocks.push(solid(block_id::PANEL_DARK, "dark_panel", "검은 외장 패널", "Dark Panel", tex_layer::PANEL_DARK, [58, 62, 72], 0.4, 0.5, 0.0, 0));
        blocks.push(solid(block_id::NEON_CYAN, "cyan_neon", "푸른 네온", "Cyan Neon", tex_layer::NEON_CYAN, [70, 224, 255], 0.3, 0.0, 5.0, 9));
        blocks.push(solid(block_id::NEON_AMBER, "amber_neon", "금빛 네온", "Amber Neon", tex_layer::NEON_AMBER, [255, 186, 74], 0.3, 0.0, 5.0, 9));
        for (id, name, layer) in [(block_id::ROAD_LINE_X, "road_line_x", tex_layer::ROAD_LINE_X), (block_id::ROAD_LINE_Z, "road_line_z", tex_layer::ROAD_LINE_Z)] {
            blocks.push(BlockDefinition {
                side_layer: tex_layer::ASPHALT, bottom_layer: tex_layer::ASPHALT,
                ..solid(id, name, if id == block_id::ROAD_LINE_X { "가로 차선" } else { "세로 차선" }, "Road Line", layer, [84, 86, 90], 0.9, 0.0, 0.0, 0)
            });
        }
        let part = |id: BlockId, name: &'static str, ko: &'static str, en: &'static str, layer: u16, rgb: [u8; 3],
                    collidable: bool, emission: f32, light: u8| BlockDefinition {
            solid: collidable, opaque: false, collidable, category: BlockCategory::Decorative,
            ..solid(id, name, ko, en, layer, rgb, 0.6, 0.0, emission, light)
        };
        blocks.push(part(block_id::LIFT, "lift", "고속 승강로", "Lift Shaft", tex_layer::LIFT, [90, 214, 240], false, 2.0, 7));
        blocks.push(part(block_id::TORCH, "torch", "횃불", "Torch", tex_layer::TORCH_FLAME, [255, 184, 78], false, 6.0, 14));
        blocks.push(part(block_id::FENCE, "fence", "나무 울타리", "Wooden Fence", OAK_PLANKS as u16, [166, 122, 74], true, 0.0, 0));
        blocks.push(BlockDefinition {
            top_layer: tex_layer::ALTAR_TOP, category: BlockCategory::Decorative,
            ..solid(block_id::DUSK_ALTAR, "dusk_altar", "어스름 제단", "Dusk Altar", tex_layer::ALTAR_SIDE, [98, 52, 142], 0.4, 0.2, 3.0, 9)
        });
        blocks.push(BlockDefinition {
            category: BlockCategory::Decorative,
            ..solid(block_id::DUSK_CORE, "dusk_core", "어스름 핵", "Dusk Core", tex_layer::DUSK_CORE, [150, 60, 190], 0.3, 0.1, 4.0, 5)
        });
        for (i, (name, ko, en, rgb)) in PAINTS.into_iter().enumerate() {
            blocks.push(solid(block_id::PAINT + i as BlockId, name, ko, en, tex_layer::PAINT + i as u16, rgb, 0.6, 0.0, 0.0, 0));
        }
        for (material, slab, slab_ko, slab_en, stairs, stairs_ko, stairs_en) in SHAPE_MATERIALS {
            for form in 0..6u16 {
                let (name, ko, en) = if form < 2 { (slab, slab_ko, slab_en) } else { (stairs, stairs_ko, stairs_en) };
                let like = blocks[material as usize].clone();
                blocks.push(BlockDefinition {
                    id: blocks.len() as BlockId, name, display_ko: ko, display_en: en,
                    category: BlockCategory::Building, opaque: false, ..like
                });
            }
        }
        let ground = |like: BlockId, id: BlockId, name: &'static str, ko: &'static str, en: &'static str,
                      layers: [u16; 3], rgb: [u8; 3]| BlockDefinition {
            id, name, display_ko: ko, display_en: en, category: BlockCategory::Nature,
            top_layer: layers[0], side_layer: layers[1], bottom_layer: layers[2], swatch_rgb: rgb,
            ..blocks[like as usize].clone()
        };
        let natural = [
            ground(STONE, block_id::PALE_ROCK, "pale_rock", "흰 암반", "Pale Rock", [tex_layer::PALE_ROCK_TOP, tex_layer::PALE_ROCK, tex_layer::PALE_ROCK_TOP], [206, 200, 186]),
            ground(STONE, block_id::MOSSY_ROCK, "mossy_rock", "이끼 바위", "Mossy Rock", [tex_layer::MOSSY_ROCK; 3], [112, 128, 96]),
            ground(STONE, block_id::SLATE, "slate", "점판암", "Slate", [tex_layer::SLATE; 3], [92, 100, 114]),
            ground(GRASS, block_id::SNOWY_GRASS, "snowy_grass", "눈 덮인 풀", "Snowy Grass", [SNOW as u16, tex_layer::SNOWY_GRASS_SIDE, DIRT as u16], [232, 240, 248]),
            ground(DIRT, block_id::FOREST_FLOOR, "forest_floor", "숲 바닥", "Forest Floor", [tex_layer::FOREST_FLOOR_TOP, tex_layer::FOREST_FLOOR_SIDE, DIRT as u16], [118, 88, 54]),
            ground(SAND, block_id::RED_SAND, "red_sand", "붉은 모래", "Red Sand", [tex_layer::RED_SAND; 3], [202, 116, 66]),
            ground(DEEPSLATE, block_id::GLACIER_ICE, "glacier_ice", "빙하 얼음", "Glacier Ice", [tex_layer::GLACIER_ICE; 3], [146, 200, 232]),
        ];
        blocks.extend(natural);
        for name in ["bed_foot_e", "bed_foot_s", "bed_foot_w", "bed_foot_n",
                     "bed_head_e", "bed_head_s", "bed_head_w", "bed_head_n"] {
            blocks.push(BlockDefinition { id: blocks.len() as BlockId, name, ..blocks[BEDROLL as usize].clone() });
        }
        let rail = |id: BlockId, name: &'static str, ko: &'static str, en: &'static str, layer: u16, rgb: [u8; 3], light: u8| BlockDefinition {
            id, name, display_ko: ko, display_en: en, swatch_rgb: rgb, light_level: light,
            top_layer: layer, side_layer: layer, bottom_layer: layer, emission: 0.0,
            ..blocks[block_id::LADDER as usize].clone()
        };
        let rails = (block_id::RAIL..BLOCK_COUNT as BlockId).map(|id| {
            if !is_booster(id) {
                rail(id, "rail", "레일", "Rail", tex_layer::RAIL_STEEL, [168, 176, 186], 0)
            } else if id < block_id::BOOSTER_RAIL + 6 {
                rail(id, "booster_rail", "가속 레일", "Booster Rail", tex_layer::RAIL_GOLD, [226, 172, 62], 0)
            } else {
                rail(id, "booster_rail_on", "켜진 가속 레일", "Booster Rail (On)", tex_layer::RAIL_GOLD, [226, 172, 62], 6)
            }
        }).collect::<Vec<_>>();
        blocks.extend(rails);
        debug_assert_eq!(blocks.len(), BLOCK_COUNT);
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
