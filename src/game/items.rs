use crate::world::block::{block_id as b, is_bucket, is_placeable, BlockCategory, BlockRegistry};
use crate::world::types::BlockId;
use serde::{Deserialize, Serialize};

pub type ItemId = u16;
pub const EMPTY: ItemId = b::AIR;
pub const HOTBAR_SLOTS: usize = 9;
pub const STACK_LIMIT: u16 = 999;

pub mod item {
    use super::ItemId;
    pub const SEED: ItemId = 256;
    pub const GRAIN: ItemId = 257;
    pub const FLEECE: ItemId = 258;
    pub const TOKEN: ItemId = 259;
    pub const RATION: ItemId = 260;
    pub const HOE: ItemId = 261;
    pub const SWORD: ItemId = 262;
    pub const PICKAXE: ItemId = 263;
    pub const AXE: ItemId = 264;
    pub const COAL: ItemId = 265;
    pub const IRON_INGOT: ItemId = 266;
    pub const COPPER_INGOT: ItemId = 267;
    pub const GOLD_INGOT: ItemId = 268;
    pub const DIAMOND: ItemId = 269;
    pub const STONE_PICKAXE: ItemId = 270;
    pub const IRON_PICKAXE: ItemId = 271;
    pub const DIAMOND_PICKAXE: ItemId = 272;
    pub const IRON_SWORD: ItemId = 273;
    pub const DIAMOND_SWORD: ItemId = 274;
    pub const RAW_MEAT: ItemId = 275;
    pub const COOKED_MEAT: ItemId = 276;
    pub const DUSK_SHARD: ItemId = 277;
    pub const RECALL_CHARM: ItemId = 278;
    pub const BOW: ItemId = 279;
    pub const ARROW: ItemId = 280;
    pub const SPYGLASS: ItemId = 281;
    pub const EXPLORER_COMPASS: ItemId = 282;
    pub const BUILDER_WAND: ItemId = 283;
    pub const IRON_ARMOR: ItemId = 284;
    pub const DIAMOND_ARMOR: ItemId = 285;
    pub const APPLE: ItemId = 286;
    pub const GOLDEN_APPLE: ItemId = 287;
    pub const FISHING_ROD: ItemId = 288;
    pub const RAW_FISH: ItemId = 289;
    pub const COOKED_FISH: ItemId = 290;
    pub const GLIDER: ItemId = 291;
    pub const STEEL_PLATE: ItemId = 292;
    pub const MICROCHIP: ItemId = 293;
    pub const BATTERY: ItemId = 294;
    pub const ROBOT_CORE: ItemId = 295;
    pub const GLASS_VIAL: ItemId = 296;
    pub const POTION_SWIFT: ItemId = 297;
    pub const POTION_LEAP: ItemId = 298;
    pub const POTION_MENDING: ItemId = 299;
    pub const POTION_EMBER: ItemId = 300;
    pub const POTION_GILLS: ItemId = 301;
    pub const POTION_MIGHT: ItemId = 302;
    pub const POTION_FEATHER: ItemId = 303;
    pub const POTION_STONESKIN: ItemId = 304;
    pub const THORN: ItemId = 305;
    pub const SPORE_DUST: ItemId = 306;
    pub const CAVE_SILK: ItemId = 307;
    pub const FEATHER: ItemId = 308;
    pub const DUSK_HEART: ItemId = 309;
    pub const DAWN_BLADE: ItemId = 310;
    pub const IRON_AXE: ItemId = 311;
    pub const DIAMOND_AXE: ItemId = 312;
    pub const FIREWORK: ItemId = 313;
    pub const BUILD_ROD: ItemId = 314;
    pub const IRON_HELMET: ItemId = 315;
    pub const IRON_LEGGINGS: ItemId = 316;
    pub const IRON_BOOTS: ItemId = 317;
    pub const DIAMOND_HELMET: ItemId = 318;
    pub const DIAMOND_LEGGINGS: ItemId = 319;
    pub const DIAMOND_BOOTS: ItemId = 320;
    /// Lays a rail that is already bent.
    pub const CURVED_RAIL: ItemId = 321;
    pub const MINE_CART: ItemId = 322;
    /// Last appended equipment/resource id. Item ids are append-only for save compatibility.
    pub const LAST: ItemId = MINE_CART;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldMode {
    #[default]
    Creative,
    Survival,
    /// A metropolis to run as mayor. Builds freely like Creative.
    City,
}

impl WorldMode {
    pub const ALL: [Self; 3] = [Self::Survival, Self::Creative, Self::City];
    /// Free flight, endless blocks and no damage.
    pub const fn creative(self) -> bool {
        matches!(self, Self::Creative | Self::City)
    }
    /// The city simulation only runs in City worlds.
    pub const fn city(self) -> bool {
        matches!(self, Self::City)
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Creative => "크리에이티브",
            Self::Survival => "서바이벌",
            Self::City => "도시 시뮬",
        }
    }
    pub const fn pitch(self) -> &'static str {
        match self {
            Self::Creative => "모든 블록과 건축 도구로 마음껏 짓기",
            Self::Survival => "채집하고 버티고, 어스름 군주를 물리치기",
            Self::City => "십만 명이 넘게 사는 대도시의 시장 되기",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemCategory {
    Nature,
    Building,
    Decoration,
    Tool,
    Resource,
}

#[derive(Clone, Copy)]
pub struct ItemDefinition {
    pub id: ItemId,
    pub name: &'static str,
    pub label: &'static str,
    pub category: ItemCategory,
    pub color: [u8; 3],
    pub hint: &'static str,
}

use item::*;
pub const EQUIPMENT_AND_RESOURCES: [ItemDefinition; 67] = [
    ItemDefinition {
        id: SEED,
        name: "sungrain_seeds",
        label: "햇곡 씨앗",
        category: ItemCategory::Resource,
        color: [165, 111, 54],
        hint: "밭을 우클릭해 심어.",
    },
    ItemDefinition {
        id: GRAIN,
        name: "sungrain",
        label: "햇곡",
        category: ItemCategory::Resource,
        color: [230, 175, 58],
        hint: "양에게 먹이거나 식량을 만들 수 있어.",
    },
    ItemDefinition {
        id: FLEECE,
        name: "fleece",
        label: "양털",
        category: ItemCategory::Resource,
        color: [233, 220, 196],
        hint: "주민에게 거래해.",
    },
    ItemDefinition {
        id: TOKEN,
        name: "village_token",
        label: "마을 주화",
        category: ItemCategory::Resource,
        color: [242, 176, 76],
        hint: "주민에게 씨앗과 식량을 살 수 있어.",
    },
    ItemDefinition {
        id: RATION,
        name: "grain_bread",
        label: "구운 곡물빵",
        category: ItemCategory::Resource,
        color: [203, 122, 62],
        hint: "우클릭으로 먹어 체력과 기력을 회복해.",
    },
    ItemDefinition {
        id: HOE,
        name: "garden_hoe",
        label: "돌 괭이",
        category: ItemCategory::Tool,
        color: [142, 158, 162],
        hint: "흙이나 잔디를 우클릭해 밭으로 만들어.",
    },
    ItemDefinition {
        id: SWORD,
        name: "stone_sword",
        label: "돌검",
        category: ItemCategory::Tool,
        color: [160, 177, 187],
        hint: "좌클릭 공격 · 우클릭 길게 눌러 방어",
    },
    ItemDefinition {
        id: PICKAXE,
        name: "wood_pickaxe",
        label: "나무 곡괭이",
        category: ItemCategory::Tool,
        color: [179, 132, 82],
        hint: "돌과 광물을 캐서 드롭을 얻어.",
    },
    ItemDefinition {
        id: AXE,
        name: "stone_axe",
        label: "돌도끼",
        category: ItemCategory::Tool,
        color: [137, 162, 167],
        hint: "통나무와 목재를 빠르게 부숴.",
    },
    ItemDefinition {
        id: COAL,
        name: "coal",
        label: "석탄",
        category: ItemCategory::Resource,
        color: [46, 44, 48],
        hint: "화덕 연료야. 나무판과 엮으면 등불이 돼.",
    },
    ItemDefinition {
        id: IRON_INGOT,
        name: "iron_ingot",
        label: "철 주괴",
        category: ItemCategory::Resource,
        color: [205, 196, 188],
        hint: "철 곡괭이와 철검의 재료야.",
    },
    ItemDefinition {
        id: COPPER_INGOT,
        name: "copper_ingot",
        label: "구리 주괴",
        category: ItemCategory::Resource,
        color: [214, 124, 78],
        hint: "작업대에서 양동이를 만들어.",
    },
    ItemDefinition {
        id: GOLD_INGOT,
        name: "gold_ingot",
        label: "금 주괴",
        category: ItemCategory::Resource,
        color: [246, 200, 72],
        hint: "주민에게 비싸게 팔거나 귀환 부적을 만들어.",
    },
    ItemDefinition {
        id: DIAMOND,
        name: "diamond",
        label: "금강석",
        category: ItemCategory::Resource,
        color: [112, 226, 232],
        hint: "가장 단단한 도구의 재료야.",
    },
    ItemDefinition {
        id: STONE_PICKAXE,
        name: "stone_pickaxe",
        label: "돌 곡괭이",
        category: ItemCategory::Tool,
        color: [150, 156, 160],
        hint: "철과 구리 광석까지 캘 수 있어.",
    },
    ItemDefinition {
        id: IRON_PICKAXE,
        name: "iron_pickaxe",
        label: "철 곡괭이",
        category: ItemCategory::Tool,
        color: [214, 210, 204],
        hint: "금과 금강석 광석까지 캘 수 있어.",
    },
    ItemDefinition {
        id: DIAMOND_PICKAXE,
        name: "diamond_pickaxe",
        label: "금강석 곡괭이",
        category: ItemCategory::Tool,
        color: [120, 230, 236],
        hint: "흑요석까지 무엇이든 빠르게 캐.",
    },
    ItemDefinition {
        id: IRON_SWORD,
        name: "iron_sword",
        label: "철검",
        category: ItemCategory::Tool,
        color: [220, 216, 210],
        hint: "좌클릭 공격 · 우클릭 길게 눌러 방어",
    },
    ItemDefinition {
        id: DIAMOND_SWORD,
        name: "diamond_sword",
        label: "금강석 검",
        category: ItemCategory::Tool,
        color: [126, 232, 238],
        hint: "좌클릭 공격 · 우클릭 길게 눌러 방어",
    },
    ItemDefinition {
        id: RAW_MEAT,
        name: "raw_meat",
        label: "생고기",
        category: ItemCategory::Resource,
        color: [214, 106, 100],
        hint: "화덕에서 구우면 든든해져. 우클릭으로 먹을 수도 있어.",
    },
    ItemDefinition {
        id: COOKED_MEAT,
        name: "cooked_meat",
        label: "구운 고기",
        category: ItemCategory::Resource,
        color: [170, 94, 52],
        hint: "우클릭으로 먹어 허기를 크게 채워.",
    },
    ItemDefinition {
        id: DUSK_SHARD,
        name: "dusk_shard",
        label: "어스름 조각",
        category: ItemCategory::Resource,
        color: [108, 84, 170],
        hint: "밤의 망령이 남긴 조각이야. 귀환 부적의 재료.",
    },
    ItemDefinition {
        id: RECALL_CHARM,
        name: "recall_charm",
        label: "귀환 부적",
        category: ItemCategory::Tool,
        color: [236, 186, 96],
        hint: "우클릭으로 잠자리(없으면 시작점)로 돌아가.",
    },
    ItemDefinition {
        id: BOW,
        name: "bow",
        label: "활",
        category: ItemCategory::Tool,
        color: [150, 98, 52],
        hint: "우클릭을 길게 눌러 당겼다 놓으면 화살을 쏴.",
    },
    ItemDefinition {
        id: ARROW,
        name: "arrow",
        label: "화살",
        category: ItemCategory::Resource,
        color: [196, 190, 178],
        hint: "활에 쓰는 화살이야. 박힌 화살은 다시 주울 수 있어.",
    },
    ItemDefinition {
        id: SPYGLASS,
        name: "spyglass",
        label: "망원경",
        category: ItemCategory::Tool,
        color: [200, 140, 78],
        hint: "우클릭을 누르고 있으면 멀리 확대해서 봐.",
    },
    ItemDefinition {
        id: EXPLORER_COMPASS,
        name: "explorer_compass",
        label: "탐험 나침반",
        category: ItemCategory::Tool,
        color: [208, 66, 60],
        hint: "들고 있으면 가까운 유적의 방향과 거리를 알려 줘.",
    },
    ItemDefinition {
        id: BUILDER_WAND,
        name: "builder_wand",
        label: "건축 지팡이",
        category: ItemCategory::Tool,
        color: [236, 196, 96],
        hint: "블록 면을 우클릭하면 같은 블록을 최대 3×3으로 한 겹 더 쌓아.",
    },
    ItemDefinition {
        id: IRON_ARMOR,
        name: "iron_armor",
        label: "철 갑옷",
        category: ItemCategory::Tool,
        color: [204, 202, 198],
        hint: "우클릭으로 입으면 받는 피해가 40% 줄어.",
    },
    ItemDefinition {
        id: DIAMOND_ARMOR,
        name: "diamond_armor",
        label: "금강석 갑옷",
        category: ItemCategory::Tool,
        color: [110, 220, 228],
        hint: "우클릭으로 입으면 받는 피해가 60% 줄어.",
    },
    ItemDefinition {
        id: APPLE,
        name: "apple",
        label: "사과",
        category: ItemCategory::Resource,
        color: [214, 52, 46],
        hint: "나뭇잎에서 가끔 떨어져. 우클릭으로 먹어.",
    },
    ItemDefinition {
        id: GOLDEN_APPLE,
        name: "golden_apple",
        label: "황금 사과",
        category: ItemCategory::Resource,
        color: [250, 206, 74],
        hint: "먹으면 체력을 크게 회복해.",
    },
    ItemDefinition {
        id: FISHING_ROD,
        name: "fishing_rod",
        label: "낚싯대",
        category: ItemCategory::Tool,
        color: [164, 112, 62],
        hint: "물을 우클릭해 던지고, 찌가 물리면 다시 우클릭해.",
    },
    ItemDefinition {
        id: RAW_FISH,
        name: "raw_fish",
        label: "생선",
        category: ItemCategory::Resource,
        color: [126, 168, 196],
        hint: "화덕에서 구우면 든든해져.",
    },
    ItemDefinition {
        id: COOKED_FISH,
        name: "cooked_fish",
        label: "구운 생선",
        category: ItemCategory::Resource,
        color: [206, 146, 82],
        hint: "우클릭으로 먹어 허기를 채워.",
    },
    ItemDefinition {
        id: GLIDER,
        name: "glider",
        label: "활공 날개",
        category: ItemCategory::Tool,
        color: [96, 178, 220],
        hint: "우클릭으로 등에 달아. 떨어지는 중에 Space를 누르고 있으면 활공해.",
    },
    ItemDefinition {
        id: STEEL_PLATE,
        name: "steel_plate",
        label: "강철판",
        category: ItemCategory::Resource,
        color: [150, 160, 172],
        hint: "화덕에서 철과 석탄으로 만들어. 골조와 기계의 재료야.",
    },
    ItemDefinition {
        id: MICROCHIP,
        name: "microchip",
        label: "마이크로칩",
        category: ItemCategory::Resource,
        color: [60, 150, 96],
        hint: "구리와 금으로 만드는 전자 부품. 도시 기술 산업의 핵심이야.",
    },
    ItemDefinition {
        id: BATTERY,
        name: "battery",
        label: "축전지",
        category: ItemCategory::Resource,
        color: [70, 110, 200],
        hint: "전기를 담아 두는 부품. 기계와 로봇에 들어가.",
    },
    ItemDefinition {
        id: ROBOT_CORE,
        name: "robot_core",
        label: "로봇 코어",
        category: ItemCategory::Resource,
        color: [220, 226, 236],
        hint: "도시 연구소가 비싸게 사 가는 첨단 부품이야.",
    },
    ItemDefinition {
        id: GLASS_VIAL,
        name: "glass_vial",
        label: "빈 약병",
        category: ItemCategory::Resource,
        color: [200, 226, 236],
        hint: "약초 가마솥에서 물약을 담는 병이야.",
    },
    ItemDefinition {
        id: POTION_SWIFT,
        name: "potion_swift",
        label: "신속의 물약",
        category: ItemCategory::Tool,
        color: [96, 190, 240],
        hint: "마시면 3분 동안 더 빨리 달려.",
    },
    ItemDefinition {
        id: POTION_LEAP,
        name: "potion_leap",
        label: "도약의 물약",
        category: ItemCategory::Tool,
        color: [120, 230, 120],
        hint: "마시면 3분 동안 훨씬 높이 뛰어.",
    },
    ItemDefinition {
        id: POTION_MENDING,
        name: "potion_mending",
        label: "재생의 물약",
        category: ItemCategory::Tool,
        color: [240, 110, 160],
        hint: "마시면 45초 동안 체력이 빠르게 차올라.",
    },
    ItemDefinition {
        id: POTION_EMBER,
        name: "potion_ember",
        label: "불꽃 저항 물약",
        category: ItemCategory::Tool,
        color: [240, 140, 50],
        hint: "마시면 3분 동안 용암과 불에 다치지 않아.",
    },
    ItemDefinition {
        id: POTION_GILLS,
        name: "potion_gills",
        label: "아가미 물약",
        category: ItemCategory::Tool,
        color: [60, 120, 220],
        hint: "마시면 3분 동안 물속에서 숨이 막히지 않고 빨리 헤엄쳐.",
    },
    ItemDefinition {
        id: POTION_MIGHT,
        name: "potion_might",
        label: "힘의 물약",
        category: ItemCategory::Tool,
        color: [200, 50, 40],
        hint: "마시면 3분 동안 근접 공격이 50% 세져.",
    },
    ItemDefinition {
        id: POTION_FEATHER,
        name: "potion_feather",
        label: "깃털 물약",
        category: ItemCategory::Tool,
        color: [236, 232, 214],
        hint: "마시면 3분 동안 천천히 떨어지고 낙하 피해를 받지 않아.",
    },
    ItemDefinition {
        id: POTION_STONESKIN,
        name: "potion_stoneskin",
        label: "강철 피부 물약",
        category: ItemCategory::Tool,
        color: [150, 156, 170],
        hint: "마시면 3분 동안 받는 피해가 40% 줄어.",
    },
    ItemDefinition {
        id: THORN,
        name: "thorn",
        label: "가시",
        category: ItemCategory::Resource,
        color: [172, 196, 120],
        hint: "가시 궁수가 떨어뜨려. 깃털과 엮으면 화살이 많이 나와.",
    },
    ItemDefinition {
        id: SPORE_DUST,
        name: "spore_dust",
        label: "포자 가루",
        category: ItemCategory::Resource,
        color: [196, 120, 210],
        hint: "부풀이가 남긴 폭발성 가루. 폭죽과 폭약 통의 재료야.",
    },
    ItemDefinition {
        id: CAVE_SILK,
        name: "cave_silk",
        label: "동굴 실",
        category: ItemCategory::Resource,
        color: [222, 228, 236],
        hint: "동굴 기는이의 질긴 실. 활과 낚싯대를 만들 수 있어.",
    },
    ItemDefinition {
        id: FEATHER,
        name: "feather",
        label: "깃털",
        category: ItemCategory::Resource,
        color: [244, 240, 230],
        hint: "들닭의 깃털. 화살과 활공 날개 재료야.",
    },
    ItemDefinition {
        id: DUSK_HEART,
        name: "dusk_heart",
        label: "어스름 심장",
        category: ItemCategory::Resource,
        color: [206, 70, 220],
        hint: "어스름 군주의 심장. 여명검을 벼릴 수 있어.",
    },
    ItemDefinition {
        id: DAWN_BLADE,
        name: "dawn_blade",
        label: "여명검",
        category: ItemCategory::Tool,
        color: [255, 196, 92],
        hint: "빛을 머금은 최강의 검. 좌클릭 공격 · 우클릭 길게 눌러 방어",
    },
    ItemDefinition {
        id: IRON_AXE,
        name: "iron_axe",
        label: "철도끼",
        category: ItemCategory::Tool,
        color: [214, 212, 208],
        hint: "나무를 아주 빠르게 베고, 묵직하게 때려.",
    },
    ItemDefinition {
        id: DIAMOND_AXE,
        name: "diamond_axe",
        label: "금강석 도끼",
        category: ItemCategory::Tool,
        color: [120, 230, 236],
        hint: "한 번에 나무를 베는 도끼. 공격도 강해.",
    },
    ItemDefinition {
        id: FIREWORK,
        name: "firework",
        label: "폭죽",
        category: ItemCategory::Tool,
        color: [240, 84, 96],
        hint: "우클릭으로 하늘에 쏘아 올려. 활공 중에 쏘면 앞으로 날아가!",
    },
    ItemDefinition {
        id: BUILD_ROD,
        name: "build_rod",
        label: "설계 봉",
        category: ItemCategory::Tool,
        color: [96, 214, 255],
        hint: "좌클릭으로 첫 모서리, 우클릭으로 둘째 모서리를 찍어. V로 설계 도구를 열어.",
    },
    ItemDefinition {
        id: IRON_HELMET,
        name: "iron_helmet",
        label: "철 투구",
        category: ItemCategory::Tool,
        color: [204, 202, 198],
        hint: "우클릭으로 머리에 써. 받는 피해가 5% 줄어.",
    },
    ItemDefinition {
        id: IRON_LEGGINGS,
        name: "iron_leggings",
        label: "철 각반",
        category: ItemCategory::Tool,
        color: [204, 202, 198],
        hint: "우클릭으로 다리에 차. 받는 피해가 8% 줄어.",
    },
    ItemDefinition {
        id: IRON_BOOTS,
        name: "iron_boots",
        label: "철 장화",
        category: ItemCategory::Tool,
        color: [204, 202, 198],
        hint: "우클릭으로 신어. 받는 피해가 5% 줄어.",
    },
    ItemDefinition {
        id: DIAMOND_HELMET,
        name: "diamond_helmet",
        label: "금강석 투구",
        category: ItemCategory::Tool,
        color: [110, 220, 228],
        hint: "우클릭으로 머리에 써. 받는 피해가 6% 줄어.",
    },
    ItemDefinition {
        id: DIAMOND_LEGGINGS,
        name: "diamond_leggings",
        label: "금강석 각반",
        category: ItemCategory::Tool,
        color: [110, 220, 228],
        hint: "우클릭으로 다리에 차. 받는 피해가 9% 줄어.",
    },
    ItemDefinition {
        id: DIAMOND_BOOTS,
        name: "diamond_boots",
        label: "금강석 장화",
        category: ItemCategory::Tool,
        color: [110, 220, 228],
        hint: "우클릭으로 신어. 받는 피해가 5% 줄어.",
    },
    ItemDefinition {
        id: CURVED_RAIL,
        name: "curved_rail",
        label: "곡선 레일",
        category: ItemCategory::Decoration,
        color: [168, 176, 186],
        hint: "우클릭으로 굽은 레일을 놓아. 놓인 레일을 우클릭하면 굽은 방향이 돌아가.",
    },
    ItemDefinition {
        id: MINE_CART,
        name: "mine_cart",
        label: "광산 수레",
        category: ItemCategory::Tool,
        color: [104, 116, 128],
        hint: "레일을 우클릭해 올려. 수레를 우클릭하면 타고, 좌클릭으로 부수면 돌려받아.",
    },
];

pub fn definition(id: ItemId, blocks: &BlockRegistry) -> Option<ItemDefinition> {
    if is_placeable(id) {
        let def = blocks.get(id);
        let category = if is_bucket(id) {
            ItemCategory::Tool
        } else {
            match def.category {
                BlockCategory::Nature => ItemCategory::Nature,
                BlockCategory::Building => ItemCategory::Building,
                BlockCategory::Decorative => ItemCategory::Decoration,
            }
        };
        Some(ItemDefinition {
            id,
            name: def.name,
            label: def.display_ko,
            category,
            color: def.swatch_rgb,
            hint: if id == b::BEDROLL {
                "평평한 두 칸에 시선 방향으로 놓아. 우클릭하면 귀환 지점이 돼."
            } else if id == b::RAIL {
                "단단한 블록 위에 놓아. 옆 레일과 저절로 이어지고, 굽거나 한 칸씩 올라가."
            } else if id == b::BOOSTER_RAIL {
                "옆에 레버를 놓고 켜면 수레를 밀어 줘. 꺼져 있으면 수레를 세워."
            } else if is_bucket(id) {
                "우클릭으로 물이나 용암을 담거나 부어."
            } else {
                "우클릭으로 설치해."
            },
        })
    } else {
        EQUIPMENT_AND_RESOURCES
            .get(id.checked_sub(SEED)? as usize)
            .copied()
    }
}

pub const fn valid_item(id: ItemId) -> bool {
    is_placeable(id) || (id >= SEED && id <= item::LAST)
}

/// Food value restored when eaten: `(hunger, health)`.
pub const fn food_value(id: ItemId) -> Option<(f32, f32)> {
    match id {
        RATION => Some((7.0, 3.0)),
        COOKED_MEAT => Some((8.0, 2.0)),
        RAW_MEAT => Some((3.0, 0.0)),
        APPLE => Some((4.0, 1.0)),
        GOLDEN_APPLE => Some((6.0, 8.0)),
        RAW_FISH => Some((2.0, 0.0)),
        COOKED_FISH => Some((6.0, 1.0)),
        _ => None,
    }
}

/// Where a piece of equipment is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipSlot {
    Head,
    Chest,
    Legs,
    Feet,
    /// Wings.
    Back,
}

impl EquipSlot {
    pub const ALL: [Self; 5] = [Self::Head, Self::Chest, Self::Legs, Self::Feet, Self::Back];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Head => "머리",
            Self::Chest => "몸통",
            Self::Legs => "다리",
            Self::Feet => "발",
            Self::Back => "등",
        }
    }
}

