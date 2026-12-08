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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldMode {
    #[default]
    Creative,
    Survival,
}

impl WorldMode {
    pub const ALL: [Self; 2] = [Self::Creative, Self::Survival];
    pub const fn creative(self) -> bool {
        matches!(self, Self::Creative)
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Creative => "크리에이티브",
            Self::Survival => "서바이벌",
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
pub const EQUIPMENT_AND_RESOURCES: [ItemDefinition; 9] = [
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
            hint: if is_bucket(id) {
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
    is_placeable(id) || (id >= SEED && id <= AXE)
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
        std::mem::take(&mut self.contents)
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
    }
}

#[derive(Clone, Copy)]
pub struct Recipe {
    pub inputs: &'static [(ItemId, u16)],
    pub result: ItemStack,
}

pub const RECIPES: [Recipe; 12] = [
    Recipe {
        inputs: &[(b::LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::PINE_LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::BIRCH_LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::CHERRY_LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::ACACIA_LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::PALM_LOG, 1)],
        result: ItemStack::new(b::OAK_PLANKS, 4),
    },
    Recipe {
        inputs: &[(b::OAK_PLANKS, 4)],
        result: ItemStack::new(PICKAXE, 1),
    },
    Recipe {
        inputs: &[(b::OAK_PLANKS, 2), (b::COBBLESTONE, 1)],
        result: ItemStack::new(HOE, 1),
    },
    Recipe {
        inputs: &[(b::OAK_PLANKS, 1), (b::COBBLESTONE, 2)],
        result: ItemStack::new(SWORD, 1),
    },
    Recipe {
        inputs: &[(b::OAK_PLANKS, 2), (b::COBBLESTONE, 3)],
        result: ItemStack::new(AXE, 1),
    },
    Recipe {
        inputs: &[(GRAIN, 3)],
        result: ItemStack::new(RATION, 1),
    },
    Recipe {
        inputs: &[(b::COBBLESTONE, 3)],
        result: ItemStack::new(b::BUCKET_EMPTY, 1),
    },
];

pub fn mining_seconds(block: BlockId, held: ItemId, blocks: &BlockRegistry) -> f32 {
    if !blocks.get(block).collidable {
        return 0.20;
    }
    if is_masonry(block) {
        return if held == PICKAXE { 0.72 } else { 3.6 };
    }
    if is_wood(block) {
        return if held == AXE { 0.42 } else { 1.65 };
    }
    0.54
}

fn is_wood(block: BlockId) -> bool {
    matches!(
        block,
        b::LOG
            | b::PINE_LOG
            | b::BIRCH_LOG
            | b::CHERRY_LOG
            | b::ACACIA_LOG
            | b::PALM_LOG
            | b::OAK_PLANKS
    )
}

fn is_masonry(block: BlockId) -> bool {
    matches!(
        block,
        b::STONE
            | b::COBBLESTONE
            | b::DEEPSLATE
            | b::BASALT
            | b::GRANITE
            | b::LIMESTONE
            | b::OBSIDIAN
            | b::COAL_ORE
            | b::IRON_ORE
            | b::COPPER_ORE
            | b::GOLD_ORE
            | b::DIAMOND_ORE
    )
}

pub fn block_drops(block: BlockId, held: ItemId) -> [ItemStack; 2] {
    let item = match block {
        b::GRASS | b::SAVANNA_GRASS | b::GARDEN_SOIL => b::DIRT,
        b::TALL_GRASS | b::SAVANNA_TALL_GRASS | b::SUNGRAIN_SEEDLING | b::SUNGRAIN_GREEN => SEED,
        b::SUNGRAIN_RIPE => return [ItemStack::new(GRAIN, 3), ItemStack::new(SEED, 1)],
        b::STONE => b::COBBLESTONE,
        _ => block,
    };
    let count = if valid_item(item) && (!is_masonry(block) || held == PICKAXE) {
        1
    } else {
        0
    };
    [ItemStack::new(item, count), ItemStack::new(EMPTY, 0)]
}
