use crate::world::adventure::{apply_landmarks_to_section, LandmarkManifest};
use crate::world::block::{
    block_id, has_valid_ground_support, is_flora, is_fluid, is_lava, is_water,
    is_water_or_waterlogged, needs_support, BlockRegistry,
};
use crate::world::dimension::DimensionId;
use crate::world::storage::RegionStorage;
use crate::world::structures::{
    apply_procedural_grid_structures, apply_structures_to_section,
    procedural_village_centers_near, StructureManifest,
};
use crate::world::terrain::{TerrainGenerator, TerrainPreset};
use crate::world::types::{
    floor_div, pos_mod, BlockId, DVec3, IVec3, Section, SectionCoord, SectionState, SEA_LEVEL,
    SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use parking_lot::{Mutex, RwLock};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaycastMode {
    SolidOnly,
    AnyNonAir,
}

#[derive(Clone, Copy, Debug)]
pub struct RaycastHit {
    pub block_pos: IVec3,
    pub previous_pos: IVec3,
    pub block: BlockId,
    pub distance: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockEdit {
    pub position: IVec3,
    pub expected: BlockId,
    pub replacement: BlockId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockBatchStatus {
    NoOp,
    Applied,
    TooManyChanges,
    TooManySections,
    InvalidCoordinate,
    InvalidBlock,
    DuplicatePosition,
    ExpectedMismatch,
}

#[derive(Clone, Debug)]
pub struct BlockBatchResult {
    pub status: BlockBatchStatus,
    pub changed_blocks: usize,
    pub changed_sections: Vec<SectionCoord>,
}

pub const MAX_BATCH_CHANGES: usize = 4096;
pub const MAX_BATCH_SECTIONS: usize = 64;

pub struct World {
    generator: TerrainGenerator,
    landmarks: Option<LandmarkManifest>,
    structures: Option<Arc<StructureManifest>>,
    storage: Option<Arc<RegionStorage>>,
    sections: RwLock<FxHashMap<SectionCoord, Arc<Section>>>,
    gen_locks: Box<[Mutex<()>; 64]>,
}

impl World {
    pub fn new(
        seed: u64,
        preset: TerrainPreset,
        landmarks: Option<LandmarkManifest>,
        storage: Option<Arc<RegionStorage>>,
    ) -> Self {
        Self::new_with_dimension(
            seed,
            preset,
            DimensionId::Overworld,
            landmarks,
            None,
            storage,
        )
    }

    pub fn new_with_dimension(
        seed: u64,
        preset: TerrainPreset,
        dimension: DimensionId,
        landmarks: Option<LandmarkManifest>,
        structures: Option<Arc<StructureManifest>>,
        storage: Option<Arc<RegionStorage>>,
    ) -> Self {
        Self {
            generator: TerrainGenerator::new_with_dimension(seed, preset, dimension),
            landmarks,
            structures,
            storage,
            sections: RwLock::new(FxHashMap::default()),
            gen_locks: Box::new(std::array::from_fn(|_| Mutex::new(()))),
        }
    }

    pub fn dimension(&self) -> DimensionId {
        self.generator.dimension()
    }

    pub fn structures(&self) -> Option<&Arc<StructureManifest>> {
        self.structures.as_ref()
    }

    pub fn village_centers(&self) -> &[IVec3] {
        self.structures
            .as_ref()
            .map(|s| s.village_centers.as_slice())
            .unwrap_or(&[])
    }

    pub fn nearby_village_centers(&self, pos: DVec3) -> Vec<IVec3> {
        let mut out = self.village_centers().to_vec();
        let center_i = IVec3::new(pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
        for c in procedural_village_centers_near(&self.generator, center_i, 420) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    pub fn seed(&self) -> u64 {
        self.generator.seed()
    }

    pub fn preset(&self) -> TerrainPreset {
        self.generator.preset()
    }

    pub fn generator(&self) -> &TerrainGenerator {
        &self.generator
    }

    pub fn storage(&self) -> Option<&Arc<RegionStorage>> {
        self.storage.as_ref()
    }

    pub fn ensure_section(&self, coord: SectionCoord) -> Arc<Section> {
        {
            let map = self.sections.read();
            if let Some(sec) = map.get(&coord) {
                return Arc::clone(sec);
            }
        }

        // Striped C2ME-style generation lock prevents duplicate worker synthesis on the same coord
        let stripe = ((coord.x as u64).wrapping_mul(73856093)
            ^ (coord.y as u64).wrapping_mul(19349663)
            ^ (coord.z as u64).wrapping_mul(83492791)) as usize
            & 63;
        let _guard = self.gen_locks[stripe].lock();

        {
            let map = self.sections.read();
            if let Some(sec) = map.get(&coord) {
                return Arc::clone(sec);
            }
        }

        let mut loaded = self.storage.as_ref().and_then(|s| s.load_now(coord));
        if loaded.is_none() {
            let mut gen_sec = self.generator.generate_section(coord);
            if let Some(manifest) = &self.landmarks {
                let sec_mut = Arc::make_mut(&mut gen_sec);
                apply_landmarks_to_section(sec_mut, manifest);
            }
            if let Some(st_manifest) = &self.structures {
                let sec_mut = Arc::make_mut(&mut gen_sec);
                apply_structures_to_section(sec_mut, st_manifest);
            }
            {
                let sec_mut = Arc::make_mut(&mut gen_sec);
                apply_procedural_grid_structures(sec_mut, &self.generator);
            }
            loaded = Some(gen_sec);
        }
        let generated = loaded.unwrap();

        let mut map = self.sections.write();
        Arc::clone(map.entry(coord).or_insert(generated))
    }

    /// Synchronously ensures chunks around `(desired_eye.x, desired_eye.z)` exist and guarantees
    /// a safe open-air eye position above actual generated ground (never buried underground!).
    pub fn ensure_safe_spawn_position(
        &self,
        blocks: &BlockRegistry,
        desired_eye: DVec3,
        eye_height: f64,
        prefer_ground: bool,
    ) -> DVec3 {
        let bx = desired_eye.x.floor() as i32;
        let bz = desired_eye.z.floor() as i32;
        let csx = floor_div(bx, SECTION_SIZE_I32);
        let csz = floor_div(bz, SECTION_SIZE_I32);
        for dz in -1..=1 {
            for dx in -1..=1 {
                for sy in -1..=6 {
                    let _ = self.ensure_section(SectionCoord::new(csx + dx, sy, csz + dz));
                }
            }
        }

        let is_clear_space = |b: BlockId| {
            b == block_id::AIR
                || b == block_id::RIFT_PORTAL
                || b == block_id::AETHER_PORTAL
                || is_flora(b)
        };

        let find_column_stand_y = |qx: i32, qz: i32| -> Option<i32> {
            match self.dimension() {
                DimensionId::EmberDepths => {
                    for wy in 36..=122 {
                        let b = self.get_block(qx, wy, qz, false);
                        if blocks.get(b).collidable && b != block_id::MAGMA && !is_lava(b) {
                            let ok = (1..=3).all(|dy| is_clear_space(self.get_block(qx, wy + dy, qz, false)));
                            if ok {
                                return Some(wy);
                            }
                        }
                    }
                    None
                }
                DimensionId::Overworld | DimensionId::AetherIsles => {
                    for wy in (SEA_LEVEL - 4..=WORLD_MAX_Y - 6).rev() {
                        let b = self.get_block(qx, wy, qz, false);
                        let def = blocks.get(b);
                        if def.collidable && !def.is_leaf && !is_water(b) && !is_lava(b) {
                            let ok = (1..=3).all(|dy| is_clear_space(self.get_block(qx, wy + dy, qz, false)));
                            if ok {
                                return Some(wy);
                            }
                        }
                    }
                    None
                }
            }
        };

        let (best_x, stand_y, best_z) = if let Some(sy) = find_column_stand_y(bx, bz) {
            (bx, sy, bz)
        } else {
            let mut found = None;
            'spiral: for r in 1..=6_i32 {
                for dz in -r..=r {
                    for dx in -r..=r {
                        if let Some(sy) = find_column_stand_y(bx + dx, bz + dz) {
                            found = Some((bx + dx, sy, bz + dz));
                            break 'spiral;
                        }
                    }
                }
            }
            found.unwrap_or_else(|| {
                let fallback_y = match self.dimension() {
                    DimensionId::EmberDepths => 52,
                    DimensionId::AetherIsles => 104,
                    DimensionId::Overworld => self.generator.surface_height(bx, bz).max(SEA_LEVEL + 2),
                };
                (bx, fallback_y, bz)
            })
        };

        let out_x = if best_x != bx || best_z != bz {
            best_x as f64 + 0.5
        } else {
            desired_eye.x
        };
        let out_z = if best_x != bx || best_z != bz {
            best_z as f64 + 0.5
        } else {
            desired_eye.z
        };

        let is_span_blocked = |eye: f64| -> bool {
            let feet_y = (eye - eye_height).floor() as i32;
            let head_y = (eye + 0.3).floor() as i32;
            (feet_y..=head_y).any(|y| {
                let b = self.get_block(best_x, y, best_z, false);
                blocks.get(b).collidable || b == block_id::MAGMA || is_lava(b)
            })
        };

        let min_safe_eye = stand_y as f64 + 1.05 + eye_height;
        let mut eye_y = match self.dimension() {
            DimensionId::EmberDepths => {
                // Keep inside the lit cavern (below bedrock ceiling y=122)
                if prefer_ground || desired_eye.y > 118.0 || desired_eye.y < min_safe_eye || is_span_blocked(desired_eye.y) {
                    min_safe_eye
                } else {
                    desired_eye.y
                }
            }
            DimensionId::Overworld | DimensionId::AetherIsles => {
                let base = if prefer_ground {
                    min_safe_eye
                } else {
                    desired_eye.y.max(min_safe_eye)
                };
                if self.dimension() == DimensionId::Overworld {
                    base.max(SEA_LEVEL as f64 + 2.5)
                } else {
                    base
                }
            }
        };

        // Verify the exact eye + head span has zero collidable/magma blocks
        for _ in 0..24 {
            if !is_span_blocked(eye_y) {
                break;
            }
            eye_y += 1.0;
        }

        DVec3::new(out_x, eye_y, out_z)
    }

    pub fn get_section(&self, coord: SectionCoord) -> Option<Arc<Section>> {
        let map = self.sections.read();
        map.get(&coord).map(Arc::clone)
    }

    pub fn revision_of(&self, coord: SectionCoord) -> Option<u64> {
        let map = self.sections.read();
        map.get(&coord).map(|s| s.revision)
    }

    pub fn insert_section(&self, section: Arc<Section>) {
        let mut map = self.sections.write();
        map.insert(section.coord, section);
    }

    pub fn mark_saved(&self, coord: SectionCoord, revision: u64) -> bool {
        let mut map = self.sections.write();
        if let Some(sec) = map.get_mut(&coord) {
            if sec.revision == revision && sec.state == SectionState::Dirty {
                let s = Arc::make_mut(sec);
                s.state = SectionState::CpuReady;
                return true;
            }
        }
        false
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32, generate: bool) -> BlockId {
        if !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&y) {
            return block_id::AIR;
        }
        let coord = SectionCoord::from_world_block(x, y, z);
        let section = {
            let map = self.sections.read();
            map.get(&coord).map(Arc::clone)
        };
        let section = match section {
            Some(s) => s,
            None if generate => self.ensure_section(coord),
            None => return block_id::AIR,
        };
        section.get(
            pos_mod(x, SECTION_SIZE_I32) as usize,
            pos_mod(y, SECTION_SIZE_I32) as usize,
            pos_mod(z, SECTION_SIZE_I32) as usize,
        )
    }

    pub fn set_block(&self, x: i32, y: i32, z: i32, id: BlockId) -> Option<SectionCoord> {
        if !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&y) || (id as usize) >= block_id::BLOCK_COUNT {
            return None;
        }
        let coord = SectionCoord::from_world_block(x, y, z);
        let _ = self.ensure_section(coord);

        let mut map = self.sections.write();
        let sec = map.get_mut(&coord)?;
        let lx = pos_mod(x, SECTION_SIZE_I32) as usize;
        let ly = pos_mod(y, SECTION_SIZE_I32) as usize;
        let lz = pos_mod(z, SECTION_SIZE_I32) as usize;
        if sec.get(lx, ly, lz) == id {
            return None;
        }
        let s = Arc::make_mut(sec);
        s.set(lx, ly, lz, id);
        s.state = SectionState::Dirty;
        s.revision += 1;
        Some(coord)
    }

    pub fn has_valid_support_at(&self, pos: IVec3, id: BlockId) -> bool {
        if !needs_support(id) {
            return true;
        }
        let below = self.get_block(pos.x, pos.y - 1, pos.z, false);
        if has_valid_ground_support(id, below) {
            if id == block_id::CACTUS {
                // Verify bottom of vertical cactus stack sits on sand/dream_sand (so breaking bottom drops upper segments)
                let mut cur_y = pos.y - 1;
                for _ in 0..8 {
                    let b = self.get_block(pos.x, cur_y, pos.z, false);
                    if b == block_id::CACTUS {
                        cur_y -= 1;
                    } else {
                        return b == block_id::SAND || b == block_id::DREAM_SAND;
                    }
                }
            }
            return true;
        }
        // Horizontal cactus arm supported by adjacent trunk cactus block
        if id == block_id::CACTUS {
            for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let adj = IVec3::new(pos.x + dx, pos.y, pos.z + dz);
                if self.get_block(adj.x, adj.y, adj.z, false) == block_id::CACTUS {
                    let trunk_below = self.get_block(adj.x, adj.y - 1, adj.z, false);
                    if has_valid_ground_support(block_id::CACTUS, trunk_below) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Pops unsupported dependent blocks (`is_flora`, `CACTUS`) above or horizontally adjacent to `changed_pos`.
    pub fn cascade_unsupported_around(&self, changed_pos: IVec3) -> Vec<(IVec3, SectionCoord)> {
        let mut queue = std::collections::VecDeque::new();
        let mut visited = FxHashSet::default();
        let mut removed = Vec::new();

        let seed_dirs = [
            IVec3::new(0, 1, 0),
            IVec3::new(1, 0, 0),
            IVec3::new(-1, 0, 0),
            IVec3::new(0, 0, 1),
            IVec3::new(0, 0, -1),
        ];
        for d in seed_dirs {
            let p = IVec3::new(changed_pos.x + d.x, changed_pos.y + d.y, changed_pos.z + d.z);
            if visited.insert(p) {
                queue.push_back(p);
            }
        }

        while let Some(p) = queue.pop_front() {
            if removed.len() >= 256 {
                break;
            }
            let id = self.get_block(p.x, p.y, p.z, false);
            if !needs_support(id) || self.has_valid_support_at(p, id) {
                continue;
            }

            let replacement = if id == block_id::KELP {
                let adj_water = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)]
                    .iter()
                    .any(|&(dx, dy, dz)| {
                        is_water_or_waterlogged(self.get_block(p.x + dx, p.y + dy, p.z + dz, false))
                    });
                if adj_water {
                    block_id::WATER
                } else {
                    block_id::AIR
                }
            } else {
                block_id::AIR
            };

            if let Some(coord) = self.set_block(p.x, p.y, p.z, replacement) {
                removed.push((p, coord));
                let up = IVec3::new(p.x, p.y + 1, p.z);
                if visited.insert(up) {
                    queue.push_back(up);
                }
                if id == block_id::CACTUS {
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let adj = IVec3::new(p.x + dx, p.y, p.z + dz);
                        if visited.insert(adj) {
                            queue.push_back(adj);
                        }
                    }
                }
            }
        }
        removed
    }

    pub fn apply_block_batch(&self, edits: &[BlockEdit]) -> BlockBatchResult {
        if edits.is_empty() {
            return BlockBatchResult {
                status: BlockBatchStatus::NoOp,
                changed_blocks: 0,
                changed_sections: Vec::new(),
            };
        }
        if edits.len() > MAX_BATCH_CHANGES {
            return BlockBatchResult {
                status: BlockBatchStatus::TooManyChanges,
                changed_blocks: 0,
                changed_sections: Vec::new(),
            };
        }

        let mut positions = FxHashSet::default();
        let mut section_coords = FxHashSet::default();
        for e in edits {
            if !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&e.position.y) {
                return BlockBatchResult {
                    status: BlockBatchStatus::InvalidCoordinate,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            }
            if (e.expected as usize) >= block_id::BLOCK_COUNT
                || (e.replacement as usize) >= block_id::BLOCK_COUNT
            {
                return BlockBatchResult {
                    status: BlockBatchStatus::InvalidBlock,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            }
            if !positions.insert(e.position) {
                return BlockBatchResult {
                    status: BlockBatchStatus::DuplicatePosition,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            }
            section_coords.insert(SectionCoord::from_world_block(
                e.position.x,
                e.position.y,
                e.position.z,
            ));
            if section_coords.len() > MAX_BATCH_SECTIONS {
                return BlockBatchResult {
                    status: BlockBatchStatus::TooManySections,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            }
        }

        let _pins: Vec<Arc<Section>> = section_coords
            .iter()
            .map(|&c| self.ensure_section(c))
            .collect();

        let mut map = self.sections.write();
        for e in edits {
            let c = SectionCoord::from_world_block(e.position.x, e.position.y, e.position.z);
            let Some(sec) = map.get(&c) else {
                return BlockBatchResult {
                    status: BlockBatchStatus::ExpectedMismatch,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            };
            let lx = pos_mod(e.position.x, SECTION_SIZE_I32) as usize;
            let ly = pos_mod(e.position.y, SECTION_SIZE_I32) as usize;
            let lz = pos_mod(e.position.z, SECTION_SIZE_I32) as usize;
            if sec.get(lx, ly, lz) != e.expected {
                return BlockBatchResult {
                    status: BlockBatchStatus::ExpectedMismatch,
                    changed_blocks: 0,
                    changed_sections: Vec::new(),
                };
            }
        }

        let mut changed_sections = FxHashSet::default();
        let mut changed_blocks = 0usize;
        for e in edits {
            if e.expected == e.replacement {
                continue;
            }
            let c = SectionCoord::from_world_block(e.position.x, e.position.y, e.position.z);
            let sec = map.get_mut(&c).unwrap();
            let s = Arc::make_mut(sec);
            s.set(
                pos_mod(e.position.x, SECTION_SIZE_I32) as usize,
                pos_mod(e.position.y, SECTION_SIZE_I32) as usize,
                pos_mod(e.position.z, SECTION_SIZE_I32) as usize,
                e.replacement,
            );
            changed_sections.insert(c);
            changed_blocks += 1;
        }

        if changed_sections.is_empty() {
            return BlockBatchResult {
                status: BlockBatchStatus::NoOp,
                changed_blocks: 0,
                changed_sections: Vec::new(),
            };
        }

        let mut list: Vec<SectionCoord> = changed_sections.into_iter().collect();
        list.sort();
        for &c in &list {
            let sec = map.get_mut(&c).unwrap();
            let s = Arc::make_mut(sec);
            s.state = SectionState::Dirty;
            s.revision += 1;
        }

        BlockBatchResult {
            status: BlockBatchStatus::Applied,
            changed_blocks,
            changed_sections: list,
        }
    }

    pub fn raycast(
        &self,
        origin: DVec3,
        dir: DVec3,
        max_distance: f64,
        mode: RaycastMode,
    ) -> Option<RaycastHit> {
        let len = dir.length();
        if len < 1e-9 || max_distance <= 0.0 {
            return None;
        }
        let d = DVec3::new(dir.x / len, dir.y / len, dir.z / len);
        let mut cell = IVec3::new(
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        );
        let mut previous = cell;
        let step = IVec3::new(
            if d.x >= 0.0 { 1 } else { -1 },
            if d.y >= 0.0 { 1 } else { -1 },
            if d.z >= 0.0 { 1 } else { -1 },
        );

        let first_t = |pos: f64, dir_c: f64, cell_pos: i32, s: i32| -> f64 {
            if dir_c.abs() < 1e-12 {
                return f64::INFINITY;
            }
            let boundary = (cell_pos + if s > 0 { 1 } else { 0 }) as f64;
            (boundary - pos) / dir_c
        };

        let mut t_max = DVec3::new(
            first_t(origin.x, d.x, cell.x, step.x),
            first_t(origin.y, d.y, cell.y, step.y),
            first_t(origin.z, d.z, cell.z, step.z),
        );
        let t_delta = DVec3::new(
            if d.x == 0.0 { f64::INFINITY } else { (1.0 / d.x).abs() },
            if d.y == 0.0 { f64::INFINITY } else { (1.0 / d.y).abs() },
            if d.z == 0.0 { f64::INFINITY } else { (1.0 / d.z).abs() },
        );

        let mut distance = 0.0;
        while distance <= max_distance {
            let block = self.get_block(cell.x, cell.y, cell.z, false);
            let hit = block != block_id::AIR
                && (mode == RaycastMode::AnyNonAir || !is_fluid(block));
            if hit {
                return Some(RaycastHit {
                    block_pos: cell,
                    previous_pos: previous,
                    block,
                    distance,
                });
            }
            previous = cell;
            if t_max.x <= t_max.y && t_max.x <= t_max.z {
                distance = t_max.x;
                t_max.x += t_delta.x;
                cell.x += step.x;
            } else if t_max.y <= t_max.z {
                distance = t_max.y;
                t_max.y += t_delta.y;
                cell.y += step.y;
            } else {
                distance = t_max.z;
                t_max.z += t_delta.z;
                cell.z += step.z;
            }
        }
        None
    }

    pub fn dirty_section_snapshots(&self, max_count: usize) -> Vec<Arc<Section>> {
        let map = self.sections.read();
        let mut out = Vec::with_capacity(max_count.min(32));
        for sec in map.values() {
            if out.len() >= max_count {
                break;
            }
            if sec.state == SectionState::Dirty {
                out.push(Arc::clone(sec));
            }
        }
        out
    }

    pub fn all_dirty_snapshots(&self) -> Vec<Arc<Section>> {
        let map = self.sections.read();
        map.values()
            .filter(|s| s.state == SectionState::Dirty)
            .map(Arc::clone)
            .collect()
    }

    pub fn unload_clean_sections_except(
        &self,
        retained: &FxHashSet<SectionCoord>,
        max_count: usize,
    ) -> usize {
        if max_count == 0 {
            return 0;
        }
        let mut map = self.sections.write();
        let mut to_remove = Vec::new();
        for (&coord, sec) in map.iter() {
            if to_remove.len() >= max_count {
                break;
            }
            let clean =
                sec.state == SectionState::CpuReady || sec.state == SectionState::GpuReady;
            if !retained.contains(&coord) && clean && Arc::strong_count(sec) == 1 {
                to_remove.push(coord);
            }
        }
        for c in &to_remove {
            map.remove(c);
        }
        to_remove.len()
    }

    pub fn loaded_section_count(&self) -> usize {
        self.sections.read().len()
    }

    pub fn neighbor_neighborhood(&self, coord: SectionCoord) -> ChunkNeighborhood {
        let mut secs: [Option<Arc<Section>>; 27] = std::array::from_fn(|_| None);
        let map = self.sections.read();
        for dy in -1..=1_i32 {
            for dz in -1..=1_i32 {
                for dx in -1..=1_i32 {
                    let c = SectionCoord::new(coord.x + dx, coord.y + dy, coord.z + dz);
                    let idx = ((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize;
                    secs[idx] = map.get(&c).map(Arc::clone);
                }
            }
        }
        ChunkNeighborhood {
            center: coord,
            sections: secs,
        }
    }

    /// Ensures the immediate 6 face neighbors (+ above) exist if needed for accurate boundary AO/lighting.
    pub fn ensure_neighborhood_for_meshing(&self, coord: SectionCoord) -> ChunkNeighborhood {
        let center = self.ensure_section(coord);
        let mut secs: [Option<Arc<Section>>; 27] = std::array::from_fn(|_| None);
        secs[13] = Some(center);
        for dy in -1..=1_i32 {
            for dz in -1..=1_i32 {
                for dx in -1..=1_i32 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let c = SectionCoord::new(coord.x + dx, coord.y + dy, coord.z + dz);
                    let wy = c.y * SECTION_SIZE_I32;
                    if wy > WORLD_MAX_Y || wy + SECTION_SIZE_I32 - 1 < WORLD_MIN_Y {
                        continue;
                    }
                    let idx = ((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize;
                    secs[idx] = Some(self.ensure_section(c));
                }
            }
        }
        ChunkNeighborhood {
            center: coord,
            sections: secs,
        }
    }
}

pub struct ChunkNeighborhood {
    pub center: SectionCoord,
    /// Indexed as (dy+1)*9 + (dz+1)*3 + (dx+1) for dx,dy,dz in -1..=1
    pub sections: [Option<Arc<Section>>; 27],
}

impl ChunkNeighborhood {
    pub fn center_section(&self) -> Option<&Arc<Section>> {
        self.sections[13].as_ref()
    }

    /// Reads a block in local coordinates relative to center section: `[-32..64)`.
    /// Returns `None` if neighbor section wasn't loaded (treated as Air for boundary faces unless outside world).
    #[inline]
    pub fn get_local(&self, lx: i32, ly: i32, lz: i32) -> BlockId {
        let dx = floor_div(lx, SECTION_SIZE_I32);
        let dy = floor_div(ly, SECTION_SIZE_I32);
        let dz = floor_div(lz, SECTION_SIZE_I32);
        if !(-1..=1).contains(&dx) || !(-1..=1).contains(&dy) || !(-1..=1).contains(&dz) {
            return block_id::AIR;
        }
        let idx = ((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize;
        if let Some(sec) = &self.sections[idx] {
            sec.get(
                pos_mod(lx, SECTION_SIZE_I32) as usize,
                pos_mod(ly, SECTION_SIZE_I32) as usize,
                pos_mod(lz, SECTION_SIZE_I32) as usize,
            )
        } else {
            block_id::AIR
        }
    }

    #[inline]
    pub fn is_neighbor_loaded(&self, dx: i32, dy: i32, dz: i32) -> bool {
        let idx = ((dy + 1) * 9 + (dz + 1) * 3 + (dx + 1)) as usize;
        self.sections[idx].is_some()
    }
}
