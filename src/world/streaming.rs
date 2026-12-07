use crate::world::block::BlockRegistry;
use crate::world::mesher::{build_section_mesh_with_world, SectionMesh};
use crate::world::types::{
    floor_div, Section, SectionCoord, SectionState, SECTION_SIZE_I32, WORLD_MAX_Y, WORLD_MIN_Y,
};
use crate::world::world::World;
use crossbeam_channel::{unbounded, Receiver, Sender};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub struct MeshResult {
    pub coord: SectionCoord,
    pub mesh: SectionMesh,
}

enum WorkerTask {
    BuildMesh {
        coord: SectionCoord,
        min_rev: u64,
    },
    SaveSection(Arc<Section>),
}

pub struct WorldStreamer {
    task_tx: Option<Sender<WorkerTask>>,
    mesh_rx: Receiver<MeshResult>,
    save_rx: Receiver<(SectionCoord, u64, bool)>,
    shutdown: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
    in_flight: FxHashSet<SectionCoord>,
    wanted: FxHashSet<SectionCoord>,
    keep_wanted: FxHashSet<SectionCoord>,
    col_y_cache: FxHashMap<(i32, i32), (i32, i32)>,
    continuous_loaded_radius: f32,
}

impl WorldStreamer {
    pub fn new(world: Arc<World>, blocks: Arc<BlockRegistry>) -> Self {
        let (task_tx, task_rx) = unbounded::<WorkerTask>();
        let (mesh_tx, mesh_rx) = unbounded::<MeshResult>();
        let (save_tx, save_rx) = unbounded::<(SectionCoord, u64, bool)>();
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
                            WorkerTask::BuildMesh { coord, min_rev } => {
                                let nb = w.ensure_neighborhood_for_meshing(coord);
                                let rev = nb.center_section().map(|s| s.revision).unwrap_or(0);
                                if rev >= min_rev {
                                    let mesh = build_section_mesh_with_world(&nb, &b, Some(w.generator()));
                                    let _ = m_tx.send(MeshResult { coord, mesh });
                                }
                            }
                            WorkerTask::SaveSection(sec) => {
                                let ok = if let Some(storage) = w.storage() {
                                    storage.save_now(&sec).is_ok()
                                } else {
                                    true
                                };
                                if ok {
                                    w.mark_saved(sec.coord, sec.revision);
                                }
                                let _ = s_tx.send((sec.coord, sec.revision, ok));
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
            wanted: FxHashSet::default(),
            keep_wanted: FxHashSet::default(),
            col_y_cache: FxHashMap::default(),
            continuous_loaded_radius: 64.0,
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
        let min_sy = (WORLD_MIN_Y / SECTION_SIZE_I32).max(-2);
        let max_sy = (WORLD_MAX_Y / SECTION_SIZE_I32).min(7);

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
        let mut desired: Vec<(f32, SectionCoord, u64)> = Vec::new();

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
                    let (y_lo, y_hi) = *self
                        .col_y_cache
                        .entry((sx, sz))
                        .or_insert_with(|| gen.estimate_column_y_range(sx, sz));
                    let s_lo = floor_div(y_lo, SECTION_SIZE_I32).clamp(min_sy, 0);
                    let s_hi = floor_div(y_hi, SECTION_SIZE_I32).clamp(min_sy, max_sy);
                    // Also keep player's current subterranean band if underground
                    if center.y < s_lo && d2 <= 49 {
                        (center.y.saturating_sub(1).max(min_sy), s_hi)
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

                    let world_rev = world.revision_of(c).unwrap_or(0);
                    let needs_build = match gpu_rev {
                        None => true,
                        Some(gr) => world_rev > gr,
                    };
                    if needs_build && !self.in_flight.contains(&c) {
                        // Load eye-level & underground sections before canopy/sky sections so caves never flicker/X-ray
                        let vert_pen = ((sy - center.y).abs() as f32) * 0.45
                            + if sy > center.y { 0.85 } else { 0.0 };
                        let score = if r <= 2.2 {
                            -20.0 + r + vert_pen * 0.5
                        } else {
                            r_look - dot_fwd * 2.4 + vert_pen
                        };
                        desired.push((score, c, world_rev));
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
            (loaded_rings * SECTION_SIZE_I32 as f32).clamp(56.0, (radius_xz * SECTION_SIZE_I32) as f32);

        let max_queue = (self.workers.len() * 6).clamp(32, 72);
        let slots = max_queue.saturating_sub(self.in_flight.len());
        if slots > 0 && !desired.is_empty() {
            desired.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(tx) = &self.task_tx {
                for (_, coord, min_rev) in desired.into_iter().take(slots) {
                    self.in_flight.insert(coord);
                    let _ = tx.send(WorkerTask::BuildMesh { coord, min_rev });
                }
            }
        }
    }

    pub fn wanted_set(&self) -> &FxHashSet<SectionCoord> {
        &self.wanted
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

    pub fn request_rebuild(&mut self, coord: SectionCoord, min_rev: u64) {
        if let Some(tx) = &self.task_tx {
            if self.in_flight.insert(coord) {
                let _ = tx.send(WorkerTask::BuildMesh { coord, min_rev });
            }
        }
    }

    /// Synchronous immediate mesh build for instant zero-lag block edit response.
    pub fn build_sync(world: &World, blocks: &BlockRegistry, coord: SectionCoord) -> SectionMesh {
        let nb = world.ensure_neighborhood_for_meshing(coord);
        build_section_mesh_with_world(&nb, blocks, Some(world.generator()))
    }

    pub fn poll_meshes(&mut self, max_per_frame: usize) -> Vec<MeshResult> {
        let mut out = Vec::new();
        while out.len() < max_per_frame {
            match self.mesh_rx.try_recv() {
                Ok(res) => {
                    self.in_flight.remove(&res.coord);
                    out.push(res);
                }
                Err(_) => break,
            }
        }
        out
    }

    pub fn enqueue_dirty_saves(&self, world: &World, max_count: usize) -> usize {
        let dirty = world.dirty_section_snapshots(max_count);
        let count = dirty.len();
        if let Some(tx) = &self.task_tx {
            for sec in dirty {
                if sec.state == SectionState::Dirty {
                    let _ = tx.send(WorkerTask::SaveSection(sec));
                }
            }
        }
        count
    }

    pub fn flush_all_dirty_sync(&self, world: &World) -> usize {
        let dirty = world.all_dirty_snapshots();
        let mut saved = 0;
        if let Some(storage) = world.storage() {
            for sec in dirty {
                if storage.save_now(&sec).is_ok() {
                    world.mark_saved(sec.coord, sec.revision);
                    saved += 1;
                }
            }
        }
        saved
    }

    pub fn drain_save_acks(&self) -> Vec<(SectionCoord, u64, bool)> {
        let mut out = Vec::new();
        while let Ok(ack) = self.save_rx.try_recv() {
            out.push(ack);
        }
        out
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
