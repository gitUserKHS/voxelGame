//! The grand landforms: borders, lakes, plants, spawn points and the terrain textures.

use koa_voxel::render::textures::{generate_procedural_textures, TEX_SIZE};
use koa_voxel::world::block::{
    block_id, has_valid_ground_support, is_flora, is_lava, is_water_or_waterlogged, tex_layer,
};
use koa_voxel::world::landform::{locate_landform, Landform};
use koa_voxel::world::structures::locate_nearest_structure;
use koa_voxel::world::terrain::{find_scenic_spawn, Biome, CityRule, TerrainGenerator, TerrainPreset};
use koa_voxel::world::types::{IVec3, SectionCoord, SEA_LEVEL};
use koa_voxel::world::world::World;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::Arc;

fn natural(seed: u64, preset: TerrainPreset) -> TerrainGenerator {
    TerrainGenerator::new(seed, preset).with_cities(CityRule::None)
}

/// Generated blocks by world position, section by section.
struct Blocks<'a> {
    gen: &'a TerrainGenerator,
    sections: FxHashMap<SectionCoord, Arc<koa_voxel::world::types::Section>>,
}

impl<'a> Blocks<'a> {
    fn new(gen: &'a TerrainGenerator) -> Self {
        Self { gen, sections: FxHashMap::default() }
    }

    fn get(&mut self, x: i32, y: i32, z: i32) -> u16 {
        let coord = SectionCoord::from_world_block(x, y, z);
        let gen = self.gen;
        let section = self.sections.entry(coord).or_insert_with(|| gen.generate_section(coord));
        section.get(x.rem_euclid(32) as usize, y.rem_euclid(32) as usize, z.rem_euclid(32) as usize)
    }
}

/// Chunk columns worth checking: one around every kind of landform, and a few ordinary ones.
fn sample_chunks(gen: &TerrainGenerator) -> BTreeSet<(i32, i32)> {
    let mut chunks: BTreeSet<_> = [(0, 0), (-7, 4), (23, -31)].into();
    for kind in Landform::ALL {
        if let Some(p) = locate_landform(gen, IVec3::new(0, 70, 0), kind) {
            chunks.insert((p.x.div_euclid(32), p.z.div_euclid(32)));
        }
    }
    chunks
}

