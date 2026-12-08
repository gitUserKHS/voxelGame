use crate::game::items::{valid_item, Inventory, ItemStack, STACK_LIMIT};
use crate::world::block::{is_lava, is_water, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::types::{DVec3, SectionCoord, WORLD_COORD_LIMIT, WORLD_MIN_Y};
use crate::world::world::World;
use serde::{Deserialize, Serialize};

const LIMIT: usize = 640;
const LIFETIME: f32 = 300.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DroppedStack {
    pub stack: ItemStack,
    pub dimension: DimensionId,
    pub position: [f64; 3],
    pub age: f32,
    #[serde(default)]
    velocity: [f32; 3],
    #[serde(default)]
    pickup_delay: f32,
}

impl DroppedStack {
    pub fn pos(&self) -> DVec3 {
        let [x, y, z] = self.position;
        DVec3::new(x, y, z)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DroppedItems(Vec<DroppedStack>);

impl DroppedItems {
    pub fn sanitize(&mut self) {
        self.0.retain(|drop| {
            valid_item(drop.stack.item)
                && drop.stack.count > 0
                && drop.stack.count <= STACK_LIMIT
                && drop.age.is_finite()
                && drop.age < LIFETIME
                && drop
                    .position
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= WORLD_COORD_LIMIT)
                && drop
                    .velocity
                    .iter()
                    .all(|v| v.is_finite() && v.abs() <= 24.0)
                && drop.pickup_delay.is_finite()
        });
        self.0.truncate(LIMIT);
    }

    pub fn nearby(&self, dim: DimensionId, pos: DVec3) -> impl Iterator<Item = &DroppedStack> {
        self.0
            .iter()
            .filter(move |drop| drop.dimension == dim && (drop.pos() - pos).length() <= 96.0)
    }

    fn merge_index(
        &self,
        dim: DimensionId,
        pos: DVec3,
        stack: ItemStack,
        delay: f32,
    ) -> Option<usize> {
        self.0.iter().position(|drop| {
            drop.dimension == dim
                && drop.stack.item == stack.item
                && drop.stack.count.saturating_add(stack.count) <= STACK_LIMIT
                && drop.age < LIFETIME - 10.0
                && (drop.pickup_delay <= 0.35) == (delay <= 0.35)
                && (drop.pos() - pos).length() < 1.35
        })
    }

    pub fn room_for(&self, dim: DimensionId, pos: DVec3, stacks: &[ItemStack], delay: f32) -> bool {
        let slots = stacks
            .iter()
            .filter(|&&stack| stack.count > 0 && self.merge_index(dim, pos, stack, delay).is_none())
            .count();
        self.0.len() + slots <= LIMIT
    }

    pub fn spawn(
        &mut self,
        dim: DimensionId,
        pos: DVec3,
        stack: ItemStack,
        kick: DVec3,
        delay: f32,
    ) -> bool {
        if stack.count == 0 {
            return true;
        }
        if !valid_item(stack.item) {
            return false;
        }
        if let Some(index) = self.merge_index(dim, pos, stack, delay) {
            self.0[index].stack.count += stack.count;
            self.0[index].age = 0.0;
            return true;
        }
        if self.0.len() >= LIMIT {
            return false;
        }
        self.0.push(DroppedStack {
            stack,
            dimension: dim,
            position: [pos.x, pos.y, pos.z],
            age: 0.0,
            velocity: [kick.x as f32, kick.y as f32, kick.z as f32],
            pickup_delay: delay,
        });
        true
    }

    pub fn step(
        &mut self,
        world: &World,
        blocks: &BlockRegistry,
        inventory: &mut Inventory,
        player_feet: DVec3,
        dt: f32,
    ) -> u16 {
        let mut picked_up = 0_u16;
        let dt = dt.clamp(0.0, 0.05);
        self.0.retain_mut(|drop| {
            drop.age += dt;
            if drop.age >= LIFETIME {
                return false;
            }
            let pos = drop.pos();
            if drop.dimension != world.dimension() || (pos - player_feet).length() > 96.0 {
                return true;
            }
            let (x, y, z) = (
                pos.x.floor() as i32,
                pos.y.floor() as i32,
                pos.z.floor() as i32,
            );
            if y < WORLD_MIN_Y - 32 {
                return false;
            }
            if y >= WORLD_MIN_Y
                && world
                    .revision_of(SectionCoord::from_world_block(x, y, z))
                    .is_none()
            {
                return true;
            }
            drop.pickup_delay = (drop.pickup_delay - dt).max(0.0);
            let medium = world.get_block(x, y, z, false);
            if is_lava(medium) {
                return false;
            }
            if drop.pickup_delay <= 0.0
                && (pos - (player_feet + DVec3::new(0.0, 0.5, 0.0))).length() < 1.55
            {
                let remaining = inventory.collect(drop.stack);
                picked_up = picked_up.saturating_add(drop.stack.count - remaining);
                drop.stack.count = remaining;
                if remaining == 0 {
                    return false;
                }
            }
            let floating = is_water(medium);
            let on_ground = drop.velocity[1] <= 0.0
                && blocks
                    .get(world.get_block(x, (pos.y - 0.04).floor() as i32, z, false))
                    .collidable;
            let drag = if on_ground || floating { 6.0 } else { 0.75 };
            drop.velocity[1] = if floating {
                (drop.velocity[1] + dt * 5.0).min(0.75)
            } else {
                (drop.velocity[1] - dt * 15.0).max(-12.0)
            };
            for axis in [0, 2, 1] {
                let mut next = drop.position;
                next[axis] += f64::from(drop.velocity[axis] * dt);
                let [x, y, z] = next.map(|v| v.floor() as i32);
                let id = world.get_block(x, y, z, false);
                if blocks.get(id).collidable {
                    drop.velocity[axis] = 0.0;
                    if axis == 1 && next[1] < drop.position[1] {
                        drop.position[1] = y as f64 + 1.001;
                    }
                } else {
                    drop.position[axis] = next[axis];
                    if axis != 1 {
                        drop.velocity[axis] *= (1.0 - drag * dt).max(0.0);
                    }
                }
            }
            true
        });
        picked_up
    }
}
