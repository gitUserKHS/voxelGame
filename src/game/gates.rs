use crate::world::block::block_id;
use crate::world::dimension::DimensionId;
use crate::world::types::{BlockId, IVec3};
use crate::world::world::World;

pub const CHARGE_SECONDS: f32 = 1.35;
const OPEN_SECONDS: f32 = 12.0;

pub fn is_gate_block(id: BlockId) -> bool {
    matches!(id, block_id::RIFT_PORTAL | block_id::AETHER_PORTAL)
}

pub fn gateway_destination(from: DimensionId, id: BlockId) -> Option<DimensionId> {
    use DimensionId::*;
    match (from, id) {
        (Overworld, block_id::RIFT_PORTAL) => Some(EmberDepths),
        (Overworld, block_id::AETHER_PORTAL) => Some(AetherIsles),
        (EmberDepths, block_id::RIFT_PORTAL) | (AetherIsles, block_id::AETHER_PORTAL) => {
            Some(Overworld)
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    base: IVec3,
    axis_x: bool,
    block: BlockId,
}

impl Gate {
    pub fn destination(self, from: DimensionId) -> Option<DimensionId> {
        gateway_destination(from, self.block)
    }

    pub fn from_cell(world: &World, mut pos: IVec3) -> Option<Self> {
        let block = world.get_block(pos.x, pos.y, pos.z, false);
        gateway_destination(world.dimension(), block)?;
        let sample = |x, y, z| world.get_block(x, y, z, false);
        let axis_x =
            sample(pos.x - 1, pos.y, pos.z) == block || sample(pos.x + 1, pos.y, pos.z) == block;
        let (dx, dz) = if axis_x { (1, 0) } else { (0, 1) };
        for _ in 0..3 {
            if sample(pos.x, pos.y - 1, pos.z) != block {
                break;
            }
            pos.y -= 1;
        }
        for _ in 0..2 {
            if sample(pos.x - dx, pos.y, pos.z - dz) != block {
                break;
            }
            pos.x -= dx;
            pos.z -= dz;
        }
        let (frame, sill) = if block == block_id::RIFT_PORTAL {
            (block_id::OBSIDIAN, block_id::OBSIDIAN)
        } else {
            (block_id::MOONSTONE, block_id::CLOUDSTONE)
        };
        let at = |w, y| sample(pos.x + dx * w, pos.y + y, pos.z + dz * w);
        let intact = (0..4)
            .all(|y| at(-1, y) == frame && at(3, y) == frame && (0..3).all(|w| at(w, y) == block))
            && (0..3).all(|w| at(w, -1) == sill && at(w, 4) == frame);
        intact.then_some(Self {
            base: pos,
            axis_x,
            block,
        })
    }

    fn signal(self, strength: f32) -> [f32; 4] {
        [
            self.base.x as f32 + if self.axis_x { 1.5 } else { 0.5 },
            self.base.y as f32 + 2.0,
            self.base.z as f32 + if self.axis_x { 0.5 } else { 1.5 },
            if self.block == block_id::RIFT_PORTAL {
                -strength
            } else {
                strength
            },
        ]
    }
}

#[derive(Default)]
pub struct GateResonance {
    aimed: Option<Gate>,
    held: f32,
    open: Option<(Gate, f32)>,
}

impl GateResonance {
    pub fn update(&mut self, aimed: Option<Gate>, holding: bool, dt: f32) -> bool {
        self.open = self
            .open
            .and_then(|(gate, time)| (time > dt).then_some((gate, time - dt)));
        if self.aimed != aimed || !holding || aimed.is_none() {
            self.held = 0.0;
        }
        self.aimed = aimed;
        let Some(gate) = aimed else { return false };
        if holding && !self.is_open(gate) {
            self.held += dt;
            if self.held >= CHARGE_SECONDS {
                self.open = Some((gate, OPEN_SECONDS));
                self.held = 0.0;
                return true;
            }
        }
        false
    }

    pub fn progress(&self) -> f32 {
        self.held / CHARGE_SECONDS
    }

    pub fn is_open(&self, gate: Gate) -> bool {
        self.open.is_some_and(|(active, _)| active == gate)
    }

    pub fn signal(&self) -> [f32; 4] {
        if let Some((gate, _)) = self.open {
            return gate.signal(1.0);
        }
        self.aimed
            .map_or([0.0; 4], |gate| gate.signal(self.progress() * 0.60))
    }
}
