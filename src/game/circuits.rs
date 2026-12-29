//! Resonance circuits: levers and pressure plates send a signal along resonance wire
//! (fading after 15 blocks) to lamps, doors, blast barrels, booster rails and junctions.

use crate::world::block::{block_id, is_circuit};
use crate::world::rail::{self, is_booster, is_rail, Rail};
use crate::world::types::{BlockId, IVec3};
use std::collections::{HashMap, HashSet, VecDeque};

/// Strength a source gives to the wire next to it; each wire step loses one.
pub const MAX_SIGNAL: u8 = 15;
/// Largest network one update will walk.
const MAX_NODES: usize = 768;
/// How far (in blocks, per axis) a network may reach from the edited block.
const MAX_REACH: i32 = 48;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CircuitUpdate {
    /// Blocks whose state must change.
    pub changes: Vec<(IVec3, BlockId)>,
    /// Blast barrels that just received a signal.
    pub ignite: Vec<IVec3>,
}

const SIDES: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

const fn is_wire(id: BlockId) -> bool {
    matches!(id, block_id::WIRE_OFF | block_id::WIRE_ON)
}

const fn is_source_on(id: BlockId) -> bool {
    matches!(id, block_id::LEVER_ON | block_id::PLATE_ON)
}

/// Neighbours a part connects to: the six faces, plus wire running up or down a step.
fn links(p: IVec3, id: BlockId, get: &impl Fn(IVec3) -> BlockId) -> Vec<IVec3> {
    let mut out: Vec<IVec3> = SIDES.iter().map(|&(dx, dy, dz)| IVec3::new(p.x + dx, p.y + dy, p.z + dz)).collect();
    if is_wire(id) {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dy in [-1, 1] {
                let q = IVec3::new(p.x + dx, p.y + dy, p.z + dz);
                if is_wire(get(q)) {
                    out.push(q);
                }
            }
        }
    }
    out
}

