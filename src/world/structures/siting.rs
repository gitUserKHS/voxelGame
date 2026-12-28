//! Finds level land for villages and grades the ground around their streets and houses.

use super::{grid_candidate, floor_div, GRID_CELL, GRID_STRUCTURE_RADIUS, StructureKind, VillageGrade};
use crate::world::terrain::{Biome, CityRule, TerrainGenerator, TerrainPreset};
use crate::world::types::{IVec3, SEA_LEVEL, SECTION_SIZE_I32};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

/// Furthest a village moves from its cell's spot to find level land.
const MAX_SHIFT: i32 = 24;
/// Mean rise over eight blocks beyond which streets and houses no longer fit.
const MAX_ROUGHNESS: f64 = 2.1;
/// Width of the graded strip around streets and houses.
const SKIRT: i32 = 8;

type SiteKey = (u64, TerrainPreset, CityRule, i32, i32);
static SITES: OnceLock<RwLock<FxHashMap<SiteKey, Option<IVec3>>>> = OnceLock::new();

/// Level spot for the village of the cell whose candidate spot is `(cx, cz)`.
pub(super) fn village_site(gen: &TerrainGenerator, cx: i32, cz: i32) -> Option<IVec3> {
    let cache = SITES.get_or_init(Default::default);
    let key = (gen.seed(), gen.preset(), gen.cities(), cx, cz);
    if let Some(site) = cache.read().get(&key) {
        return *site;
    }
    let site = find_site(gen, cx, cz);
    let mut w = cache.write();
    if w.len() > 4096 {
        w.clear();
    }
    w.insert(key, site);
    site
}

fn find_site(gen: &TerrainGenerator, cx: i32, cz: i32) -> Option<IVec3> {
    const STEP: i32 = 8;
    const SHIFT: i32 = MAX_SHIFT / STEP;
    /// Radius of the judged area in steps.
    const R: i32 = 6;
    const N: i32 = SHIFT + R;
    const W: i32 = 2 * N + 1;
    let (x0, z0) = (floor_div(cx, 4) * 4, floor_div(cz, 4) * 4);
    let heights: Vec<i32> = (-N..=N).flat_map(|j| (-N..=N).map(move |i| (i, j)))
        .map(|(i, j)| gen.surface_height(x0 + i * STEP, z0 + j * STEP))
        .collect();
    let at = |i: i32, j: i32| heights[((j + N) * W + i + N) as usize];
    // Neighbouring cells reserved room for each other's candidate spots.
    let (rx, rz) = (floor_div(cx, GRID_CELL), floor_div(cz, GRID_CELL));
    let neighbors: Vec<(i32, i32, i32)> = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j)))
        .filter(|&p| p != (0, 0))
        .filter_map(|(i, j)| grid_candidate(gen, rx + i, rz + j))
        .map(|(x, z, h)| {
            let other = if (h >> 52) % 4 == 0 { StructureKind::City.max_radius() } else { GRID_STRUCTURE_RADIUS + MAX_SHIFT };
            (x, z, GRID_STRUCTURE_RADIUS + other)
        })
        .collect();
    let mut best: Option<(f64, i32, i32)> = None;
    for j in -SHIFT..=SHIFT {
        for i in -SHIFT..=SHIFT {
            let (x, z) = if (i, j) == (0, 0) { (cx, cz) } else { (x0 + i * STEP, z0 + j * STEP) };
            let apart = |px: i32, pz: i32, x: i32, z: i32| (px - x).abs().max((pz - z).abs());
            if at(i, j) < SEA_LEVEL + 2 || neighbors.iter().any(|&(px, pz, room)| {
                let d = apart(px, pz, x, z);
                d < room && d < apart(px, pz, cx, cz)
            }) {
                continue;
            }
            let (mut rise, mut wet, mut count) = (0, 0, 0);
            for dj in -R..=R {
                for di in -R..=R {
                    if di * di + dj * dj > R * R { continue; }
                    let h = at(i + di, j + dj);
                    count += 1;
                    wet += i32::from(h < SEA_LEVEL);
                    if di < R { rise += (at((i + di + 1).min(N), j + dj).max(SEA_LEVEL) - h.max(SEA_LEVEL)).abs(); }
                    if dj < R { rise += (at(i + di, (j + dj + 1).min(N)).max(SEA_LEVEL) - h.max(SEA_LEVEL)).abs(); }
                }
            }
            // The plaza needs the levellest ground of all.
            let bump = (-1..=1).flat_map(|b| (-1..=1).map(move |a| (a, b)))
                .map(|(a, b)| (at(i + a, j + b) - at(i, j)).abs()).max().unwrap_or(0);
            if bump > 5 { continue; }
            let rough = f64::from(rise) / f64::from(2 * count);
            let wet = f64::from(wet) / f64::from(count);
            if rough > MAX_ROUGHNESS || wet > 0.3 { continue; }
            let score = rough + wet * 3.0 + f64::from(bump) * 0.1 + f64::from(i.abs() + j.abs()) * 0.05;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, x, z));
            }
        }
    }
    let (_, x, z) = best?;
    let biome = gen.biome_at(x, z);
    if matches!(biome, Biome::Ocean | Biome::VolcanicCoast) || gen.pool_near(x, z, GRID_STRUCTURE_RADIUS) {
        return None;
    }
    Some(IVec3::new(x, gen.surface_height(x, z).max(SEA_LEVEL + 2), z))
}

/// Terrain heights around a village averaged over about 16 blocks.
pub(super) struct SmoothGround {
    x0: i32,
    z0: i32,
    h: Vec<f32>,
}

impl SmoothGround {
    const REACH: i32 = 88;
    const STEP: i32 = 4;
    const W: i32 = 2 * Self::REACH / Self::STEP + 1;