/// The slot `id` is worn in, if it can be worn at all.
pub const fn equip_slot(id: ItemId) -> Option<EquipSlot> {
    Some(match id {
        IRON_HELMET | DIAMOND_HELMET => EquipSlot::Head,
        IRON_ARMOR | DIAMOND_ARMOR => EquipSlot::Chest,
        IRON_LEGGINGS | DIAMOND_LEGGINGS => EquipSlot::Legs,
        IRON_BOOTS | DIAMOND_BOOTS => EquipSlot::Feet,
        GLIDER => EquipSlot::Back,
        _ => return None,
    })
}

/// Most damage that worn armor and its rune can absorb together.
pub const MAX_PROTECTION: f32 = 0.85;

/// Fraction of incoming damage absorbed by one worn piece. Pieces add up.
pub const fn armor_protection(id: ItemId) -> f32 {
    match id {
        IRON_ARMOR => 0.40,
        DIAMOND_ARMOR => 0.60,
        IRON_HELMET | IRON_BOOTS | DIAMOND_BOOTS => 0.05,
        IRON_LEGGINGS => 0.08,
        DIAMOND_HELMET => 0.06,
        DIAMOND_LEGGINGS => 0.09,
        _ => 0.0,
    }
}

pub const fn is_sword(id: ItemId) -> bool {
    matches!(id, SWORD | IRON_SWORD | DIAMOND_SWORD | DAWN_BLADE)
}