/// Recomputes the network touching `origin` (which may have just been removed).
pub fn solve(get: impl Fn(IVec3) -> BlockId, origin: IVec3) -> CircuitUpdate {
    // 1. Collect the connected parts.
    let mut nodes: HashMap<IVec3, BlockId> = HashMap::new();
    let mut queue = VecDeque::new();
    let seed_id = get(origin);
    if is_circuit(seed_id) {
        queue.push_back(origin);
    } else {
        for &(dx, dy, dz) in &SIDES {
            queue.push_back(IVec3::new(origin.x + dx, origin.y + dy, origin.z + dz));
        }
        // A removed wire may have linked up or down a step.
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for dy in [-1, 1] {
                queue.push_back(IVec3::new(origin.x + dx, origin.y + dy, origin.z + dz));
            }
        }
    }
    while let Some(p) = queue.pop_front() {
        if nodes.len() >= MAX_NODES || nodes.contains_key(&p) {
            continue;
        }
        if (p.x - origin.x).abs() > MAX_REACH || (p.y - origin.y).abs() > MAX_REACH || (p.z - origin.z).abs() > MAX_REACH {
            continue;
        }
        let id = get(p);
        if !is_circuit(id) {
            continue;
        }
        nodes.insert(p, id);
        // Signals travel through wires and out of sources; outputs only listen.
        if is_wire(id) || matches!(id, block_id::LEVER_OFF | block_id::LEVER_ON | block_id::PLATE_OFF | block_id::PLATE_ON) || p == origin {
            for q in links(p, id, &get) {
                if !nodes.contains_key(&q) {
                    queue.push_back(q);
                }
            }
        } else {
            // A lit booster also lights the boosters it is joined to.
            if let Some(track) = Rail::from_id(id).filter(|r| r.booster) {
                queue.extend(track.ends().into_iter().filter_map(|e| rail::link(&get, p, e))
                    .map(|(q, _)| q).filter(|&q| is_booster(get(q))));
            }
            // Outputs pass the search on to wires touching them, so a lamp between two
            // wires still joins both halves into one update.
            for q in links(p, id, &get) {
                if !nodes.contains_key(&q) && is_wire(get(q)) {
                    queue.push_back(q);
                }
            }
        }
    }

    // 2. Spread the signal from active sources through wire.
    let mut level: HashMap<IVec3, u8> = HashMap::new();
    let mut frontier = VecDeque::new();
    for (&p, &id) in &nodes {
        if is_source_on(id) {
            for q in links(p, id, &get) {
                if nodes.get(&q).is_some_and(|&n| is_wire(n)) && level.get(&q).copied().unwrap_or(0) < MAX_SIGNAL {
                    level.insert(q, MAX_SIGNAL);
                    frontier.push_back(q);
                }
            }
        }
    }
    while let Some(p) = frontier.pop_front() {
        let here = level[&p];
        if here <= 1 {
            continue;
        }
        for q in links(p, nodes[&p], &get) {
            if nodes.get(&q).is_some_and(|&n| is_wire(n)) && level.get(&q).copied().unwrap_or(0) < here - 1 {
                level.insert(q, here - 1);
                frontier.push_back(q);
            }
        }
    }

    // 3. Decide every part's new state.
    let powered_at = |p: IVec3| {
        SIDES.iter().any(|&(dx, dy, dz)| {
            let q = IVec3::new(p.x + dx, p.y + dy, p.z + dz);
            level.get(&q).is_some_and(|&l| l > 0) || is_source_on(get(q))
        })
    };
    let mut lit: HashMap<IVec3, u8> = nodes.iter()
        .filter(|(&p, &id)| is_booster(id) && powered_at(p)).map(|(&p, _)| (p, rail::BOOST_REACH)).collect();
    let mut spread: VecDeque<IVec3> = lit.keys().copied().collect();
    while let Some(p) = spread.pop_front() {
        let (left, Some(track)) = (lit[&p], Rail::from_id(get(p))) else { continue };
        for (q, _) in track.ends().into_iter().filter_map(|e| rail::link(&get, p, e)) {
            if left > 0 && is_booster(get(q)) && !lit.contains_key(&q) {
                lit.insert(q, left - 1);
                spread.push_back(q);
            }
        }
    }
    let mut update = CircuitUpdate::default();
    let mut doors_done: HashSet<IVec3> = HashSet::new();
    let mut positions: Vec<IVec3> = nodes.keys().copied().collect();
    positions.sort_by_key(|p| (p.y, p.z, p.x));
    for p in positions {
        let id = nodes[&p];
        let want = match id {
            block_id::WIRE_OFF | block_id::WIRE_ON => {
                if level.get(&p).is_some_and(|&l| l > 0) { block_id::WIRE_ON } else { block_id::WIRE_OFF }
            }
            block_id::LAMP_OFF | block_id::LAMP_ON => {
                if powered_at(p) { block_id::LAMP_ON } else { block_id::LAMP_OFF }
            }
            block_id::DOOR_CLOSED | block_id::DOOR_OPEN => {
                if doors_done.contains(&p) {
                    continue;
                }
                // Both halves of a tall door move together.
                let mut parts = vec![p];
                for dy in [1, -1] {
                    let q = IVec3::new(p.x, p.y + dy, p.z);
                    if matches!(get(q), block_id::DOOR_CLOSED | block_id::DOOR_OPEN) {
                        parts.push(q);
                    }
                }
                let wired = parts.iter().any(|&q| {
                    SIDES.iter().any(|&(dx, dy, dz)| {
                        let n = get(IVec3::new(q.x + dx, q.y + dy, q.z + dz));
                        is_wire(n) || matches!(n, block_id::LEVER_OFF | block_id::LEVER_ON | block_id::PLATE_OFF | block_id::PLATE_ON)
                    })
                });
                let powered = parts.iter().any(|&q| powered_at(q));
                for &q in &parts {
                    doors_done.insert(q);
                    let cur = get(q);
                    let target = if !wired { cur } else if powered { block_id::DOOR_OPEN } else { block_id::DOOR_CLOSED };
                    if cur != target {
                        update.changes.push((q, target));
                    }
                }
                continue;
            }
            block_id::BLAST_BARREL => {
                if powered_at(p) {
                    update.ignite.push(p);
                }
                continue;
            }
            other if is_booster(other) => {
                Rail::from_id(other).map_or(other, |r| Rail { on: lit.contains_key(&p), ..r }.id())
            }
            other if is_rail(other) => {
                // Only a junction wired to something obeys it; the rest keep the bend they were given.
                let wired = SIDES.iter().any(|&(dx, dy, dz)| {
                    let n = get(IVec3::new(p.x + dx, p.y + dy, p.z + dz));
                    is_wire(n) || matches!(n, block_id::LEVER_OFF | block_id::LEVER_ON | block_id::PLATE_OFF | block_id::PLATE_ON)
                });
                if wired { rail::switch(&get, p, powered_at(p)).unwrap_or(other) } else { other }
            }
            other => other,
        };
        if want != id {
            update.changes.push((p, want));
        }
    }
    update
}