    pub(super) fn new(gen: &TerrainGenerator, cx: i32, cz: i32) -> Self {
        // Every column of the area is needed soon, by the plan and by the terrain itself.
        let s = SECTION_SIZE_I32;
        for sz in floor_div(cz - Self::REACH, s)..=floor_div(cz + Self::REACH, s) {
            for sx in floor_div(cx - Self::REACH, s)..=floor_div(cx + Self::REACH, s) {
                gen.column_chunk(sx, sz);
            }
        }
        let (x0, z0) = (floor_div(cx - Self::REACH, 4) * 4, floor_div(cz - Self::REACH, 4) * 4);
        let w = Self::W;
        let mut h: Vec<f32> = (0..w * w)
            .map(|n| gen.surface_height(x0 + n % w * Self::STEP, z0 + n / w * Self::STEP).max(SEA_LEVEL + 1) as f32)
            .collect();
        for (dx, dz) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
            h = (0..w * w).map(|n| {
                let (x, z) = (n % w, n / w);
                (-2..=2).map(|k| h[((z + k * dz).clamp(0, w - 1) * w + (x + k * dx).clamp(0, w - 1)) as usize]).sum::<f32>() / 5.0
            }).collect();
        }
        Self { x0, z0, h }
    }

    pub(super) fn height(&self, x: i32, z: i32) -> i32 {
        let w = Self::W;
        let u = ((x - self.x0) as f32 / Self::STEP as f32).clamp(0.0, (w - 1) as f32 - 0.001);
        let v = ((z - self.z0) as f32 / Self::STEP as f32).clamp(0.0, (w - 1) as f32 - 0.001);
        let (i, j, tx, tz) = (u as i32, v as i32, u.fract(), v.fract());
        let at = |i: i32, j: i32| self.h[(j * w + i) as usize];
        let a = at(i, j) + (at(i + 1, j) - at(i, j)) * tx;
        let b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * tx;
        (a + (b - a) * tz).round() as i32
    }
}

/// Columns to cut or fill: streets and lots reach their own level, and the strip around them
/// runs smoothly back into the untouched land. Water and its shore stay as they are.
pub(super) fn grade_ground(
    gen: &TerrainGenerator,
    streets: &FxHashMap<(i32, i32), i32>,
    lots: &[((i32, i32, i32, i32), i32)],
) -> Vec<VillageGrade> {
    let mut fixed: FxHashMap<(i32, i32), i32> = FxHashMap::default();
    for &((x0, z0, x1, z1), y) in lots {
        fixed.extend((z0..=z1).flat_map(|z| (x0..=x1).map(move |x| ((x, z), y))));
    }
    fixed.extend(streets.iter().map(|(p, y)| (*p, *y)));
    let Some((x0, x1)) = fixed.keys().map(|p| p.0).fold(None, |r: Option<(i32, i32)>, v| Some(r.map_or((v, v), |r| (r.0.min(v), r.1.max(v))))) else {
        return Vec::new();
    };
    let (z0, z1) = fixed.keys().map(|p| p.1).fold((i32::MAX, i32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
    let m = SKIRT + 2;
    let (ox, oz, w, d) = (x0 - m, z0 - m, x1 - x0 + 1 + 2 * m, z1 - z0 + 1 + 2 * m);
    let index = |x: i32, z: i32| ((z - oz) * w + x - ox) as usize;
    let size = (w * d) as usize;

    // Distance to the nearest street or lot.
    let mut dist = vec![i32::MAX; size];
    let mut ring: Vec<(i32, i32)> = fixed.keys().copied().collect();
    for &(x, z) in &ring {
        dist[index(x, z)] = 0;
    }
    let mut cells = Vec::new();
    for n in 1..=SKIRT + 1 {
        let mut next = Vec::new();
        for (x, z) in ring {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let i = index(x + dx, z + dz);
                if dist[i] == i32::MAX {
                    dist[i] = n;
                    next.push((x + dx, z + dz));
                }
            }
        }
        cells.extend(next.iter().copied());
        ring = next;
    }

    let mut natural = vec![0; size];
    let mut wet = vec![false; size];
    let mut height = vec![0.0_f32; size];
    for &(x, z) in fixed.keys().chain(&cells) {
        let i = index(x, z);
        natural[i] = gen.surface_height(x, z);
        wet[i] = gen.generated_column(x, z).water_level > natural[i] || natural[i] < SEA_LEVEL;
        height[i] = fixed.get(&(x, z)).copied().unwrap_or(natural[i]) as f32;
    }
    // Order does not depend on the hash map: these cells come from sorted coordinates.
    let mut soft: Vec<(i32, i32)> = cells.into_iter()
        .filter(|&(x, z)| dist[index(x, z)] <= SKIRT)
        .filter(|&(x, z)| ![(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| wet[index(x + dx, z + dz)]))
        .collect();
    soft.sort_unstable();
    for _ in 0..40 {
        for &(x, z) in &soft {
            let i = index(x, z);
            let pull = 0.02 * (dist[i] * dist[i]) as f32;
            let around = height[index(x - 1, z)] + height[index(x + 1, z)] + height[index(x, z - 1)] + height[index(x, z + 1)];
            height[i] = (around + pull * natural[i] as f32) / (4.0 + pull);
        }
    }

    let mut out: Vec<VillageGrade> = soft.into_iter()
        .chain(fixed.keys().copied().filter(|&(x, z)| !wet[index(x, z)]))
        .filter_map(|(x, z)| {
            let i = index(x, z);
            let (from, to) = (natural[i], height[i].round() as i32);
            (from != to).then(|| VillageGrade { x, z, from, to, top: gen.surface_top(x, z) })
        })
        .collect();
    out.sort_unstable_by_key(|g| (g.z, g.x));
    out
}