/// Melee damage dealt with the held item.
pub const fn attack_damage(id: ItemId) -> f32 {
    match id {
        SWORD => 7.0,
        IRON_SWORD => 9.5,
        DIAMOND_SWORD => 12.5,
        DAWN_BLADE => 17.0,
        AXE => 5.0,
        IRON_AXE => 8.0,
        DIAMOND_AXE => 11.0,
        PICKAXE | STONE_PICKAXE | IRON_PICKAXE | DIAMOND_PICKAXE => 4.0,
        _ => 3.0,
    }
}

/// Pickaxe tier: `0` none, `1` wood, `2` stone, `3` iron, `4` diamond.
pub const fn pickaxe_tier(id: ItemId) -> u8 {
    match id {
        PICKAXE => 1,
        STONE_PICKAXE => 2,
        IRON_PICKAXE => 3,
        DIAMOND_PICKAXE => 4,
        _ => 0,
    }
}

/// The full block a slab or stair is cut from; any other block is its own material.
pub const fn material_of(block: BlockId) -> BlockId {
    match crate::world::block::shape_of(block) {
        Some((material, _)) => crate::world::block::SHAPE_MATERIALS[material].0,
        None => crate::world::block::base_state(block),
    }
}

/// Pickaxe tier needed for a block to drop anything, with its relative hardness.
pub const fn masonry_requirement(block: BlockId) -> Option<(u8, f32)> {
    Some(match material_of(block) {
        b::STONE | b::COBBLESTONE | b::GRANITE | b::LIMESTONE | b::PALE_ROCK | b::MOSSY_ROCK | b::SLATE | b::KILN | b::MOSS_BRICK | b::BRICKS => (1, 1.0),
        b::CONCRETE | b::ASPHALT | b::ROAD_MARKING => (1, 1.2),
        b::STEEL_FRAME | b::MACHINE_BLOCK | b::SERVER_RACK => (2, 1.4),
        b::BASALT => (1, 1.15),
        b::DEEPSLATE => (1, 1.6),
        b::COAL_ORE => (1, 1.25),
        b::IRON_ORE | b::COPPER_ORE => (2, 1.35),
        b::GOLD_ORE | b::DIAMOND_ORE => (3, 1.45),
        b::OBSIDIAN => (4, 6.5),
        b::DUSK_CORE | b::DUSK_ALTAR => (2, 2.4),
        _ => return None,
    })
}