#[test]
fn single_columns_match_whole_chunks() {
    for preset in TerrainPreset::CHOICES {
        let gen = natural(424242, preset);
        let again = natural(424242, preset);
        for (cx, cz) in sample_chunks(&gen) {
            let chunk = gen.column_chunk(cx, cz);
            for pz in (0..34).step_by(3) {
                for px in (0..34).step_by(3) {
                    let (x, z) = (cx * 32 + px - 1, cz * 32 + pz - 1);
                    let (a, b) = (chunk.get(px as usize, pz as usize), again.generated_column(x, z));
                    assert_eq!(
                        (a.surface, a.biome, a.water_level, a.molten),
                        (b.surface, b.biome, b.water_level, b.molten),
                        "{preset:?} at {x},{z}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_landform_can_be_found() {
    let gen = natural(424242, TerrainPreset::Grand);
    for kind in Landform::ALL {
        assert!(locate_landform(&gen, IVec3::new(0, 70, 0), kind).is_some(), "{kind:?}");
    }
    // Names offered by command completion.
    let names = ["peak", "canyon", "lake", "volcano", "towers", "sea_towers", "mesa", "dunes", "icebergs"];
    assert_eq!(names.map(|n| Landform::from_name(n).unwrap()), Landform::ALL);
    assert!(locate_landform(&natural(424242, TerrainPreset::Balanced), IVec3::new(0, 70, 0), Landform::Peak).is_none());
}

#[test]
fn lakes_and_craters_hold_their_liquid() {
    let mut checked = 0;
    for (seed, preset) in [(424242, TerrainPreset::Grand), (7, TerrainPreset::Grand), (99, TerrainPreset::Alps), (5, TerrainPreset::Islands)] {
        let gen = natural(seed, preset);
        for kind in [Landform::Lake, Landform::Volcano] {
            for origin in [IVec3::new(0, 70, 0), IVec3::new(1500, 70, -900)] {
                let Some(p) = locate_landform(&gen, origin, kind) else { continue };
                checked += 1;
                let mut blocks = Blocks::new(&gen);
                let mut liquid = 0;
                for z in p.z - 48..=p.z + 48 {
                    for x in p.x - 48..=p.x + 48 {
                        for y in (p.y - 12).max(SEA_LEVEL + 1)..=p.y {
                            let id = blocks.get(x, y, z);
                            if !is_water_or_waterlogged(id) && !is_lava(id) {
                                continue;
                            }
                            liquid += 1;
                            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                                let n = blocks.get(x + dx, y + dy, z + dz);
                                assert!(n != block_id::AIR && !is_flora(n) || is_water_or_waterlogged(n),
                                    "{preset:?} {seed} {kind:?} at {p:?} leaks at {x},{y},{z} into {n}");
                            }
                        }
                    }
                }
                assert!(liquid > 300, "{kind:?} at {p:?} is dry: {liquid}");
            }
        }
    }
    assert!(checked >= 12, "only {checked} pools");
}

#[test]
fn plants_never_float() {
    for preset in TerrainPreset::CHOICES {
        let gen = natural(424242, preset);
        let mut blocks = Blocks::new(&gen);
        let mut plants = 0;
        for (cx, cz) in sample_chunks(&gen) {
            let chunk = gen.column_chunk(cx, cz);
            for y in chunk.min_surf - 2..=chunk.max_surf + 3 {
                for z in cz * 32..cz * 32 + 32 {
                    for x in cx * 32..cx * 32 + 32 {
                        let id = blocks.get(x, y, z);
                        if is_flora(id) && id != block_id::KELP {
                            plants += 1;
                            let below = blocks.get(x, y - 1, z);
                            assert!(has_valid_ground_support(id, below), "{preset:?}: plant {id} on {below} at {x},{y},{z}");
                        }
                    }
                }
            }
        }
        assert!(plants > 200, "{preset:?} has only {plants} plants");
    }
}

#[test]
fn spawns_are_dry_and_structures_avoid_lakes() {
    for preset in TerrainPreset::CHOICES {
        for seed in [1, 424242, 20_261_229] {
            let gen = natural(seed, preset);
            let p = find_scenic_spawn(seed, preset).position;
            let (x, z) = (p.x.floor() as i32, p.z.floor() as i32);
            let col = gen.generated_column(x, z);
            assert!(col.surface > col.water_level && !col.molten, "{preset:?} {seed}: wet spawn {p:?}");
            assert!(p.y > f64::from(col.surface), "{preset:?} {seed}: buried spawn {p:?}");
            for what in ["village", "keep", "watchtower"] {
                if let Some((label, a)) = locate_nearest_structure(&gen, None, IVec3::new(x, 70, z), what) {
                    assert!(!gen.pool_near(a.x, a.z, 4), "{preset:?} {seed}: {label} in a lake at {a:?}");
                }
            }
        }
    }
}

#[test]
fn grand_land_is_tall_varied_and_crossable() {
    let gen = natural(424242, TerrainPreset::Grand);
    let (mut biomes, mut top, mut gentle, mut land) = (BTreeSet::new(), 0, 0, 0);
    for z in -90..90 {
        for x in -90..90 {
            let c = gen.sample_column(x * 28, z * 28);
            biomes.insert(c.biome as u8);
            top = top.max(c.surface);
            if c.surface > SEA_LEVEL {
                land += 1;
                gentle += i32::from((gen.sample_column(x * 28 + 6, z * 28).surface - c.surface).abs() <= 3);
            }
        }
    }
    assert!(biomes.len() >= 11, "{} biomes", biomes.len());
    assert!(biomes.contains(&(Biome::Badlands as u8)));
    assert!(top > 200, "highest point {top}");
    assert!(gentle * 2 > land, "only {gentle} of {land} land columns are gentle");
}

#[test]
fn worlds_made_before_the_grand_editions_keep_their_shape() {
    // Fingerprints of heights and biomes, taken from the generator those worlds were made with.
    for (preset, expected) in [
        (TerrainPreset::Balanced, 0x8333_1e9d_d9e9_df0f),
        (TerrainPreset::Highlands, 0x6451_da48_0d70_f15f),
        (TerrainPreset::Archipelago, 0x0fc0_a245_4a58_3d8b),
    ] {
        let gen = TerrainGenerator::new(424242, preset);
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for z in -40..40 {
            for x in -40..40 {
                for v in [gen.surface_height(x * 37, z * 37) as u64, gen.biome_at(x * 37, z * 37) as u64] {
                    h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        assert_eq!(h, expected, "{preset:?} changed shape: {h:#018x}");
        assert_eq!(TerrainPreset::from_id(preset.id()), preset);
    }
}

#[test]
fn ground_textures_repeat_without_seams() {
    let tex = generate_procedural_textures();
    let n = TEX_SIZE as usize;
    let texel = |layer: u16, x: usize, y: usize, c: usize| i32::from(tex.albedo_mips[0][(usize::from(layer) * n * n + y * n + x) * 4 + c]);
    for layer in [
        tex_layer::GRASS_TOP, block_id::DIRT, block_id::STONE, block_id::SAND, block_id::SNOW, tex_layer::PALE_ROCK,
        tex_layer::PALE_ROCK_TOP, tex_layer::MOSSY_ROCK, tex_layer::SLATE, tex_layer::FOREST_FLOOR_TOP, tex_layer::RED_SAND,
        tex_layer::GLACIER_ICE, tex_layer::TERRACOTTA_RED_TOP, tex_layer::TERRACOTTA_OCHRE_TOP, tex_layer::TERRACOTTA_CREAM_TOP,
    ] {
        let step = |a: usize, b: usize, down: bool| -> i32 {
            (0..n).flat_map(|k| (0..3).map(move |c| (k, c))).map(|(k, c)| {
                if down { (texel(layer, k, a, c) - texel(layer, k, b, c)).abs() } else { (texel(layer, a, k, c) - texel(layer, b, k, c)).abs() }
            }).sum()
        };
        for down in [false, true] {
            let seam = step(n - 1, 0, down);
            let usual = (0..n - 1).map(|i| step(i, i + 1, down)).max().unwrap();
            assert!(seam <= usual + usual / 4, "layer {layer} shows a seam: {seam} against {usual} inside");
        }
    }
}

#[test]
fn new_ground_blocks_survive_in_a_world() {
    let world = World::new(424242, TerrainPreset::Grand, None, None);
    for (i, id) in (block_id::PALE_ROCK..=block_id::GLACIER_ICE).enumerate() {
        assert!(world.set_block(i as i32, 250, 0, id).is_some());
        assert_eq!(world.get_block(i as i32, 250, 0, true), id);
    }
}

#[test]
fn walk_in_caves_cross_section_boundaries_and_reach_ore() {
    use koa_voxel::world::block::block_id::*;
    use koa_voxel::world::caves::Kind;
    for preset in [TerrainPreset::Grand, TerrainPreset::Alps, TerrainPreset::Islands] {
        let gen = natural(424242, preset);
        let origin = IVec3::new(-40, 70, -40);
        for cave in [gen.locate_cave(origin, Kind::Mine).unwrap(), gen.locate_large_cave(origin).unwrap(),
            gen.locate_cave(origin, Kind::Cave).unwrap()] {
            let kind = cave.kind;
            let mut blocks = Blocks::new(&gen);
            let mut reachable = vec![0_i32];
            let mut ore = 0;
            // Walk downhill, allowing sideways movement on each tread.
            for f in 0..=cave.length() {
                let mut open = Vec::new();
                for s in -11..=11 {
                    let p = cave.at(f, s);
                    let id = |b: &mut Blocks, dy| b.get(p.x, p.y + dy, p.z);
                    let floor = id(&mut blocks, -1);
                    if matches!(floor, COAL_ORE | IRON_ORE | COPPER_ORE | GOLD_ORE) { ore += 1; }
                    if !matches!(floor, AIR | WATER | LAVA)
                        && matches!(id(&mut blocks, 0), AIR | SHAPED)
                        && id(&mut blocks, 1) == AIR && id(&mut blocks, 2) == AIR
                    {
                        open.push(s);
                    }
                }
                reachable.retain(|s| open.contains(s));
                assert!(!reachable.is_empty(), "{preset:?} {cave:?} blocked at {f}");
                for &s in open.iter().chain(open.iter().rev()) {
                    if reachable.contains(&(s-1)) || reachable.contains(&(s+1)) { reachable.push(s); }
                }
            }
            assert!(ore >= 3);
            assert_eq!(gen.locate_cave(cave.mouth, kind), Some(cave));
            if kind == Kind::Mine {
                let at = |b: &mut Blocks, f,s,dy| {
                    let p = cave.at(f,s);
                    b.get(p.x,p.y+dy,p.z)
                };
                assert_eq!(at(&mut blocks, 4, 3, 0), PINE_LOG);
                assert_eq!(at(&mut blocks, 4, 2, 2), AMBER_LANTERN);
                assert!([-27,27].into_iter().any(|s| at(&mut blocks, 55,s,0) == TREASURE_CHEST));
            }
        }
    }
}

#[test]
fn subterranean_sites_are_overworld_only_and_independent_of_load_order() {
    use koa_voxel::world::{caves::Kind, dimension::DimensionId};
    let origin = IVec3::new(-601, 85, 134);
    for dimension in [DimensionId::AetherIsles, DimensionId::EmberDepths] {
        let gen = TerrainGenerator::new_with_dimension(92, TerrainPreset::Grand, dimension);
        assert!(gen.locate_cave(origin, Kind::Mine).is_none());
    }
    let a = natural(92, TerrainPreset::Grand);
    let b = natural(92, TerrainPreset::Grand);
    let site = a.locate_large_cave(origin).unwrap();
    let p = site.at(54,0);
    let c = SectionCoord::from_world_block(p.x,p.y,p.z);
    let before = b.generate_section(c);
    assert_eq!(b.locate_large_cave(origin), Some(site));
    assert_eq!(b.locate_cave(origin, Kind::Cave), a.locate_cave(origin, Kind::Cave));
    assert_eq!(a.generate_section(c).blocks, before.blocks);
    let mut blocks = Blocks::new(&b);
    assert!((-9..=9).any(|s| (46..=62).any(|f| {
        let q = site.at(f,s);
        (0..=7).any(|dy| blocks.get(q.x, q.y+dy, q.z) == block_id::GLOW_CRYSTAL)
    })));
}

#[test]
fn natural_entrances_span_shores_slopes_and_high_ground() {
    use koa_voxel::world::caves::Kind;
    let mut bands = [0; 3];
    let mut biomes = BTreeSet::new();
    for preset in [TerrainPreset::Grand, TerrainPreset::Alps, TerrainPreset::Islands] {
        let gen = natural(424242, preset);
        let mut seen = BTreeSet::new();
        let mut large = 0;
        for x in -10..10 {
            for z in -10..10 {
                let Some(site) = gen.cave_cell(x * 64, z * 64) else {continue};
                if site.kind != Kind::Cave || !seen.insert(site.mouth) {continue;}
                let p = site.mouth;
                if site.length() == 88 {large += 1;}
                let col = gen.generated_column(p.x,p.z);
                assert!(col.water_level < p.y - 1);
                assert_eq!(gen.surface_height(p.x,p.z)+1,p.y);
                bands[if p.y<=78 {0} else if p.y<115 {1} else {2}] += 1;
                biomes.insert(col.biome as u8);
            }
        }
        eprintln!("{preset:?}: {large} large caves, {} total, cumulative height bands {bands:?}",seen.len());
        assert!(seen.len()>large*2 && seen.len()>=20);
    }
    assert!(bands.iter().all(|&n|n>=4));
    assert!(biomes.len() >= 6);
}
