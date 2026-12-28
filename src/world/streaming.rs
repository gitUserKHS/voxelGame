use crate::world::block::BlockRegistry;
use crate::world::mesher::{build_section_mesh_with_world, SectionMesh};
use crate::world::types::{floor_div, SectionCoord, SEA_LEVEL, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::World;
use crossbeam_channel::{unbounded, Receiver, Sender};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct MeshResult {
    pub coord: SectionCoord,
    pub mesh: SectionMesh,
    revisions: [u64; 27],
}

enum WorkerTask {
    BuildMesh(SectionCoord),
    SaveSection(SectionCoord),
}

pub struct WorldStreamer {
    task_tx: Option<Sender<WorkerTask>>,
    mesh_rx: Receiver<MeshResult>,
    save_rx: Receiver<SectionCoord>,
    shutdown: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
    in_flight: FxHashSet<SectionCoord>,
    rebuild_pending: FxHashSet<SectionCoord>,
    saving: FxHashSet<SectionCoord>,
    wanted: FxHashSet<SectionCoord>,
    keep_wanted: FxHashSet<SectionCoord>,
    col_y_cache: FxHashMap<(i32, i32), (i32, i32)>,
    /// Highest world block built or edited per column beyond what generation expects.
    raised: FxHashMap<(i32, i32), i32>,
    continuous_loaded_radius: f32,
    last_prune: Instant,
    /// Inputs of the last full wanted-set scan, used to skip redundant per-frame rescans.
    last_scan: Option<(SectionCoord, i32, usize, usize)>,
    last_scan_at: Instant,
    scan_generation: u64,
}

/// Longest time the wanted set may go without a full rescan while nothing visibly changes.
const IDLE_RESCAN: Duration = Duration::from_millis(150);

impl WorldStreamer {
    pub fn new(world: Arc<World>, blocks: Arc<BlockRegistry>) -> Self {
        let (task_tx, task_rx) = unbounded::<WorkerTask>();
        let (mesh_tx, mesh_rx) = unbounded::<MeshResult>();
        let (save_tx, save_rx) = unbounded::<SectionCoord>();
        let shutdown = Arc::new(AtomicBool::new(false));

        let num_threads = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1).clamp(4, 12))
            .unwrap_or(6);

        let mut workers = Vec::with_capacity(num_threads);
        for i in 0..num_threads {
            let rx = task_rx.clone();
            let m_tx = mesh_tx.clone();
            let s_tx = save_tx.clone();
            let w = Arc::clone(&world);
            let b = Arc::clone(&blocks);
            let sd = Arc::clone(&shutdown);

            let handle = thread::Builder::new()
                .name(format!("koa-worker-{i}"))
                .spawn(move || {
                    while !sd.load(Ordering::Relaxed) {
                        let Ok(task) = rx.recv() else {
                            break;
                        };
                        if sd.load(Ordering::Relaxed) {
                            break;
                        }
                        match task {
                            WorkerTask::BuildMesh(coord) => {
                                let nb = w.ensure_neighborhood_for_meshing(coord);
                                let revisions = std::array::from_fn(|i| {
                                    nb.sections[i].as_ref().map_or(0, |s| s.revision)
                                });
                                let mesh = build_section_mesh_with_world(&nb, &b, Some(w.generator()));
                                let _ = m_tx.send(MeshResult { coord, mesh, revisions });
                            }
                            WorkerTask::SaveSection(coord) => {
                                if let Err(err) = w.save_dirty_section(coord) {
                                    log::error!("Could not save region {coord}: {err}");
                                }
                                let _ = s_tx.send(coord);
                            }
                        }
                    }
                })
                .expect("failed to spawn worker thread");
            workers.push(handle);
        }

        Self {
            task_tx: Some(task_tx),
            mesh_rx,
            save_rx,
            shutdown,
            workers,
            in_flight: FxHashSet::default(),
            rebuild_pending: FxHashSet::default(),
            saving: FxHashSet::default(),
            wanted: FxHashSet::default(),
            keep_wanted: FxHashSet::default(),
            col_y_cache: FxHashMap::default(),
            raised: FxHashMap::default(),
            continuous_loaded_radius: 64.0,
            last_prune: Instant::now(),
            last_scan: None,
            last_scan_at: Instant::now(),
            scan_generation: 0,
        }
    }

    pub fn update_wanted(
        &mut self,
        center: SectionCoord,
        cam_forward_xz: (f32, f32),
        cam_vel_xz: (f32, f32),
        radius_xz: i32,
        uploaded_revs: &FxHashMap<SectionCoord, u64>,
        world: &World,
    ) {
        let min_sy = WORLD_MIN_Y / SECTION_SIZE_I32;
        let max_sy = WORLD_MAX_Y / SECTION_SIZE_I32;
        let radius_xz = radius_xz.max(1);
        let center_sy = center.y.clamp(min_sy, max_sy);

        // The scan touches every section in range (tens of thousands of set inserts and
        // world lock reads). When the player stays in the same section, no rebuild is
        // pending and no mesh came back or was uploaded since the last scan, its result cannot change
        // except for slow background generation, which the idle rescan picks up.
        let scan_key = (center, radius_xz, self.in_flight.len(), uploaded_revs.len());
        if self.last_scan == Some(scan_key)
            && self.last_scan_at.elapsed() < IDLE_RESCAN
            && !self.rebuild_pending.iter().any(|c| self.wanted.contains(c) && !self.in_flight.contains(c))
        {
            return;
        }
        self.scan_generation = self.scan_generation.wrapping_add(1);

        if self.col_y_cache.len() > 4096 {
            self.col_y_cache.clear();
        }

        let fwd_len = (cam_forward_xz.0 * cam_forward_xz.0 + cam_forward_xz.1 * cam_forward_xz.1)
            .sqrt()
            .max(1e-4);
        let fwd_x = cam_forward_xz.0 / fwd_len;
        let fwd_z = cam_forward_xz.1 / fwd_len;

        let look_dx = (cam_vel_xz.0 * 0.12).clamp(-2.0, 2.0);
        let look_dz = (cam_vel_xz.1 * 0.12).clamp(-2.0, 2.0);

        self.wanted.clear();
        self.keep_wanted.clear();

        let keep_r = radius_xz + 1;
        let gen = world.generator();
        let mut ring_counts = vec![(0u32, 0u32); (radius_xz.max(1) + 1) as usize];
        let mut desired: Vec<(f32, SectionCoord)> = Vec::new();
        let max_queue = self.workers.len() * 2;
        let slots = max_queue.saturating_sub(self.in_flight.len());

        for dz in -keep_r..=keep_r {
            for dx in -keep_r..=keep_r {
                let d2 = dx * dx + dz * dz;
                if d2 > keep_r * keep_r + 2 {
                    continue;
                }
                let in_active_radius = d2 <= radius_xz * radius_xz + 2;
                let sx = center.x + dx;
                let sz = center.z + dz;

                let (col_min_sy, col_max_sy) = if d2 <= 36 {
                    (min_sy, max_sy)
                } else {
                    let (y_lo, y_hi) = if let Some(&range) = self.col_y_cache.get(&(sx, sz)) {
                        range
                    } else if let Some(range) = gen.cached_column_y_range(sx, sz) {
                        self.col_y_cache.insert((sx, sz), range);
                        range
                    } else {
                        // Workers generate the column metadata. Use a provisional band until then.
                        (WORLD_MIN_Y, SEA_LEVEL + 36)
                    };
                    let y_hi = self.raised.get(&(sx, sz)).map_or(y_hi, |&y| y.max(y_hi));
                    let s_lo = floor_div(y_lo, SECTION_SIZE_I32).clamp(min_sy, 0);
                    let s_hi = floor_div(y_hi, SECTION_SIZE_I32).clamp(min_sy, max_sy);
                    if d2 <= 49 {
                        (s_lo.min(center_sy - 1).max(min_sy), s_hi.max(center_sy + 1).min(max_sy))
                    } else {
                        (s_lo, s_hi)
                    }
                };

                let r = (d2 as f32).sqrt();
                let ring_idx = (r.ceil() as usize).clamp(0, radius_xz.max(1) as usize);

                // Look-ahead shifted radial distance + forward view cone priority
                let lx = dx as f32 - look_dx;
                let lz = dz as f32 - look_dz;
                let r_look = (lx * lx + lz * lz).sqrt();
                let dot_fwd = if r > 0.5 {
                    (dx as f32 * fwd_x + dz as f32 * fwd_z) / r
                } else {
                    1.0
                };

                for sy in col_min_sy..=col_max_sy {
                    let c = SectionCoord::new(sx, sy, sz);
                    self.keep_wanted.insert(c);

                    if !in_active_radius {
                        continue;
                    }
                    self.wanted.insert(c);

                    let gpu_rev = uploaded_revs.get(&c).copied();
                    ring_counts[ring_idx].0 += 1;
                    if gpu_rev.is_some() {
                        ring_counts[ring_idx].1 += 1;
                    }

                    if slots > 0 && !self.in_flight.contains(&c) && (
                        self.rebuild_pending.contains(&c)
                            || gpu_rev.is_none_or(|gr| world.revision_of(c).is_some_and(|rev| rev > gr))
                    ) {
                        // Load eye-level & underground sections before canopy/sky sections so caves never flicker/X-ray
                        let vert_pen = ((sy - center_sy).abs() as f32) * 0.45
                            + if sy > center_sy { 0.85 } else { 0.0 };
                        let score = if r <= 2.2 {
                            -20.0 + r + vert_pen * 0.5
                        } else {
                            r_look - dot_fwd * 2.4 + vert_pen
                        };
                        desired.push((score, c));
                    }
                }
            }
        }

        // Compute continuous loaded horizon radius cleanly from ring completion ratios
        let mut loaded_rings = 0.0_f32;
        for ring in 1..=radius_xz.max(1) as usize {
            let (total, done) = ring_counts[ring];
            if total == 0 {
                loaded_rings = ring as f32;
                continue;
            }
            let ratio = done as f32 / total as f32;
            if ratio >= 0.90 {
                loaded_rings = ring as f32;
            } else {
                loaded_rings = (ring.saturating_sub(1)) as f32 + ratio;
                break;
            }
        }
        self.continuous_loaded_radius =
            (loaded_rings * SECTION_SIZE_I32 as f32)
                .max(56.0)
                .min((radius_xz * SECTION_SIZE_I32) as f32);

        self.rebuild_pending.retain(|c| self.keep_wanted.contains(c));
        if slots > 0 && !desired.is_empty() {
            let by_priority = |a: &(f32, SectionCoord), b: &(f32, SectionCoord)| {
                a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1))
            };
            if desired.len() > slots {
                desired.select_nth_unstable_by(slots, by_priority);
                desired.truncate(slots);
            }
            desired.sort_unstable_by(by_priority);
            if let Some(tx) = &self.task_tx {
                for (_, coord) in desired {
                    if tx.send(WorkerTask::BuildMesh(coord)).is_ok() {
                        self.in_flight.insert(coord);
                        self.rebuild_pending.remove(&coord);
                    }
                }
            }
        }
        self.last_scan = Some((center, radius_xz, self.in_flight.len(), uploaded_revs.len()));
        self.last_scan_at = Instant::now();
    }

    pub fn wanted_set(&self) -> &FxHashSet<SectionCoord> {
        &self.wanted
    }

    /// Changes whenever `update_wanted` recomputed the wanted and retain sets.
    pub fn scan_generation(&self) -> u64 {
        self.scan_generation
    }

    pub fn retain_set(&self) -> &FxHashSet<SectionCoord> {
        &self.keep_wanted
    }

    pub fn continuous_loaded_radius(&self) -> f32 {
        self.continuous_loaded_radius
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    /// Keeps the columns under a `size`×`size` lot streamed up to world height `top`.
    pub fn raise_columns(&mut self, x: i32, z: i32, size: i32, top: i32) {
        for cx in floor_div(x, SECTION_SIZE_I32)..=floor_div(x + size - 1, SECTION_SIZE_I32) {
            for cz in floor_div(z, SECTION_SIZE_I32)..=floor_div(z + size - 1, SECTION_SIZE_I32) {
                let y = self.raised.entry((cx, cz)).or_insert(top);
                *y = (*y).max(top);
            }
        }
    }

    pub fn request_rebuild(&mut self, coord: SectionCoord) {
        self.rebuild_pending.insert(coord);
    }

    pub fn prune_cpu_sections(&mut self, world: &World) {
        if self.last_prune.elapsed() >= Duration::from_millis(120) {
            world.unload_clean_sections_except(&self.keep_wanted, 256);
            self.last_prune = Instant::now();
        }
    }

    /// Synchronous immediate mesh build for instant zero-lag block edit response.
    pub fn build_sync(world: &World, blocks: &BlockRegistry, coord: SectionCoord) -> SectionMesh {
        let nb = world.ensure_neighborhood_for_meshing(coord);
        build_section_mesh_with_world(&nb, blocks, Some(world.generator()))
    }

    pub fn poll_meshes(&mut self, world: &World, max_per_frame: usize) -> Vec<MeshResult> {
        let mut out = Vec::new();
        while out.len() < max_per_frame {
            match self.mesh_rx.try_recv() {
                Ok(res) => {
                    self.in_flight.remove(&res.coord);
                    if self.keep_wanted.contains(&res.coord) {
                        if world.neighborhood_revisions_match(res.coord, &res.revisions) {
                            out.push(res);
                        } else {
                            self.rebuild_pending.insert(res.coord);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        out
    }

    pub fn enqueue_dirty_saves(&mut self, world: &World, max_count: usize) {
        while let Ok(coord) = self.save_rx.try_recv() {
            self.saving.remove(&coord);
        }
        if let Some(tx) = &self.task_tx {
            let slots = max_count.saturating_sub(self.saving.len());
            for coord in world.dirty_coords(&self.saving, slots) {
                if tx.send(WorkerTask::SaveSection(coord)).is_ok() {
                    self.saving.insert(coord);
                }
            }
        }
    }

    pub fn flush_all_dirty_sync(&self, world: &World) -> bool {
        let mut ok = true;
        for coord in world.dirty_coords(&FxHashSet::default(), usize::MAX) {
            if let Err(err) = world.save_dirty_section(coord) {
                log::error!("Could not save region {coord}: {err}");
                ok = false;
            }
        }
        ok
    }
}

impl Drop for WorldStreamer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        self.task_tx.take();
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}