pub fn placeable_block(id: ItemId) -> Option<BlockId> {
    (is_placeable(id) && !is_bucket(id)).then_some(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: u16,
}

impl ItemStack {
    pub const fn new(item: ItemId, count: u16) -> Self {
        Self { item, count }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Inventory {
    pub slots: [ItemId; HOTBAR_SLOTS],
    pub selected: usize,
    #[serde(default)]
    contents: Vec<ItemStack>,
    /// Worn chest armor. Worn pieces are kept outside `contents`.
    #[serde(default)]
    armor: ItemId,
    #[serde(default)]
    head: ItemId,
    #[serde(default)]
    legs: ItemId,
    #[serde(default)]
    feet: ItemId,
    /// Worn wings; gliding needs them.
    #[serde(default)]
    back: ItemId,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: [
                b::GRASS,
                b::STONE,
                b::OAK_PLANKS,
                b::LOG,
                b::CLEAR_GLASS,
                b::BUCKET_EMPTY,
                b::BUCKET_WATER,
                b::AMBER_LANTERN,
                HOE,
            ],
            ..Self::empty()
        }
    }
}

impl Inventory {
    pub fn empty() -> Self {
        Self {
            slots: [EMPTY; HOTBAR_SLOTS],
            selected: 0,
            contents: Vec::new(),
            armor: EMPTY,
            head: EMPTY,
            legs: EMPTY,
            feet: EMPTY,
            back: EMPTY,
        }
    }
    pub fn selected_item(&self) -> ItemId {
        self.slots[self.selected.min(HOTBAR_SLOTS - 1)]
    }
    pub fn selected_block(&self) -> BlockId {
        let id = self.selected_item();
        if is_placeable(id) {
            id
        } else {
            EMPTY
        }
    }
    pub fn select(&mut self, slot: usize) {
        if slot < HOTBAR_SLOTS {
            self.selected = slot;
        }
    }
    pub fn scroll(&mut self, offset: i32) {
        self.selected = (self.selected as i32 + offset).rem_euclid(HOTBAR_SLOTS as i32) as usize;
    }
    pub fn assign(&mut self, item: ItemId) -> bool {
        self.assign_slot(self.selected, item)
    }

    pub fn assign_slot(&mut self, slot: usize, id: ItemId) -> bool {
        if slot >= HOTBAR_SLOTS || (id != EMPTY && !valid_item(id)) {
            return false;
        }
        self.slots[slot] = id;
        self.selected = slot;
        true
    }

    pub fn pick(&mut self, id: ItemId) -> bool {
        let id = if crate::world::block::is_water(id) {
            b::BUCKET_WATER
        } else if crate::world::block::is_lava(id) {
            b::BUCKET_LAVA
        } else {
            id
        };
        if !valid_item(id) {
            return false;
        }
        if let Some(slot) = self.slots.iter().position(|&item| item == id) {
            self.select(slot);
        } else {
            self.assign(id);
        }
        true
    }

    pub fn count(&self, id: ItemId) -> u16 {
        self.contents
            .iter()
            .find(|s| s.item == id)
            .map_or(0, |s| s.count)
    }

    pub fn contents(&self) -> &[ItemStack] {
        &self.contents
    }
    pub fn can_use(&self, mode: WorldMode, id: ItemId) -> bool {
        valid_item(id) && (mode.creative() || self.count(id) > 0)
    }
    pub fn can_receive(&self, stack: ItemStack) -> bool {
        valid_item(stack.item) && self.count(stack.item).saturating_add(stack.count) <= STACK_LIMIT
    }

    /// Returns any amount that could not fit.
    pub fn add(&mut self, stack: ItemStack) -> u16 {
        if !valid_item(stack.item) {
            return stack.count;
        }
        let count = stack.count.min(STACK_LIMIT - self.count(stack.item));
        if count == 0 {
            return stack.count;
        }
        if let Some(existing) = self.contents.iter_mut().find(|s| s.item == stack.item) {
            existing.count += count;
        } else {
            self.contents.push(ItemStack::new(stack.item, count));
        }
        stack.count - count
    }

    pub fn collect(&mut self, stack: ItemStack) -> u16 {
        let left = self.add(stack);
        if left < stack.count && !self.slots.contains(&stack.item) {
            if let Some(slot) = self.slots.iter_mut().find(|slot| **slot == EMPTY) {
                *slot = stack.item;
            }
        }
        left
    }

    pub fn spend(&mut self, id: ItemId, count: u16) -> bool {
        let Some(index) = self
            .contents
            .iter()
            .position(|s| s.item == id && s.count >= count)
        else {
            return false;
        };
        self.contents[index].count -= count;
        if self.contents[index].count == 0 {
            self.contents.swap_remove(index);
            for slot in &mut self.slots {
                if *slot == id {
                    *slot = EMPTY;
                }
            }
        }
        true
    }

    pub fn consume(&mut self, mode: WorldMode, id: ItemId, count: u16) -> bool {
        mode.creative() || self.spend(id, count)
    }

    pub fn can_exchange(&self, cost: &[(ItemId, u16)], reward: ItemStack) -> bool {
        self.can_receive(reward)
            && cost.iter().all(|&(id, _)| {
                let required: u32 = cost
                    .iter()
                    .filter(|&&(item, _)| item == id)
                    .map(|&(_, count)| u32::from(count))
                    .sum();
                required <= u32::from(self.count(id))
            })
    }

    pub fn exchange(&mut self, cost: &[(ItemId, u16)], reward: ItemStack) -> bool {
        if !self.can_exchange(cost, reward) {
            return false;
        }
        for &(id, n) in cost {
            self.spend(id, n);
        }
        self.collect(reward);
        true
    }

    pub fn take_contents(&mut self) -> Vec<ItemStack> {
        self.slots.fill(EMPTY);
        let mut all = std::mem::take(&mut self.contents);
        for slot in EquipSlot::ALL {
            let id = std::mem::replace(self.worn_mut(slot), EMPTY);
            if id != EMPTY {
                all.push(ItemStack::new(id, 1));
            }
        }
        all
    }

    /// What is worn in `slot`, or `EMPTY`.
    pub const fn worn(&self, slot: EquipSlot) -> ItemId {
        match slot {
            EquipSlot::Head => self.head,
            EquipSlot::Chest => self.armor,
            EquipSlot::Legs => self.legs,
            EquipSlot::Feet => self.feet,
            EquipSlot::Back => self.back,
        }
    }

    fn worn_mut(&mut self, slot: EquipSlot) -> &mut ItemId {
        match slot {
            EquipSlot::Head => &mut self.head,
            EquipSlot::Chest => &mut self.armor,
            EquipSlot::Legs => &mut self.legs,
            EquipSlot::Feet => &mut self.feet,
            EquipSlot::Back => &mut self.back,
        }
    }

    /// Wears one `id` from the bag; the piece it replaces goes back into the bag.
    pub fn equip(&mut self, mode: WorldMode, id: ItemId) -> bool {
        let Some(slot) = equip_slot(id) else { return false };
        let previous = self.worn(slot);
        if id == previous || !self.can_use(mode, id) {
            return false;
        }
        if !mode.creative() {
            if previous != EMPTY && !self.can_receive(ItemStack::new(previous, 1)) {
                return false;
            }
            self.spend(id, 1);
            if previous != EMPTY {
                self.add(ItemStack::new(previous, 1));
            }
        }
        *self.worn_mut(slot) = id;
        true
    }

    /// Takes the piece in `slot` off, back into the bag.
    pub fn unequip(&mut self, mode: WorldMode, slot: EquipSlot) -> bool {
        let id = self.worn(slot);
        if id == EMPTY {
            return false;
        }
        if !mode.creative() && self.add(ItemStack::new(id, 1)) > 0 {
            return false;
        }
        *self.worn_mut(slot) = EMPTY;
        true
    }

    /// Fraction of incoming damage absorbed by everything worn.
    pub fn protection(&self) -> f32 {
        EquipSlot::ALL.into_iter().map(|s| armor_protection(self.worn(s))).sum::<f32>().min(MAX_PROTECTION)
    }

    /// Wings on the back carry the player through the air.
    pub const fn can_glide(&self) -> bool {
        self.back == GLIDER
    }

    pub fn sanitize(&mut self, mode: WorldMode) {
        let saved = std::mem::take(&mut self.contents);
        for stack in saved {
            self.add(stack);
        }
        for i in 0..HOTBAR_SLOTS {
            let mut id = self.slots[i];
            if crate::world::block::is_water(id) {
                id = b::BUCKET_WATER;
            }
            if crate::world::block::is_lava(id) {
                id = b::BUCKET_LAVA;
            }
            self.slots[i] = if self.can_use(mode, id) { id } else { EMPTY };
        }
        self.selected = self.selected.min(HOTBAR_SLOTS - 1);
        for slot in EquipSlot::ALL {
            if equip_slot(self.worn(slot)) != Some(slot) {
                *self.worn_mut(slot) = EMPTY;
            }
        }
    }
}

/// Where a recipe can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    /// Anywhere, from the inventory.
    Hand,
    /// Within reach of a placed workbench.
    Workbench,
    /// Within reach of a placed kiln.
    Kiln,
    /// Within reach of a herb cauldron (potions).
    Cauldron,
}

