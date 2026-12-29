//! Potions and timed status effects, experience levels, tool inscriptions and storage boxes.

use crate::game::items::{item, ItemId, ItemStack, STACK_LIMIT};
use crate::game::player::HotbarState;
use crate::world::dimension::DimensionId;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Status effects

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Swift,
    Leap,
    Mending,
    Ember,
    Gills,
    Might,
    Feather,
    Stoneskin,
}

impl Effect {
    pub const ALL: [Effect; 8] = [
        Effect::Swift,
        Effect::Leap,
        Effect::Mending,
        Effect::Ember,
        Effect::Gills,
        Effect::Might,
        Effect::Feather,
        Effect::Stoneskin,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Effect::Swift => "신속",
            Effect::Leap => "도약",
            Effect::Mending => "재생",
            Effect::Ember => "불꽃 저항",
            Effect::Gills => "아가미",
            Effect::Might => "힘",
            Effect::Feather => "깃털",
            Effect::Stoneskin => "강철 피부",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Effect::Swift => "»",
            Effect::Leap => "⬆",
            Effect::Mending => "💗",
            Effect::Ember => "🔥",
            Effect::Gills => "💧",
            Effect::Might => "💪",
            Effect::Feather => "🍃",
            Effect::Stoneskin => "🛡",
        }
    }

    pub const fn color(self) -> [u8; 3] {
        match self {
            Effect::Swift => [96, 190, 240],
            Effect::Leap => [120, 230, 120],
            Effect::Mending => [240, 110, 160],
            Effect::Ember => [240, 140, 50],
            Effect::Gills => [60, 120, 220],
            Effect::Might => [220, 70, 60],
            Effect::Feather => [236, 232, 214],
            Effect::Stoneskin => [150, 156, 170],
        }
    }

    /// Effect and duration (seconds) granted by drinking a potion.
    pub const fn of_potion(id: ItemId) -> Option<(Effect, f32)> {
        Some(match id {
            item::POTION_SWIFT => (Effect::Swift, 180.0),
            item::POTION_LEAP => (Effect::Leap, 180.0),
            item::POTION_MENDING => (Effect::Mending, 45.0),
            item::POTION_EMBER => (Effect::Ember, 180.0),
            item::POTION_GILLS => (Effect::Gills, 180.0),
            item::POTION_MIGHT => (Effect::Might, 180.0),
            item::POTION_FEATHER => (Effect::Feather, 180.0),
            item::POTION_STONESKIN => (Effect::Stoneskin, 180.0),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveEffect {
    pub effect: Effect,
    pub seconds: f32,
}

/// Active effects; drinking the same potion again refreshes its timer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EffectSet {
    #[serde(default)]
    pub active: Vec<ActiveEffect>,
}

impl EffectSet {
    pub fn add(&mut self, effect: Effect, seconds: f32) {
        match self.active.iter_mut().find(|a| a.effect == effect) {
            Some(a) => a.seconds = a.seconds.max(seconds),
            None => self.active.push(ActiveEffect { effect, seconds }),
        }
    }

    pub fn has(&self, effect: Effect) -> bool {
        self.active.iter().any(|a| a.effect == effect && a.seconds > 0.0)
    }

    /// Counts timers down; returns effects that just ran out.
    pub fn tick(&mut self, dt: f32) -> Vec<Effect> {
        let mut ended = Vec::new();
        self.active.retain_mut(|a| {
            a.seconds -= dt;
            if a.seconds <= 0.0 {
                ended.push(a.effect);
                false
            } else {
                true
            }
        });
        ended
    }

    pub fn clear(&mut self) {
        self.active.clear();
    }

    pub fn sanitize(&mut self) {
        self.active.retain(|a| a.seconds.is_finite() && a.seconds > 0.0);
        for a in &mut self.active {
            a.seconds = a.seconds.min(600.0);
        }
        self.active.dedup_by_key(|a| a.effect);
    }
}

// ---------------------------------------------------------------------------
// Experience

/// Points needed to go from `level` to `level + 1`.
pub const fn points_for_next(level: u32) -> u32 {
    7 + level * 2
}

/// Level reached with `total` points and the progress (0..1) toward the next.
pub fn level_of(total: u32) -> (u32, f32) {
    let mut level = 0;
    let mut left = total;
    while left >= points_for_next(level) {
        left -= points_for_next(level);
        level += 1;
    }
    (level, left as f32 / points_for_next(level) as f32)
}

/// Total points that make up `level` whole levels.
pub fn points_for_level(level: u32) -> u32 {
    (0..level).map(points_for_next).sum()
}

/// Experience granted for mining a block (ores only).
pub const fn mining_experience(block: crate::world::types::BlockId) -> u32 {
    use crate::world::block::block_id as b;
    match block {
        b::COAL_ORE => 1,
        b::COPPER_ORE | b::IRON_ORE => 2,
        b::GOLD_ORE => 3,
        b::DIAMOND_ORE => 6,
        b::GLOW_CRYSTAL | b::MOONSTONE => 2,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Inscriptions (tool runes)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rune {
    /// Faster mining.
    Haste,
    /// Extra ore drops.
    Bounty,
    /// Extra melee damage.
    Keen,
    /// Stronger arrows.
    Power,
    /// Extra armor protection.
    Guard,
    /// Bonus catches while fishing.
    Lure,
}

pub const MAX_RANK: u8 = 3;

impl Rune {
    pub const ALL: [Rune; 6] = [Rune::Haste, Rune::Bounty, Rune::Keen, Rune::Power, Rune::Guard, Rune::Lure];

    pub const fn label(self) -> &'static str {
        match self {
            Rune::Haste => "쾌속",
            Rune::Bounty => "풍요",
            Rune::Keen => "예리함",
            Rune::Power => "강궁",
            Rune::Guard => "수호",
            Rune::Lure => "물때",
        }
    }

    pub const fn describe(self) -> &'static str {
        match self {
            Rune::Haste => "캐는 속도가 단계마다 30% 빨라져",
            Rune::Bounty => "광석을 캘 때 단계마다 20% 확률로 하나 더 나와",
            Rune::Keen => "근접 피해가 단계마다 2 늘어나",
            Rune::Power => "화살 피해가 단계마다 25% 늘어나",
            Rune::Guard => "받는 피해를 단계마다 8% 더 막아",
            Rune::Lure => "낚을 때 단계마다 15% 확률로 한 마리 더 낚여",
        }
    }

    /// Whether the rune can be carved into `id`.
    pub fn fits(self, id: ItemId) -> bool {
        use crate::game::items::{equip_slot, is_sword, pickaxe_tier, EquipSlot};
        match self {
            Rune::Haste => pickaxe_tier(id) > 0 || matches!(id, item::AXE | item::HOE),
            Rune::Bounty => pickaxe_tier(id) > 0,
            Rune::Keen => is_sword(id) || id == item::AXE,
            Rune::Power => id == item::BOW,
            Rune::Guard => equip_slot(id) == Some(EquipSlot::Chest),
            Rune::Lure => id == item::FISHING_ROD,
        }
    }

    /// Levels and dusk shards needed to carve `rank`.
    pub const fn cost(rank: u8) -> (u32, u16) {
        (2 + rank as u32 * 2, rank as u16)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inscription {
    pub item: ItemId,
    pub rune: Rune,
    pub rank: u8,
}

/// Highest rank the table allows with `shelves` bookshelves nearby.
pub const fn max_rank_for_shelves(shelves: u32) -> u8 {
    if shelves >= 8 {
        3
    } else if shelves >= 4 {
        2
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// Storage boxes

pub const STORAGE_TYPES: usize = 27;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StorageBox {
    pub dimension: DimensionId,
    pub pos: [i32; 3],
    #[serde(default)]
    pub items: Vec<ItemStack>,
}

impl StorageBox {
    pub fn count(&self, id: ItemId) -> u16 {
        self.items.iter().find(|s| s.item == id).map_or(0, |s| s.count)
    }

    /// How many of `stack` fit (by item kinds and the per-kind limit).
    pub fn room_for(&self, stack: ItemStack) -> u16 {
        let have = self.count(stack.item);
        if have == 0 && self.items.len() >= STORAGE_TYPES {
            return 0;
        }
        stack.count.min(STACK_LIMIT - have)
    }

    /// Stores what fits; returns how many were stored.
    pub fn put(&mut self, stack: ItemStack) -> u16 {
        let n = self.room_for(stack);
        if n == 0 {
            return 0;
        }
        match self.items.iter_mut().find(|s| s.item == stack.item) {
            Some(s) => s.count += n,
            None => self.items.push(ItemStack::new(stack.item, n)),
        }
        n
    }

    /// Takes up to `count`; returns how many were taken.
    pub fn take(&mut self, id: ItemId, count: u16) -> u16 {
        let Some(i) = self.items.iter().position(|s| s.item == id) else { return 0 };
        let n = count.min(self.items[i].count);
        self.items[i].count -= n;
        if self.items[i].count == 0 {
            self.items.remove(i);
        }
        n
    }

    /// Moves everything the bag can hold into it; returns how many items moved.
    pub fn take_all(&mut self, bag: &mut HotbarState) -> u32 {
        let mut moved = 0;
        self.items.retain_mut(|s| {
            let left = bag.collect(*s);
            moved += u32::from(s.count - left);
            s.count = left;
            left > 0
        });
        moved
    }

    /// Moves items of the kinds already in here out of the bag; returns how many moved.
    pub fn store_matching(&mut self, bag: &mut HotbarState) -> u32 {
        let mut moved = 0;
        for s in &mut self.items {
            let n = bag.count(s.item).min(STACK_LIMIT.saturating_sub(s.count));
            if n > 0 && bag.spend(s.item, n) {
                s.count += n;
                moved += u32::from(n);
            }
        }
        moved
    }

    pub fn sanitize(&mut self) {
        self.items.retain(|s| s.count > 0 && crate::game::items::valid_item(s.item));
        self.items.truncate(STORAGE_TYPES);
        for s in &mut self.items {
            s.count = s.count.min(STACK_LIMIT);
        }
    }
}
