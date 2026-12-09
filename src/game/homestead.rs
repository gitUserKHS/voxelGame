use crate::game::items::{item, Inventory, ItemId, ItemStack};
use crate::world::block::{block_id, is_replaceable_flora, is_sungrain, is_water};
use crate::world::dimension::DimensionId;
use crate::world::types::{DVec3, IVec3, SectionCoord, WORLD_MAX_Y};
use crate::world::world::World;
use serde::{Deserialize, Serialize};

const MAX_PLOTS: usize = 256;
pub const MAX_HEALTH: f32 = 20.0;
pub const MAX_STAMINA: f32 = 100.0;
pub const MAX_HUNGER: f32 = 20.0;

#[derive(Clone, Copy)]
pub struct Offer {
    pub cost: &'static [(ItemId, u16)],
    pub reward: (ItemId, u16),
    pub commission: bool,
}

pub const OFFERS: [Offer; 8] = [
    Offer {
        cost: &[(item::GRAIN, 3)],
        reward: (item::TOKEN, 2),
        commission: false,
    },
    Offer {
        cost: &[(item::FLEECE, 2)],
        reward: (item::TOKEN, 3),
        commission: false,
    },
    Offer {
        cost: &[(item::TOKEN, 1)],
        reward: (item::SEED, 4),
        commission: false,
    },
    Offer {
        cost: &[(item::TOKEN, 2)],
        reward: (item::RATION, 2),
        commission: false,
    },
    Offer {
        cost: &[(item::GOLD_INGOT, 1)],
        reward: (item::TOKEN, 4),
        commission: false,
    },
    Offer {
        cost: &[(item::TOKEN, 3)],
        reward: (item::COOKED_MEAT, 3),
        commission: false,
    },
    Offer {
        cost: &[(item::TOKEN, 6)],
        reward: (item::IRON_INGOT, 2),
        commission: false,
    },
    Offer {
        cost: &[(item::GRAIN, 5), (item::FLEECE, 2)],
        reward: (item::TOKEN, 8),
        commission: true,
    },
];

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Plot {
    pos: IVec3,
    growth: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Livestock {
    pub pos: [f64; 3],
    pub home: [f64; 3],
    pub feed: f32,
    pub wool: f32,
    pub young: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Homestead {
    #[serde(rename = "pack", default, skip_serializing)]
    legacy_pack: [u16; 5],
    plots: Vec<Plot>,
    pub livestock: Vec<Livestock>,
    pub health: f32,
    pub commissions: u32,
    pub dawns: u64,
    pub commission_dawn: Option<u64>,
    pub overworld_return: Option<[f64; 3]>,
    /// Survival food meter (`0..=MAX_HUNGER`).
    pub hunger: f32,
    /// Overworld bedroll the player last slept in; used as the respawn point.
    pub bed: Option<[i32; 3]>,
    /// Agent-based economies of the villages the player has visited.
    #[serde(default)]
    pub villages: Vec<crate::game::economy::VillageEconomy>,
    #[serde(default)]
    pub cities: Vec<crate::game::city::CityState>,
    /// Placed storage boxes and their contents.
    #[serde(default)]
    pub storage: Vec<crate::game::alchemy::StorageBox>,
    /// Potion effects running on the player.
    #[serde(default)]
    pub effects: crate::game::alchemy::EffectSet,
    /// Total experience points.
    #[serde(default)]
    pub experience: u32,
    /// Runes carved into tool kinds at the inscription table.
    #[serde(default)]
    pub inscriptions: Vec<crate::game::alchemy::Inscription>,
    /// Tamed fox companions (positions in the Overworld).
    #[serde(default)]
    pub companions: Vec<[f64; 3]>,
}

impl Default for Homestead {
    fn default() -> Self {
        Self {
            legacy_pack: [0; 5],
            plots: Vec::new(),
            livestock: Vec::new(),
            health: MAX_HEALTH,
            commissions: 0,
            dawns: 0,
            commission_dawn: None,
            overworld_return: None,
            hunger: MAX_HUNGER,
            bed: None,
            villages: Vec::new(),
            cities: Vec::new(),
            storage: Vec::new(),
            effects: Default::default(),
            experience: 0,
            inscriptions: Vec::new(),
            companions: Vec::new(),
        }
    }
}

impl Homestead {
    pub fn sanitize(&mut self) {
        self.villages.truncate(64);
        for village in &mut self.villages {
            village.citizens.truncate(16);
            village.sanitize();
        }
        self.cities.truncate(16);
        for city in &mut self.cities {
            city.sanitize();
        }
        self.storage.truncate(4096);
        for b in &mut self.storage {
            b.sanitize();
        }
        self.effects.sanitize();
        self.experience = self.experience.min(1_000_000);
        self.inscriptions.retain(|i| i.rank >= 1 && i.rank <= crate::game::alchemy::MAX_RANK);
        self.inscriptions.truncate(64);
        self.companions.retain(|p| p.iter().all(|v| v.is_finite() && v.abs() <= crate::world::types::WORLD_COORD_LIMIT));
        self.companions.truncate(8);
        self.plots.truncate(MAX_PLOTS);
        self.livestock.truncate(48);
        self.overworld_return = self.overworld_return.filter(|pos| {
            pos.iter().all(|v| v.is_finite() && v.abs() <= crate::world::types::WORLD_COORD_LIMIT)
        });
        self.hunger = if self.hunger.is_finite() {
            self.hunger.clamp(0.0, MAX_HUNGER)
        } else {
            MAX_HUNGER
        };
        self.bed = self.bed.filter(|pos| {
            pos.iter().all(|&v| f64::from(v).abs() <= crate::world::types::WORLD_COORD_LIMIT)
        });
        self.health = if self.health.is_finite() {
            self.health.clamp(1.0, MAX_HEALTH)
        } else {
            MAX_HEALTH
        };
    }

    pub fn import_legacy_pack(&mut self, inventory: &mut Inventory) {
        let items = [item::SEED, item::GRAIN, item::FLEECE, item::TOKEN, item::RATION];
        for (id, count) in items.into_iter().zip(std::mem::take(&mut self.legacy_pack)) {
            inventory.add(ItemStack::new(id, count));
        }
    }

    pub fn can_trade(&self, inventory: &Inventory, offer: Offer, dawn: u64) -> bool {
        (!offer.commission || self.commission_dawn != Some(dawn))
            && inventory.can_exchange(offer.cost, ItemStack::new(offer.reward.0, offer.reward.1))
    }

    pub fn trade(&mut self, inventory: &mut Inventory, offer: Offer, dawn: u64) -> bool {
        if !self.can_trade(inventory, offer, dawn)
            || !inventory.exchange(offer.cost, ItemStack::new(offer.reward.0, offer.reward.1))
        {
            return false;
        }
        if offer.commission {
            self.commission_dawn = Some(dawn);
            self.commissions = self.commissions.saturating_add(1);
        }
        true
    }

    pub fn till(world: &World, p: IVec3) -> bool {
        let soil = world.get_block(p.x, p.y, p.z, false);
        let above = world.get_block(p.x, p.y + 1, p.z, false);
        p.y < WORLD_MAX_Y
            && matches!(
                soil,
                block_id::DIRT | block_id::GRASS | block_id::SAVANNA_GRASS | block_id::MUD
            )
            && (above == block_id::AIR || is_replaceable_flora(above))
            && world
                .set_block(p.x, p.y, p.z, block_id::GARDEN_SOIL)
                .is_some()
    }

    pub fn plant(&mut self, world: &World, soil: IVec3) -> bool {
        let p = IVec3::new(soil.x, soil.y + 1, soil.z);
        let cur = world.get_block(p.x, p.y, p.z, false);
        let existing = self.plots.iter().find(|plot| plot.pos == p).is_some();
        if world.dimension() != DimensionId::Overworld
            || p.y > WORLD_MAX_Y
            || (self.plots.len() >= MAX_PLOTS && !existing)

            || (cur != block_id::AIR && !is_replaceable_flora(cur))
            || world.get_block(soil.x, soil.y, soil.z, false) != block_id::GARDEN_SOIL
        {
            return false;
        }
        if world
            .set_block(p.x, p.y, p.z, block_id::SUNGRAIN_SEEDLING)
            .is_none()
        {
            return false;
        }

        self.plots.retain(|plot| plot.pos != p);
        self.plots.push(Plot {
            pos: p,
            growth: 0.0,
        });
        true
    }

    pub fn harvest(&mut self, world: &World, p: IVec3) -> bool {
        if world.get_block(p.x, p.y, p.z, false) != block_id::SUNGRAIN_RIPE
            || world
                .set_block(p.x, p.y, p.z, block_id::SUNGRAIN_SEEDLING)
                .is_none()
        {
            return false;
        }
        if let Some(plot) = self.plots.iter_mut().find(|plot| plot.pos == p) {
            plot.growth = 0.0;
        } else if self.plots.len() < MAX_PLOTS {
            self.plots.push(Plot {
                pos: p,
                growth: 0.0,
            });
        }


        true
    }

    pub fn grow(&mut self, world: &World, pos: DVec3, elapsed: f32, rain: bool) -> Vec<IVec3> {
        let mut changed = Vec::new();
        if world.dimension() != DimensionId::Overworld {
            return changed;
        }
        self.plots.retain_mut(|plot| {
            let p = plot.pos;
            if (p.x as f64 - pos.x).abs() > 100.0
                || (p.z as f64 - pos.z).abs() > 100.0
                || world
                    .revision_of(SectionCoord::from_world_block(p.x, p.y, p.z))
                    .is_none()
            {
                return true;
            }
            let block = world.get_block(p.x, p.y, p.z, false);
            if !is_sungrain(block) {
                return false;
            }
            if block == block_id::SUNGRAIN_RIPE {
                return true;
            }
            if world.get_block(p.x, p.y + 1, p.z, false) != block_id::AIR {
                return true;
            }
            let watered = rain
                || (-3_i32..=3).any(|dz| {
                    (-3_i32..=3).any(|dx| {
                        dx.abs() + dz.abs() <= 4
                            && is_water(world.get_block(p.x + dx, p.y - 1, p.z + dz, false))
                    })
                });
            plot.growth += elapsed * if watered { 1.0 } else { 0.35 };
            if plot.growth >= 16.0 && world.set_block(p.x, p.y, p.z, block + 1).is_some() {
                plot.growth = 0.0;
                changed.push(p);
            }
            true
        });
        changed
    }
}

impl Homestead {
    pub fn storage_at(&self, dimension: crate::world::dimension::DimensionId, pos: [i32; 3]) -> Option<usize> {
        self.storage.iter().position(|b| b.dimension == dimension && b.pos == pos)
    }

    /// Rank of `rune` carved into `item` (0 when none).
    pub fn rune_rank(&self, item: crate::game::items::ItemId, rune: crate::game::alchemy::Rune) -> u8 {
        self.inscriptions.iter().find(|i| i.item == item && i.rune == rune).map_or(0, |i| i.rank)
    }

    pub fn level(&self) -> u32 {
        crate::game::alchemy::level_of(self.experience).0
    }
}