impl Station {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hand => "손",
            Self::Workbench => "작업대",
            Self::Kiln => "화덕",
            Self::Cauldron => "약초 가마솥",
        }
    }
    pub const fn block(self) -> Option<BlockId> {
        match self {
            Self::Hand => None,
            Self::Workbench => Some(b::WORKBENCH),
            Self::Kiln => Some(b::KILN),
            Self::Cauldron => Some(b::HERB_CAULDRON),
        }
    }
}

/// Which crafting stations are close to the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NearbyStations {
    pub workbench: bool,
    pub kiln: bool,
    pub cauldron: bool,
}

impl NearbyStations {
    pub const fn has(self, station: Station) -> bool {
        match station {
            Station::Hand => true,
            Station::Workbench => self.workbench,
            Station::Kiln => self.kiln,
            Station::Cauldron => self.cauldron,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Recipe {
    pub inputs: &'static [(ItemId, u16)],
    pub result: ItemStack,
    pub station: Station,
}

const fn hand(inputs: &'static [(ItemId, u16)], item: ItemId, count: u16) -> Recipe {
    Recipe { inputs, result: ItemStack::new(item, count), station: Station::Hand }
}
const fn bench(inputs: &'static [(ItemId, u16)], item: ItemId, count: u16) -> Recipe {
    Recipe { inputs, result: ItemStack::new(item, count), station: Station::Workbench }
}
const fn kiln(inputs: &'static [(ItemId, u16)], item: ItemId, count: u16) -> Recipe {
    Recipe { inputs, result: ItemStack::new(item, count), station: Station::Kiln }
}
const fn brew(inputs: &'static [(ItemId, u16)], item: ItemId) -> Recipe {
    Recipe { inputs, result: ItemStack::new(item, 1), station: Station::Cauldron }
}

pub const RECIPES: [Recipe; 145] = [
    hand(&[(b::LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::PINE_LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::BIRCH_LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::CHERRY_LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::ACACIA_LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::PALM_LOG, 1)], b::OAK_PLANKS, 4),
    hand(&[(b::OAK_PLANKS, 4)], b::WORKBENCH, 1),
    bench(&[(b::OAK_PLANKS, 4)], PICKAXE, 1),
    bench(&[(b::OAK_PLANKS, 2), (b::COBBLESTONE, 3)], STONE_PICKAXE, 1),
    bench(&[(b::OAK_PLANKS, 2), (IRON_INGOT, 3)], IRON_PICKAXE, 1),
    bench(&[(b::OAK_PLANKS, 2), (DIAMOND, 3)], DIAMOND_PICKAXE, 1),
    bench(&[(b::OAK_PLANKS, 2), (b::COBBLESTONE, 1)], HOE, 1),
    bench(&[(b::OAK_PLANKS, 1), (b::COBBLESTONE, 2)], SWORD, 1),
    bench(&[(b::OAK_PLANKS, 1), (IRON_INGOT, 2)], IRON_SWORD, 1),
    bench(&[(b::OAK_PLANKS, 1), (DIAMOND, 2)], DIAMOND_SWORD, 1),
    bench(&[(b::OAK_PLANKS, 2), (b::COBBLESTONE, 3)], AXE, 1),
    bench(&[(COPPER_INGOT, 3)], b::BUCKET_EMPTY, 1),
    bench(&[(b::COBBLESTONE, 8)], b::KILN, 1),
    bench(&[(b::OAK_PLANKS, 3), (FLEECE, 3)], b::BEDROLL, 1),
    bench(&[(FLEECE, 4)], b::WOOL, 1),
    bench(&[(COAL, 1), (b::OAK_PLANKS, 1)], b::AMBER_LANTERN, 2),
    bench(&[(b::COBBLESTONE, 4)], b::MOSS_BRICK, 4),
    bench(&[(GOLD_INGOT, 2), (DUSK_SHARD, 2)], RECALL_CHARM, 1),
    bench(&[(b::OAK_PLANKS, 3), (FLEECE, 2)], BOW, 1),
    bench(&[(b::OAK_PLANKS, 1), (b::COBBLESTONE, 1)], ARROW, 4),
    bench(&[(COPPER_INGOT, 2), (b::CLEAR_GLASS, 1)], SPYGLASS, 1),
    bench(&[(IRON_INGOT, 2), (COPPER_INGOT, 1)], EXPLORER_COMPASS, 1),
    bench(&[(GOLD_INGOT, 2), (b::OAK_PLANKS, 2)], BUILDER_WAND, 1),
    bench(&[(IRON_INGOT, 6)], IRON_ARMOR, 1),
    bench(&[(DIAMOND, 6)], DIAMOND_ARMOR, 1),
    bench(&[(IRON_INGOT, 3)], IRON_HELMET, 1),
    bench(&[(IRON_INGOT, 4)], IRON_LEGGINGS, 1),
    bench(&[(IRON_INGOT, 2)], IRON_BOOTS, 1),
    bench(&[(DIAMOND, 3)], DIAMOND_HELMET, 1),
    bench(&[(DIAMOND, 4)], DIAMOND_LEGGINGS, 1),
    bench(&[(DIAMOND, 2)], DIAMOND_BOOTS, 1),
    bench(&[(APPLE, 1), (GOLD_INGOT, 2)], GOLDEN_APPLE, 1),
    bench(&[(b::OAK_PLANKS, 3), (FLEECE, 1)], FISHING_ROD, 1),
    bench(&[(b::OAK_PLANKS, 8)], b::CRATE, 1),
    kiln(&[(IRON_INGOT, 1), (COAL, 1)], STEEL_PLATE, 2),
    kiln(&[(b::COBBLESTONE, 2), (b::SAND, 1)], b::CONCRETE, 4),
    kiln(&[(b::GRAVEL, 2), (COAL, 1)], b::ASPHALT, 4),
    bench(&[(b::ASPHALT, 4), (b::SAND, 1)], b::ROAD_MARKING, 4),
    bench(&[(STEEL_PLATE, 2)], b::STEEL_FRAME, 4),
    bench(&[(b::CLEAR_GLASS, 2), (STEEL_PLATE, 1)], b::CURTAIN_WALL, 4),
    bench(&[(b::CURTAIN_WALL, 4), (b::AMBER_LANTERN, 1)], b::LIT_WINDOW, 4),
    bench(&[(COPPER_INGOT, 2), (GOLD_INGOT, 1)], MICROCHIP, 2),
    bench(&[(COPPER_INGOT, 1), (IRON_INGOT, 1), (COAL, 1)], BATTERY, 1),
    bench(&[(MICROCHIP, 1), (b::CLEAR_GLASS, 2)], b::NEON_SIGN, 2),
    bench(&[(MICROCHIP, 1), (b::CLEAR_GLASS, 2), (STEEL_PLATE, 1)], b::SOLAR_PANEL, 2),
    bench(&[(MICROCHIP, 2), (STEEL_PLATE, 2)], b::SERVER_RACK, 1),
    bench(&[(STEEL_PLATE, 3), (BATTERY, 1)], b::MACHINE_BLOCK, 1),
    bench(&[(MICROCHIP, 2), (BATTERY, 1), (STEEL_PLATE, 2)], ROBOT_CORE, 1),
    bench(&[(b::OAK_PLANKS, 3), (STEEL_PLATE, 1)], b::SCAFFOLD, 6),
    bench(&[(FEATHER, 6), (FLEECE, 4), (COPPER_INGOT, 2)], GLIDER, 1),
    bench(&[(FLEECE, 1), (b::OAK_PLANKS, 2), (COPPER_INGOT, 1)], b::SPRING_PAD, 2),
    bench(&[(COAL, 3), (DUSK_SHARD, 1), (b::OAK_PLANKS, 2)], b::BLAST_BARREL, 2),
    kiln(&[(b::IRON_ORE, 1), (COAL, 1)], IRON_INGOT, 1),
    kiln(&[(b::COPPER_ORE, 1), (COAL, 1)], COPPER_INGOT, 1),
    kiln(&[(b::GOLD_ORE, 1), (COAL, 1)], GOLD_INGOT, 1),
    kiln(&[(b::IRON_ORE, 2), (b::OAK_PLANKS, 3)], IRON_INGOT, 2),
    kiln(&[(GRAIN, 3)], RATION, 1),
    kiln(&[(RAW_MEAT, 2), (COAL, 1)], COOKED_MEAT, 2),
    kiln(&[(RAW_MEAT, 1), (b::OAK_PLANKS, 2)], COOKED_MEAT, 1),
    kiln(&[(b::SAND, 2), (COAL, 1)], b::CLEAR_GLASS, 2),
    kiln(&[(b::COBBLESTONE, 2), (COAL, 1)], b::STONE, 2),
    kiln(&[(b::CLAY, 2), (COAL, 1)], b::TERRACOTTA_RED, 2),
    kiln(&[(b::CLAY, 4), (COAL, 1)], b::BRICKS, 4),
    kiln(&[(RAW_FISH, 2), (COAL, 1)], COOKED_FISH, 2),
    kiln(&[(RAW_FISH, 1), (b::OAK_PLANKS, 2)], COOKED_FISH, 1),
    kiln(&[(b::GRAVEL, 3), (COAL, 1)], b::COBBLESTONE, 3),
    kiln(&[(b::MUD, 2), (COAL, 1)], b::TERRACOTTA_OCHRE, 2),
    kiln(&[(b::LOG, 2)], COAL, 1),
    // Homestead furniture and resonance circuits.
    bench(&[(b::OAK_PLANKS, 8)], b::STORAGE_BOX, 1),
    bench(&[(b::OAK_PLANKS, 6)], b::DOOR_CLOSED, 2),
    bench(&[(b::OAK_PLANKS, 3)], b::LADDER, 4),
    bench(&[(b::COBBLESTONE, 1), (b::OAK_PLANKS, 1)], b::LEVER_OFF, 1),
    bench(&[(b::COBBLESTONE, 2)], b::PLATE_OFF, 1),
    bench(&[(COPPER_INGOT, 1), (DUSK_SHARD, 1)], b::WIRE_OFF, 12),
    bench(&[(COPPER_INGOT, 1), (b::GLOW_CRYSTAL, 1)], b::WIRE_OFF, 12),
    bench(&[(b::AMBER_LANTERN, 1), (COPPER_INGOT, 1), (b::CLEAR_GLASS, 1)], b::LAMP_OFF, 1),
    bench(&[(IRON_INGOT, 5), (COAL, 1)], b::HERB_CAULDRON, 1),
    bench(&[(DIAMOND, 2), (b::OBSIDIAN, 4), (FLEECE, 2)], b::INSCRIPTION_TABLE, 1),
    bench(&[(b::OAK_PLANKS, 6), (b::REED, 3)], b::BOOKSHELF, 1),
    bench(&[(b::CLEAR_GLASS, 3)], GLASS_VIAL, 4),
    // Railways.
    bench(&[(IRON_INGOT, 3), (b::OAK_PLANKS, 2)], b::RAIL, 12),
    bench(&[(GOLD_INGOT, 3), (COPPER_INGOT, 1), (b::OAK_PLANKS, 1)], b::BOOSTER_RAIL, 6),
    hand(&[(b::RAIL, 1)], CURVED_RAIL, 1),
    hand(&[(CURVED_RAIL, 1)], b::RAIL, 1),
    bench(&[(IRON_INGOT, 5)], MINE_CART, 1),
    // Potions at the herb cauldron.
    brew(&[(GLASS_VIAL, 1), (b::WILDFLOWER_BLUE, 1), (GRAIN, 1)], POTION_SWIFT),
    brew(&[(GLASS_VIAL, 1), (b::WILDFLOWER_GOLD, 1), (FLEECE, 1)], POTION_LEAP),
    brew(&[(GLASS_VIAL, 1), (APPLE, 1), (b::WILDFLOWER_CORAL, 1)], POTION_MENDING),
    brew(&[(GLASS_VIAL, 1), (b::MAGMA, 1), (COAL, 1)], POTION_EMBER),
    brew(&[(GLASS_VIAL, 1), (b::KELP, 2), (RAW_FISH, 1)], POTION_GILLS),
    brew(&[(GLASS_VIAL, 1), (COOKED_MEAT, 1), (DUSK_SHARD, 1)], POTION_MIGHT),
    brew(&[(GLASS_VIAL, 1), (FLEECE, 2), (b::PETAL_CARPET, 1)], POTION_FEATHER),
    brew(&[(GLASS_VIAL, 1), (IRON_INGOT, 1), (b::MUSHROOM, 1)], POTION_STONESKIN),
    // Lights, fences and tools.
    hand(&[(COAL, 1), (b::OAK_PLANKS, 1)], b::TORCH, 4),
    bench(&[(b::OAK_PLANKS, 4)], b::FENCE, 3),
    bench(&[(b::OAK_PLANKS, 2), (IRON_INGOT, 3)], IRON_AXE, 1),
    bench(&[(b::OAK_PLANKS, 2), (DIAMOND, 3)], DIAMOND_AXE, 1),
    bench(&[(THORN, 1), (FEATHER, 1), (b::OAK_PLANKS, 1)], ARROW, 10),
    bench(&[(b::OAK_PLANKS, 3), (CAVE_SILK, 2)], BOW, 1),
    bench(&[(b::OAK_PLANKS, 3), (CAVE_SILK, 1)], FISHING_ROD, 1),
    bench(&[(SPORE_DUST, 1), (COAL, 1)], FIREWORK, 3),
    bench(&[(SPORE_DUST, 2), (b::OAK_PLANKS, 2)], b::BLAST_BARREL, 2),
    bench(&[(DUSK_SHARD, 6), (b::DEEPSLATE, 8), (GOLD_INGOT, 2)], b::DUSK_ALTAR, 1),
    bench(&[(DUSK_HEART, 1), (DIAMOND, 3), (GOLD_INGOT, 3)], DAWN_BLADE, 1),
    // Modern building materials.
    bench(&[(STEEL_PLATE, 1), (BATTERY, 1)], b::LIFT, 6),
    bench(&[(b::CLEAR_GLASS, 2), (COPPER_INGOT, 1), (b::GLOW_CRYSTAL, 1)], b::NEON_CYAN, 4),
    bench(&[(b::CLEAR_GLASS, 2), (COPPER_INGOT, 1), (COAL, 1)], b::NEON_AMBER, 4),
    bench(&[(b::CLEAR_GLASS, 4), (COAL, 1)], b::GLASS_DARK, 4),
    bench(&[(b::CLEAR_GLASS, 4), (COPPER_INGOT, 1)], b::GLASS_BRONZE, 4),
    bench(&[(b::CLEAR_GLASS, 4), (b::KELP, 1)], b::GLASS_TEAL, 4),
    bench(&[(b::CONCRETE, 4), (IRON_INGOT, 1)], b::PANEL_WHITE, 6),
    bench(&[(b::CONCRETE, 4), (COAL, 1)], b::PANEL_DARK, 6),
    // Coloured blocks.
    bench(&[(b::LIMESTONE, 4), (FLEECE, 1)], b::PAINT + 0, 4),
    bench(&[(b::LIMESTONE, 4), (b::COBBLESTONE, 1)], b::PAINT + 1, 4),
    bench(&[(b::LIMESTONE, 4), (COAL, 1)], b::PAINT + 2, 4),
    bench(&[(b::LIMESTONE, 4), (APPLE, 1)], b::PAINT + 3, 4),
    bench(&[(b::LIMESTONE, 4), (b::TERRACOTTA_OCHRE, 1)], b::PAINT + 4, 4),
    bench(&[(b::LIMESTONE, 4), (b::WILDFLOWER_GOLD, 1)], b::PAINT + 5, 4),
    bench(&[(b::LIMESTONE, 4), (b::REED, 1)], b::PAINT + 6, 4),
    bench(&[(b::LIMESTONE, 4), (b::MOSS_BLOCK, 1)], b::PAINT + 7, 4),
    bench(&[(b::LIMESTONE, 4), (b::KELP, 1)], b::PAINT + 8, 4),
    bench(&[(b::LIMESTONE, 4), (b::WILDFLOWER_BLUE, 1)], b::PAINT + 9, 4),
    bench(&[(b::LIMESTONE, 4), (DUSK_SHARD, 1)], b::PAINT + 10, 4),
    bench(&[(b::LIMESTONE, 4), (b::WILDFLOWER_CORAL, 1)], b::PAINT + 11, 4),
    // Slabs and stairs.
    bench(&[(b::OAK_PLANKS, 3)], b::SHAPED + 0, 6),
    bench(&[(b::OAK_PLANKS, 4)], b::SHAPED + 2, 4),
    bench(&[(b::COBBLESTONE, 3)], b::SHAPED + 6, 6),
    bench(&[(b::COBBLESTONE, 4)], b::SHAPED + 8, 4),
    bench(&[(b::BRICKS, 3)], b::SHAPED + 12, 6),
    bench(&[(b::BRICKS, 4)], b::SHAPED + 14, 4),
    bench(&[(b::LIMESTONE, 3)], b::SHAPED + 18, 6),
    bench(&[(b::LIMESTONE, 4)], b::SHAPED + 20, 4),
    bench(&[(b::CONCRETE, 3)], b::SHAPED + 24, 6),
    bench(&[(b::CONCRETE, 4)], b::SHAPED + 26, 4),
    bench(&[(b::SANDSTONE, 3)], b::SHAPED + 30, 6),
    bench(&[(b::SANDSTONE, 4)], b::SHAPED + 32, 4),
    bench(&[(b::MOSS_BRICK, 3)], b::SHAPED + 36, 6),
    bench(&[(b::MOSS_BRICK, 4)], b::SHAPED + 38, 4),
    bench(&[(b::DEEPSLATE, 3)], b::SHAPED + 42, 6),
    bench(&[(b::DEEPSLATE, 4)], b::SHAPED + 44, 4),
];

/// Scans the cells around `feet` for crafting stations.
pub fn find_nearby_stations(
    mut block_at: impl FnMut(i32, i32, i32) -> BlockId,
    feet: [i32; 3],
) -> NearbyStations {
    let mut found = NearbyStations::default();
    for dy in -2..=3 {
        for dz in -4..=4 {
            for dx in -4..=4 {
                match block_at(feet[0] + dx, feet[1] + dy, feet[2] + dz) {
                    b::WORKBENCH => found.workbench = true,
                    b::KILN => found.kiln = true,
                    b::HERB_CAULDRON => found.cauldron = true,
                    _ => {}
                }
                if found.workbench && found.kiln && found.cauldron {
                    return found;
                }
            }
        }
    }
    found
}

pub fn mining_seconds(block: BlockId, held: ItemId, blocks: &BlockRegistry) -> f32 {
    if !blocks.get(block).collidable {
        return 0.20;
    }
    if let Some((required, hardness)) = masonry_requirement(block) {
        let tier = pickaxe_tier(held);
        let speed: f32 = match tier {
            0 => 5.0,
            1 => 1.0,
            2 => 0.72,
            3 => 0.52,
            _ => 0.40,
        };
        // Using too weak a pickaxe still works, just as slowly as the bare hand.
        let speed = if tier < required { speed.max(4.0) } else { speed };
        return 0.72 * hardness * speed;
    }
    if is_wood(block) {
        return match held {
            AXE => 0.42,
            IRON_AXE => 0.28,
            DIAMOND_AXE => 0.18,
            _ => 1.65,
        };
    }
    if is_leaves(block) {
        return 0.30;
    }
    0.54
}

fn is_wood(block: BlockId) -> bool {
    matches!(
        material_of(block),
        b::LOG
            | b::PINE_LOG
            | b::BIRCH_LOG
            | b::CHERRY_LOG
            | b::ACACIA_LOG
            | b::PALM_LOG
            | b::OAK_PLANKS
            | b::WORKBENCH
            | b::BEDROLL
            | b::TREASURE_CHEST
            | b::CRATE
            | b::SPRING_PAD
            | b::BLAST_BARREL
            | b::FENCE
            | b::STORAGE_BOX
            | b::BOOKSHELF
    )
}

pub const fn is_leaves(block: BlockId) -> bool {
    matches!(block, b::LEAVES | b::PINE_LEAVES | b::BIRCH_LEAVES | b::CHERRY_LEAVES
        | b::AUTUMN_LEAVES_RED | b::AUTUMN_LEAVES_GOLD | b::ACACIA_LEAVES | b::PALM_LEAVES)
}

/// Deterministic bonus drop for a broken block at `pos` (apples from leaves).
pub fn bonus_drop(block: BlockId, pos: [i32; 3], seed: u64) -> Option<ItemStack> {
    if !is_leaves(block) {
        return None;
    }
    let h = crate::world::terrain::hash64(
        seed ^ (pos[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (pos[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (pos[2] as u64).wrapping_mul(0x1656_67B1_9E37_79F9),
    );
    (h % 9 == 0).then_some(ItemStack::new(APPLE, 1))
}

pub fn block_drops(block: BlockId, held: ItemId) -> [ItemStack; 2] {
    let item = match block {
        b::TREASURE_CHEST => b::CRATE,
        b::GRASS | b::SAVANNA_GRASS | b::GARDEN_SOIL | b::SNOWY_GRASS | b::FOREST_FLOOR => b::DIRT,
        b::PALE_ROCK => b::LIMESTONE,
        b::MOSSY_ROCK => b::COBBLESTONE,
        b::TALL_GRASS | b::SAVANNA_TALL_GRASS | b::SUNGRAIN_SEEDLING | b::SUNGRAIN_GREEN => SEED,
        b::SUNGRAIN_RIPE => return [ItemStack::new(GRAIN, 3), ItemStack::new(SEED, 1)],
        b::STONE => b::COBBLESTONE,
        b::COAL_ORE => COAL,
        b::DIAMOND_ORE => DIAMOND,
        b::DUSK_CORE => DUSK_SHARD,
        _ => crate::world::block::base_state(block),
    };
    let harvestable = masonry_requirement(block).is_none_or(|(tier, _)| pickaxe_tier(held) >= tier);
    let count = if valid_item(item) && harvestable { 1 } else { 0 };
    [ItemStack::new(item, count), ItemStack::new(EMPTY, 0)]
}
