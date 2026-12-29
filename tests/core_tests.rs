use koa_voxel::app::settings::{ColorMood, GraphicsPreset, Settings};
use koa_voxel::app::world_catalog::WorldMeta;
use koa_voxel::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks, WorldClock};
use koa_voxel::game::commands::{execute_chat_input, parse_coord, ChatState, CommandContext, GameRules};
use koa_voxel::game::entities::{EntityKind, EntityManager};
use koa_voxel::game::gates::{gateway_destination, Gate, GateResonance, CHARGE_SECONDS};
use koa_voxel::game::drops::DroppedItems;
use koa_voxel::game::homestead::{Homestead, OFFERS};
use koa_voxel::game::items::{self, item, EquipSlot, Inventory, ItemStack, WorldMode, RECIPES};
use koa_voxel::game::player::{
    has_ground_support, move_player_in_world_with_sneak, move_player_with_collisions, player_overlaps_block, CollisionCell, HotbarState, MovementMode,
    PlayerCollisionConfig, PlayerMovementState,
};
use koa_voxel::game::weather::{WeatherController, WeatherPhase};
use koa_voxel::render::icons::{generate_block_icon_images, generate_equipment_icons, icon_index, ICON_SIZE};
use koa_voxel::render::textures::{generate_procedural_textures, CLOUD_3D_SIZE, TEX_SIZE};
use koa_voxel::world::adventure::{apply_landmarks_to_section, LandmarkManifest};
use koa_voxel::world::block::{block_id, is_flora, is_placeable, is_water, tex_layer, BlockRegistry};
use koa_voxel::world::dimension::DimensionId;
use koa_voxel::world::fluids::FluidSimulator;
use koa_voxel::world::mesher::build_section_mesh;
use koa_voxel::world::random_tick::RandomTicker;
use koa_voxel::world::storage::RegionStorage;
use koa_voxel::world::streaming::WorldStreamer;
use koa_voxel::world::structures::{
    generate_village_plan, locate_nearest_structure, procedural_village_centers_near, StructureKind,
    StructureManifest, StructurePlacement,
};
use koa_voxel::world::terrain::{find_dimension_spawn, find_scenic_spawn, Biome, TerrainGenerator, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3, Section, SectionCoord, SEA_LEVEL};
use koa_voxel::world::world::{BlockBatchStatus, BlockEdit, RaycastMode, World};
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn farm_harvest_and_trade_respect_inventory_and_irrigation() {
    let world = World::new(177, TerrainPreset::Balanced, None, None);
    let wet = IVec3::new(0, 250, 0);
    let dry = IVec3::new(12, 250, 0);
    let mut farm = Homestead::default();
    let mut inventory = Inventory::empty();
    inventory.collect(ItemStack::new(item::SEED, 2));
    for p in [wet, dry] {
        world.set_block(p.x, p.y, p.z, block_id::DIRT);
        assert!(Homestead::till(&world, p));
        assert!(farm.plant(&world, p));
        assert!(inventory.spend(item::SEED, 1));
        assert!(!farm.plant(&world, p));
    }
    world.set_block(0, wet.y, 2, block_id::WATER);
    let player = DVec3::new(0.5, 253.0, 0.5);
    for _ in 0..32 { farm.grow(&world, player, 1.0, false); }
    assert_eq!(world.get_block(0, 251, 0, false), block_id::SUNGRAIN_RIPE);
    assert_eq!(world.get_block(12, 251, 0, false), block_id::SUNGRAIN_SEEDLING);
    assert!(farm.harvest(&world, IVec3::new(0, 251, 0)));
    for stack in items::block_drops(block_id::SUNGRAIN_RIPE, items::EMPTY) {
        inventory.collect(stack);
    }
    assert_eq!(inventory.count(item::GRAIN), 3);
    assert!(farm.trade(&mut inventory, OFFERS[0], 3));
    assert!(!farm.trade(&mut inventory, OFFERS[0], 3));
    assert_eq!(inventory.count(item::TOKEN), 2);
    inventory.add(ItemStack::new(item::GRAIN, 10));
    inventory.add(ItemStack::new(item::FLEECE, 4));
    let commission = OFFERS.iter().position(|offer| offer.commission).unwrap();
    assert!(farm.trade(&mut inventory, OFFERS[commission], 3));
    assert!(!farm.trade(&mut inventory, OFFERS[commission], 3));
    let restored: Homestead = toml::from_str(&toml::to_string(&farm).unwrap()).unwrap();
    let stock: Inventory = toml::from_str(&toml::to_string(&inventory).unwrap()).unwrap();
    assert_eq!(stock.count(item::TOKEN), 10);
    assert!(restored.can_trade(&stock, OFFERS[commission], 4));
}

#[test]
fn survival_collects_delayed_drops_and_crafts_into_the_same_inventory() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Stock {
        inventory: Inventory,
        drops: DroppedItems,
    }
    let world = World::new(177, TerrainPreset::Balanced, None, None);
    let blocks = BlockRegistry::new();
    let feet = DVec3::new(0.5, 251.0, 0.5);
    world.set_block(0, 250, 0, block_id::STONE);
    let mut stock = Stock { inventory: Inventory::empty(), drops: DroppedItems::default() };
    let log = items::block_drops(block_id::LOG, items::EMPTY)[0];
    assert!(stock.drops.spawn(
        DimensionId::Overworld, feet + DVec3::new(0.0, 0.4, 0.0), log,
        DVec3::new(0.0, 0.0, 0.0), 0.10,
    ));
    assert_eq!(stock.inventory.count(block_id::LOG), 0);
    let stored = toml::to_string(&stock).unwrap();
    let mut stock: Stock = toml::from_str(&stored).unwrap();
    assert_eq!(stock.drops.step(&world, &blocks, &mut stock.inventory, feet, 0.05), 0);
    assert_eq!(stock.drops.step(&world, &blocks, &mut stock.inventory, feet, 0.05), 1);
    assert_eq!(stock.drops.nearby(DimensionId::Overworld, feet).count(), 0);
    assert_eq!(stock.inventory.selected_item(), block_id::LOG);
    assert!(stock.inventory.exchange(RECIPES[0].inputs, RECIPES[0].result));
    assert_eq!(stock.inventory.count(block_id::LOG), 0);
    assert!(!stock.inventory.exchange(
        &[(block_id::OAK_PLANKS, 3), (block_id::OAK_PLANKS, 2)],
        ItemStack::new(item::PICKAXE, 1),
    ));
    assert_eq!(stock.inventory.count(block_id::OAK_PLANKS), 4);
    let pickaxe = RECIPES.iter().find(|recipe| recipe.result.item == item::PICKAXE).unwrap();
    assert!(stock.inventory.exchange(pickaxe.inputs, pickaxe.result));
    assert_eq!(stock.inventory.selected_item(), item::PICKAXE);
    assert_eq!(items::block_drops(block_id::STONE, items::EMPTY)[0].count, 0);
    assert_eq!(items::block_drops(block_id::STONE, item::PICKAXE)[0], ItemStack::new(block_id::COBBLESTONE, 1));
    assert!(!stock.inventory.can_use(WorldMode::Survival, item::SWORD));
    assert!(stock.inventory.can_use(WorldMode::Creative, item::SWORD));
}

#[test]
fn gate_requires_an_intact_frame_and_uninterrupted_resonance() {
    let world = World::new(177, TerrainPreset::Balanced, None, None);
    let center = IVec3::new(32, 253, 0);
    for y in 251..=256 {
        for x in 30..=34 {
            let id = if (31..=33).contains(&x) && (252..=255).contains(&y) {
                block_id::RIFT_PORTAL
            } else { block_id::OBSIDIAN };
            world.set_block(x, y, 0, id);
        }
    }
    let gate = Gate::from_cell(&world, center).unwrap();
    assert_eq!(Gate::from_cell(&world, IVec3::new(31, 255, 0)), Some(gate));
    let mut resonance = GateResonance::default();
    assert!(!resonance.update(Some(gate), true, CHARGE_SECONDS * 0.8));
    assert!(!resonance.update(Some(gate), false, 0.03));
    assert!(!resonance.update(Some(gate), true, CHARGE_SECONDS * 0.8));
    assert!(resonance.update(Some(gate), true, CHARGE_SECONDS * 0.3));
    assert!(resonance.is_open(gate));
    resonance.update(None, false, 12.1);
    assert!(!resonance.is_open(gate));
    world.set_block(34, 254, 0, block_id::AIR);
    assert!(Gate::from_cell(&world, center).is_none());
    assert_eq!(gateway_destination(DimensionId::EmberDepths, block_id::RIFT_PORTAL), Some(DimensionId::Overworld));
    assert_eq!(gateway_destination(DimensionId::EmberDepths, block_id::AETHER_PORTAL), None);
    assert_eq!(gateway_destination(DimensionId::AetherIsles, block_id::RIFT_PORTAL), None);
}

#[test]
fn fed_sheep_breed_and_living_entities_stop_player_movement() {
    let world = World::new(177, TerrainPreset::Balanced, None, None);
    let blocks = BlockRegistry::new();
    for x in -2..=6 {
        for z in -3..=3 { world.set_block(x, 249, z, block_id::DIRT); }
    }
    let mut animals = EntityManager::new(177);
    let a = animals.summon(EntityKind::MeadowSheep, DVec3::new(0.5, 250.0, 0.5));
    let b = animals.summon(EntityKind::MeadowSheep, DVec3::new(3.5, 250.0, 0.5));
    let p = DVec3::new(-0.8, 251.62, 0.5);
    let (step, _) = animals.constrain_player(p, DVec3::new(1.6, 0.0, 0.0), &PlayerCollisionConfig::default());
    assert!(step.x < 0.8);
    assert!(animals.feed_sheep(a));
    assert!(!animals.feed_sheep(a));
    assert!(animals.feed_sheep(b));
    animals.update_with_spawning(0.05, p, &world, &blocks, false);
    let herd = animals.livestock();
    assert_eq!(herd.len(), 3);
    assert_eq!(herd.iter().filter(|animal| animal.young > 0.0).count(), 1);
    assert!(!animals.collect_fleece(a));
    let mut reloaded = EntityManager::new(177);
    reloaded.restore_livestock(&herd);
    assert_eq!(reloaded.count(), 3);
}

#[test]
fn structure_clearance_removes_the_whole_tree_across_section_borders() {
    let seed = 424242;
    let preset = TerrainPreset::Balanced;
    let gen = TerrainGenerator::new(seed, preset);
    let spawn = find_scenic_spawn(seed, preset).position;
    let start = SectionCoord::from_world_block(spawn.x as i32, spawn.y as i32, spawn.z as i32);
    let mut trunk = None;
    'search: for dz in -3..=3 {
        for dx in -3..=3 {
            for sy in 2..=5 {
                let coord = SectionCoord::new(start.x + dx, sy, start.z + dz);
                let section = gen.generate_section(coord);
                for z in 0..32 {
                    for x in 0..32 {
                        let wx = coord.x * 32 + x as i32;
                        let wz = coord.z * 32 + z as i32;
                        let ground = gen.surface_height(wx, wz);
                        let wy = ground + 4;
                        if wy.div_euclid(32) == sy && matches!(section.get(x, wy.rem_euclid(32) as usize, z),
                            block_id::LOG | block_id::PINE_LOG | block_id::BIRCH_LOG | block_id::CHERRY_LOG
                                | block_id::ACACIA_LOG | block_id::PALM_LOG)
                        {
                            trunk = Some(IVec3::new(wx, ground, wz));
                            break 'search;
                        }
                    }
                }
            }
        }
    }
    let root = trunk.expect("the scenic world contains a generated trunk");
    let center = IVec3::new(root.x - 7, root.y, root.z);
    let manifest = StructureManifest {
        dimension: DimensionId::Overworld,
        placements: vec![StructurePlacement {
            kind: StructureKind::EmberRiftGate, anchor: center,
            radius: StructureKind::EmberRiftGate.max_radius(), seed, rot: 0,
        }],
        village_centers: Vec::new(), village_plans: Vec::new(),
    };
    let world = World::new_with_dimension(seed, preset, DimensionId::Overworld, None, Some(Arc::new(manifest)), None);
    assert_eq!(world.get_block(center.x, center.y + 3, center.z, true), block_id::RIFT_PORTAL);
    for dz in -1..=1 {
        for dx in -1..=1 {
            for dy in 4..=20 {
                let block = world.get_block(root.x + dx, root.y + dy, root.z + dz, true);
                assert!(!matches!(block,
                    block_id::PINE_LEAVES | block_id::BIRCH_LEAVES | block_id::LEAVES
                    | block_id::LOG | block_id::PINE_LOG | block_id::BIRCH_LOG | block_id::CHERRY_LOG),
                    "tree voxel {block} above {root:?} at offset ({dx}, {dy}, {dz})");
            }
        }
    }
}

#[test]
fn test_block_registry_and_placeable() {
    let reg = BlockRegistry::new();
    assert_eq!(reg.all().len(), block_id::BLOCK_COUNT);
    // Saves store these ids: the lists only ever grow at the end.
    assert_eq!(block_id::BLOCK_COUNT, 247);
    assert_eq!(tex_layer::TEXTURE_LAYER_COUNT, 172);
    assert_eq!((block_id::BOOKSHELF, block_id::TORCH, block_id::SHAPED), (134, 146, 162));
    for id in block_id::TALL_GRASS..=block_id::PETAL_CARPET {
        assert!(is_flora(id));
        assert!(is_placeable(id));
    }
    assert!(!is_placeable(block_id::AIR));
    assert!(!is_placeable(block_id::BEDROCK));
    assert!(!is_placeable(block_id::WATER));
    assert!(!is_placeable(block_id::LAVA));
    assert!(is_placeable(block_id::BUCKET_EMPTY));
    assert!(is_placeable(block_id::BUCKET_WATER));
    assert!(is_placeable(block_id::BUCKET_LAVA));
    assert!(is_placeable(block_id::GRASS));
    assert!(is_placeable(block_id::DREAM_SAND));
    assert!(is_placeable(block_id::CHERRY_LEAVES));
    assert!(is_placeable(block_id::TERRACOTTA_RED));
    assert!(is_placeable(block_id::CLEAR_GLASS));
    assert!(is_placeable(block_id::MAGMA));
    assert!(is_placeable(block_id::OBSIDIAN));
    assert!(!is_placeable(block_id::RIFT_PORTAL));
    assert!(!is_placeable(block_id::AETHER_PORTAL));
    assert_eq!(reg.find("amber_lantern"), block_id::AMBER_LANTERN);
    assert_eq!(reg.find("cherry_leaves"), block_id::CHERRY_LEAVES);
    assert_eq!(reg.find("basalt"), block_id::BASALT);
    assert_eq!(reg.find("magma"), block_id::MAGMA);
    assert_eq!(reg.find("obsidian"), block_id::OBSIDIAN);
    assert_eq!(reg.find("rift_portal"), block_id::RIFT_PORTAL);
    assert_eq!(reg.find("aether_portal"), block_id::AETHER_PORTAL);
}

#[test]
fn test_terrain_determinism_and_presets() {
    let g1 = TerrainGenerator::new(424242, TerrainPreset::Balanced);
    let g2 = TerrainGenerator::new(424242, TerrainPreset::Balanced);
    for z in (-64..=64).step_by(16) {
        for x in (-64..=64).step_by(16) {
            assert_eq!(g1.surface_height(x, z), g2.surface_height(x, z));
            assert_eq!(g1.biome_at(x, z), g2.biome_at(x, z));
        }
    }
    let spawn = find_scenic_spawn(424242, TerrainPreset::Balanced);
    assert!(spawn.position.y >= SEA_LEVEL as f64);
}

#[test]
fn test_storage_koav_roundtrip() {
    let tmp = std::env::temp_dir().join("koa_rust_storage_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let storage = RegionStorage::new(tmp.clone(), 98765).unwrap();
    let coord = SectionCoord::new(1, 2, -3);
    let mut sec = Section::new(coord);
    sec.set(3, 4, 5, block_id::AMBER_LANTERN);
    sec.set(31, 31, 31, block_id::GLOW_CRYSTAL);
    storage.save_now(&sec).unwrap();

    let loaded = storage.load_now(coord).expect("section should load");
    assert_eq!(loaded.get(3, 4, 5), block_id::AMBER_LANTERN);
    assert_eq!(loaded.get(31, 31, 31), block_id::GLOW_CRYSTAL);
    assert_eq!(loaded.get(0, 0, 0), block_id::AIR);
    sec.set(3, 4, 5, block_id::PRISM_TILE);
    storage.save_now(&sec).unwrap();
    assert_eq!(storage.load_now(coord).unwrap().get(3, 4, 5), block_id::PRISM_TILE);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn world_metadata_preserves_full_unsigned_seed_range() {
    for seed in [42, i64::MAX as u64, i64::MAX as u64 + 1, u64::MAX] {
        let meta = WorldMeta {
            id: "seed-test".into(),
            name: "Seed test".into(),
            seed,
            preset: TerrainPreset::Balanced,
            mode: WorldMode::Survival,
            cities: koa_voxel::world::terrain::CityRule::None,
            last_played_secs: 0,
        };
        let stored = toml::to_string(&meta).unwrap();
        let restored: WorldMeta = toml::from_str(&stored).unwrap();
        assert_eq!(restored.seed, seed);
        assert_eq!(restored.mode, WorldMode::Survival);
        let legacy = stored.lines().filter(|line| !line.starts_with("mode")).collect::<Vec<_>>().join("\n");
        assert_eq!(toml::from_str::<WorldMeta>(&legacy).unwrap().mode, WorldMode::Creative);
    }
}

#[test]
fn queued_autosave_and_flush_keep_latest_revision() {
    let tmp = std::env::temp_dir().join(format!("koa_save_revisions_{}", std::process::id()));
    let storage = Arc::new(RegionStorage::new(tmp.clone(), 77).unwrap());
    let world = Arc::new(World::new(77, TerrainPreset::Balanced, None, Some(storage.clone())));
    let mut streamer = WorldStreamer::new(world.clone(), Arc::new(BlockRegistry::new()));
    let coord = world.set_block(1, 300, 1, block_id::AMBER_LANTERN).unwrap();
    streamer.enqueue_dirty_saves(&world, 16);
    world.set_block(1, 300, 1, block_id::PRISM_TILE).unwrap();
    assert!(streamer.flush_all_dirty_sync(&world));
    drop(streamer);
    assert!(world.all_dirty_snapshots().is_empty());
    assert_eq!(storage.load_now(coord).unwrap().get(1, 12, 1), block_id::PRISM_TILE);
    std::fs::remove_file(storage.path_for(coord)).unwrap();
    std::fs::remove_dir(tmp).unwrap();
}

#[test]
fn streaming_includes_world_ceiling_and_keeps_neighbor_halo() {
    let world = Arc::new(World::new(12345, TerrainPreset::Balanced, None, None));
    let mut streamer = WorldStreamer::new(world.clone(), Arc::new(BlockRegistry::new()));
    streamer.update_wanted(SectionCoord::new(0, 9, 0), (1.0, 0.0), (0.0, 0.0), 1,
        &FxHashMap::default(), &world);
    assert!(streamer.wanted_set().contains(&SectionCoord::new(0, 9, 0)));
    drop(streamer);
    let center = SectionCoord::new(-4, 8, 3);
    let halo = SectionCoord::new(-5, 9, 4);
    let distant = SectionCoord::new(-6, 8, 3);
    world.ensure_section(halo);
    world.ensure_section(distant);
    world.unload_clean_sections_except(&[center].into_iter().collect(), usize::MAX);
    assert!(world.get_section(halo).is_some());
    assert!(world.get_section(distant).is_none());
    assert!(SectionCoord::mesh_dependents(IVec3::new(0, 65, 0))
        .any(|c| c == SectionCoord::new(-1, 1, -1)));
}

#[test]
fn structure_lookup_matches_aether_ground() {
    let gen = TerrainGenerator::new_with_dimension(
        424242, TerrainPreset::Balanced, DimensionId::AetherIsles,
    );
    let (_, anchor) = locate_nearest_structure(&gen, None, IVec3::new(0, 100, 0), "pavilion").unwrap();
    let blocks = BlockRegistry::new();
    for (dx, dz) in [(0, 0), (-7, -7), (-7, 7), (7, -7), (7, 7)] {
        let (x, z) = (anchor.x + dx, anchor.z + dz);
        let y = gen.surface_height(x, z);
        assert!((anchor.y - y).abs() <= 5);
        let section = gen.generate_section(SectionCoord::from_world_block(x, y, z));
        assert!(blocks.get(section.get(x.rem_euclid(32) as usize, y.rem_euclid(32) as usize,
            z.rem_euclid(32) as usize)).collidable);
    }
}

#[test]
fn village_roads_have_walkable_connections_to_plaza() {
    let manifest = StructureManifest::generate(
        424242, TerrainPreset::Balanced, DimensionId::Overworld, (0, 0),
    );
    let plan = &manifest.village_plans[0];
    let mut levels: FxHashMap<_, _> = plan.roads.iter().map(|r| ((r.x, r.z), r.y)).collect();
    let mut reachable = vec![(plan.center.x, plan.center.z, plan.center.y)];
    for z in plan.center.z - 5..=plan.center.z + 5 {
        for x in plan.center.x - 5..=plan.center.x + 5 {
            reachable.push((x, z, plan.center.y));
        }
    }
    while let Some((x, z, y)) = reachable.pop() {
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let next = (x + dx, z + dz);
            if levels.get(&next).is_some_and(|h| (h - y).abs() <= 1) {
                reachable.push((next.0, next.1, levels.remove(&next).unwrap()));
            }
        }
    }
    assert!(levels.is_empty(), "disconnected road tiles: {levels:?}");
    for gate in manifest.placements.iter().filter(|st| {
        matches!(st.kind, StructureKind::EmberRiftGate | StructureKind::AetherSkyGate)
    }) {
        assert!(gate.anchor.x + gate.radius < plan.min_x || gate.anchor.x - gate.radius > plan.max_x);
    }
}

#[test]
fn test_world_batch_and_raycast() {
    let world = World::new(12345, TerrainPreset::Balanced, None, None);
    let c = SectionCoord::new(0, 2, 0);
    let _ = world.ensure_section(c);
    let edits = [
        BlockEdit {
            position: IVec3::new(5, 80, 5),
            expected: world.get_block(5, 80, 5, false),
            replacement: block_id::SUN_TILE,
        },
        BlockEdit {
            position: IVec3::new(6, 80, 5),
            expected: world.get_block(6, 80, 5, false),
            replacement: block_id::AMBER_LANTERN,
        },
    ];
    let res = world.apply_block_batch(&edits);
    assert_eq!(res.status, BlockBatchStatus::Applied);
    assert_eq!(res.changed_blocks, 2);

    let hit = world
        .raycast(
            DVec3::new(5.5, 85.0, 5.5),
            DVec3::new(0.0, -1.0, 0.0),
            10.0,
            RaycastMode::AnyNonAir,
        )
        .expect("should hit placed block");
    assert_eq!(hit.block, block_id::SUN_TILE);
    assert_eq!(hit.block_pos, IVec3::new(5, 80, 5));
}

#[test]
fn test_greedy_mesher_ao_and_lighting() {
    let blocks = BlockRegistry::new();
    let world = World::new(424242, TerrainPreset::Balanced, None, None);
    let c = SectionCoord::new(0, 2, 0);
    let _ = world.set_block(10, 70, 10, block_id::STONE);
    let _ = world.set_block(11, 70, 10, block_id::AMBER_LANTERN);
    let nb = world.ensure_neighborhood_for_meshing(c);
    let mesh = build_section_mesh(&nb, &blocks);
    assert!(!mesh.opaque.indices.is_empty());
}

#[test]
fn test_player_collision_swept_aabb() {
    let cfg = PlayerCollisionConfig::default();
    let res = move_player_with_collisions(
        DVec3::new(0.5, 11.62, 0.5),
        DVec3::new(0.0, -5.0, 0.0),
        |_x, y, _z| {
            if y < 10 {
                CollisionCell::Solid
            } else {
                CollisionCell::Empty
            }
        },
        &cfg,
    );
    assert!(res.hit_y);
    assert!((res.eye_position.y - (10.0 + cfg.eye_height + cfg.skin_width)).abs() < 0.02);
    assert!(player_overlaps_block(res.eye_position, IVec3::new(0, 10, 0), &cfg));
    assert!(!player_overlaps_block(res.eye_position, IVec3::new(0, 9, 0), &cfg));
}

#[test]
fn test_movement_double_tap_and_hotbar() {
    let mut mv = PlayerMovementState::default();
    mv.update_forward_tap(0.05, true, true);
    assert!(!mv.fast_forward);
    mv.update_forward_tap(0.05, false, false);
    mv.update_forward_tap(0.05, true, true);
    assert!(mv.fast_forward);

    let mut hb = HotbarState::default();
    hb.select(8);
    hb.scroll(1);
    assert_eq!(hb.selected, 0);
}

#[test]
fn test_world_clock_sun_and_weather() {
    let mut clk = WorldClock::default();
    clk.set_ticks(6000.0);
    let noon_sun = world_sun_direction_from_ticks(clk.ticks());
    assert!(noon_sun.y > 0.9);
    assert!(world_daylight_from_ticks(6000.0) > 0.99);
    assert!(world_daylight_from_ticks(18000.0) < 0.05);

    let mut w = WeatherController::new(77);
    w.set_phase(WeatherPhase::GentleRain);
    w.update(30.0, false);
    assert!(w.sample().wetness > 0.5);
}

#[test]
fn test_landmarks_and_settings_roundtrip() {
    let manifest = LandmarkManifest::generate(42, TerrainPreset::Balanced, IVec3::new(0, 70, 0));
    assert_eq!(manifest.landmarks.len(), 12);
    let mut sec = Section::new(SectionCoord::new(0, 2, 0));
    apply_landmarks_to_section(&mut sec, &manifest);

    let tmp = std::env::temp_dir().join("koa_rust_settings_test.toml");
    let mut s = Settings::default();
    s.apply_preset(GraphicsPreset::CinematicUltra);
    s.color_mood = ColorMood::WarmCinematic;
    s.save(&tmp).unwrap();
    let loaded = Settings::load(&tmp);
    assert_eq!(loaded.preset, GraphicsPreset::CinematicUltra);
    assert_eq!(loaded.color_mood, ColorMood::WarmCinematic);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn test_procedural_textures_dimensions() {
    let pt = generate_procedural_textures();
    let expected = (TEX_SIZE * TEX_SIZE * tex_layer::TEXTURE_LAYER_COUNT * 4) as usize;
    assert_eq!(pt.albedo_mips[0].len(), expected);
    assert_eq!(pt.normal_mips[0].len(), expected);
    assert_eq!(pt.orm_mips[0].len(), expected);
    assert_eq!(
        pt.cloud_noise_3d.len(),
        (CLOUD_3D_SIZE * CLOUD_3D_SIZE * CLOUD_3D_SIZE * 4) as usize
    );
}

#[test]
fn test_earth_biomes_diversity_and_slope_stratigraphy() {
    let gen = TerrainGenerator::new(424242, TerrainPreset::Balanced);
    let mut seen = BTreeSet::new();
    let mut snowy_peak_coord = None;
    for gz in (-2400..=2400).step_by(80) {
        for gx in (-2400..=2400).step_by(80) {
            let col = gen.sample_column(gx, gz);
            seen.insert(col.biome as u8);
            if col.biome == Biome::SnowyPeaks && snowy_peak_coord.is_none() {
                snowy_peak_coord = Some((gx, col.surface, gz));
            }
        }
    }
    assert!(
        seen.len() >= 8,
        "expected >= 8 distinct Earth biomes across region, got {}",
        seen.len()
    );

    if let Some((px, py, pz)) = snowy_peak_coord {
        let mut found_alpine_top = false;
        let world = World::new(424242, TerrainPreset::Balanced, None, None);
        for wy in (py - 18)..=(py + 20) {
            let b = world.get_block(px, wy, pz, true);
            assert_ne!(
                b,
                block_id::DIRT,
                "snowy peak column should not have exposed dirt at y={wy}"
            );
            if b == block_id::SNOW
                || b == block_id::STONE
                || b == block_id::PALE_ROCK
                || b == block_id::GRANITE
            {
                found_alpine_top = true;
            }
        }
        assert!(found_alpine_top, "snowy peak should generate solid rock/snow");
    }
}

#[test]
fn test_streaming_frustum_priority_and_continuous_horizon() {
    let blocks = Arc::new(BlockRegistry::new());
    let world = Arc::new(World::new(424242, TerrainPreset::Balanced, None, None));
    let mut streamer = WorldStreamer::new(Arc::clone(&world), blocks);
    let mut uploaded = FxHashMap::default();
    let center = SectionCoord::new(0, 2, 0);

    streamer.update_wanted(center, (1.0, 0.0), (0.0, 0.0), 6, &uploaded, &world);
    assert!(!streamer.wanted_set().is_empty());
    assert!(streamer.retain_set().len() >= streamer.wanted_set().len());
    assert!(streamer.in_flight_count() <= 72);

    // Mark everything wanted as uploaded and verify horizon reaches radius * 32m
    for &c in streamer.wanted_set() {
        uploaded.insert(c, 1);
    }
    streamer.update_wanted(center, (1.0, 0.0), (0.0, 0.0), 6, &uploaded, &world);
    assert!((streamer.continuous_loaded_radius() - 192.0).abs() < 1.0);
}

#[test]
fn test_storage_new_earth_blocks_roundtrip() {
    let tmp = std::env::temp_dir().join("koa_rust_earth_storage_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let storage = RegionStorage::new(tmp.clone(), 13579).unwrap();
    let coord = SectionCoord::new(-1, 3, 2);
    let mut sec = Section::new(coord);
    sec.set(1, 2, 3, block_id::CHERRY_LEAVES);
    sec.set(4, 5, 6, block_id::TERRACOTTA_RED);
    sec.set(7, 8, 9, block_id::BASALT);
    sec.set(10, 11, 12, block_id::CLEAR_GLASS);
    storage.save_now(&sec).unwrap();

    let loaded = storage.load_now(coord).expect("section should load");
    assert_eq!(loaded.get(1, 2, 3), block_id::CHERRY_LEAVES);
    assert_eq!(loaded.get(4, 5, 6), block_id::TERRACOTTA_RED);
    assert_eq!(loaded.get(7, 8, 9), block_id::BASALT);
    assert_eq!(loaded.get(10, 11, 12), block_id::CLEAR_GLASS);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_safe_spawn_never_underground() {
    let blocks = BlockRegistry::new();
    let cfg = PlayerCollisionConfig::default();

    for dim in [DimensionId::Overworld, DimensionId::EmberDepths, DimensionId::AetherIsles] {
        let spawn = find_dimension_spawn(424242, TerrainPreset::Balanced, dim);
        let manifest = StructureManifest::generate(
            424242,
            TerrainPreset::Balanced,
            dim,
            (spawn.position.x.floor() as i32, spawn.position.z.floor() as i32),
        );
        let world = World::new_with_dimension(
            424242,
            TerrainPreset::Balanced,
            dim,
            None,
            Some(Arc::new(manifest)),
            None,
        );
        let buried = DVec3::new(spawn.position.x, 12.0, spawn.position.z);
        let safe = world.ensure_safe_spawn_position(&blocks, buried, cfg.eye_height, false);
        let bx = safe.x.floor() as i32;
        let bz = safe.z.floor() as i32;
        let feet_y = (safe.y - cfg.eye_height).floor() as i32;
        let head_y = (safe.y + 0.25).floor() as i32;
        for y in feet_y..=head_y {
            let b = world.get_block(bx, y, bz, false);
            assert!(
                !blocks.get(b).collidable && b != block_id::MAGMA,
                "dimension {:?} safe spawn blocked at y={y} with block {b}",
                dim
            );
        }
    }
}

#[test]
fn test_dimensions_and_structures_generation() {
    let ov_manifest = StructureManifest::generate(424242, TerrainPreset::Balanced, DimensionId::Overworld, (0, 0));
    assert!(!ov_manifest.village_centers.is_empty(), "starter village must exist");
    assert!(ov_manifest.placements.iter().any(|p| p.kind == StructureKind::EmberRiftGate));
    assert!(ov_manifest.placements.iter().any(|p| p.kind == StructureKind::AetherSkyGate));

    let ember_world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::EmberDepths, None, None, None);
    let mut ember_lava_or_basalt = 0;
    for y in 24..=96 {
        let b = ember_world.get_block(16, y, 16, true);
        if b == block_id::MAGMA || b == block_id::BASALT || b == block_id::OBSIDIAN {
            ember_lava_or_basalt += 1;
        }
    }
    assert!(ember_lava_or_basalt > 0, "Ember Depths must generate volcanic strata");

    let aether_gen = TerrainGenerator::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::AetherIsles);
    let aether_spawn = find_dimension_spawn(424242, TerrainPreset::Balanced, DimensionId::AetherIsles);
    let aether_world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::AetherIsles, None, None, None);
    let sx = aether_spawn.position.x.floor() as i32;
    let sz = aether_spawn.position.z.floor() as i32;
    let mut aether_solid = 0;
    for sy in 2..=5 {
        let sec = aether_world.ensure_section(SectionCoord::new(sx.div_euclid(32), sy, sz.div_euclid(32)));
        let non_air = (0..32)
            .flat_map(|y| (0..32).map(move |x| (x, y)))
            .filter(|&(x, y)| sec.get(x, y, sz.rem_euclid(32) as usize) != block_id::AIR)
            .count();
        aether_solid += non_air;
    }
    assert!(aether_solid > 0 && aether_gen.dimension() == DimensionId::AetherIsles);
}

#[test]
fn test_entities_simulation_and_mesh() {
    let blocks = BlockRegistry::new();
    let spawn = find_dimension_spawn(424242, TerrainPreset::Balanced, DimensionId::Overworld);
    let manifest = StructureManifest::generate(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        (spawn.position.x.floor() as i32, spawn.position.z.floor() as i32),
    );
    let world = World::new_with_dimension(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        None,
        Some(Arc::new(manifest)),
        None,
    );
    let safe_pos = world.ensure_safe_spawn_position(&blocks, spawn.position, 1.62, false);
    let mut mgr = EntityManager::new(424242);
    mgr.ensure_initial_population(safe_pos, &world, &blocks);
    assert!(mgr.count() > 0);
    for _ in 0..10 {
        mgr.update(0.05, safe_pos, &world, &blocks);
    }
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    mgr.build_mesh(&mut verts, &mut indices);
    assert!(!verts.is_empty());
    assert!(!indices.is_empty());
}

#[test]
fn test_isometric_block_icons_generation() {
    let reg = BlockRegistry::new();
    let tex = generate_procedural_textures();
    let icons = generate_block_icon_images(&reg, &tex);
    assert_eq!(icons.len(), block_id::BLOCK_COUNT);
    assert_eq!(icons[block_id::GRASS as usize].size, [ICON_SIZE, ICON_SIZE]);
    assert!(icons[block_id::GRASS as usize]
        .pixels
        .iter()
        .any(|p| p.a() > 200));
    assert!(icons[block_id::AMBER_LANTERN as usize]
        .pixels
        .iter()
        .any(|p| p.a() > 200));
    assert!(icons[block_id::BUCKET_WATER as usize]
        .pixels
        .iter()
        .any(|p| p.a() > 200));
    let equipment: Vec<_> = generate_equipment_icons(&reg).collect();
    assert_eq!(equipment.len(), items::EQUIPMENT_AND_RESOURCES.len());
    for (index, def) in items::EQUIPMENT_AND_RESOURCES.iter().enumerate() {
        assert_eq!(def.id, item::SEED + index as u16, "{} breaks append-only item ids", def.name);
    }
    for id in [item::HOE, item::SWORD, item::SEED, item::GRAIN, item::COAL, item::IRON_INGOT,
        item::DIAMOND_PICKAXE, item::IRON_SWORD, item::COOKED_MEAT, item::DUSK_SHARD, item::RECALL_CHARM]
    {
        let index = icon_index(id).unwrap() - block_id::BLOCK_COUNT;
        assert!(equipment[index].pixels.iter().any(|p| p.a() > 200));
    }
}

#[test]
fn test_fluid_flow_infinite_water_and_lava_reactions() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);
    let mut sim = FluidSimulator::new();

    // Build an isolated walled stone test basin at y=180 with two chambers separated at x=4
    for z in 0..=8 {
        for x in 0..=8 {
            let _ = world.set_block(x, 180, z, block_id::STONE);
            for y in 181..=184 {
                let is_wall = y == 181 && (x == 0 || x == 8 || z == 0 || z == 8 || x == 4);
                let _ = world.set_block(
                    x,
                    y,
                    z,
                    if is_wall { block_id::STONE } else { block_id::AIR },
                );
            }
        }
    }

    // 1. Flowing water spreads horizontally & downward and turns adjacent LAVA source into OBSIDIAN
    let _ = world.set_block(1, 181, 1, block_id::WATER);
    let _ = world.set_block(3, 181, 1, block_id::LAVA);
    sim.notify_neighbors(IVec3::new(1, 181, 1), &world);
    for _ in 0..10 {
        let _ = sim.step(0.25, &world, &blocks);
    }
    assert!(is_water(world.get_block(2, 181, 1, false)));
    assert_eq!(world.get_block(3, 181, 1, false), block_id::OBSIDIAN);

    // 2. Infinite 2x2 water source promotion
    for &(x, z) in &[(5, 5), (6, 5), (5, 6)] {
        let _ = world.set_block(x, 181, z, block_id::WATER);
        sim.notify_neighbors(IVec3::new(x, 181, z), &world);
    }
    for _ in 0..4 {
        let _ = sim.step(0.25, &world, &blocks);
    }
    assert_eq!(world.get_block(6, 181, 6, false), block_id::WATER);

    // 3. Draining when source is scooped with empty bucket
    let _ = world.set_block(1, 181, 1, block_id::AIR);
    sim.notify_neighbors(IVec3::new(1, 181, 1), &world);
    for _ in 0..16 {
        let _ = sim.step(0.25, &world, &blocks);
    }
    assert_eq!(world.get_block(2, 181, 1, false), block_id::AIR);
}

#[test]
fn test_minecraft_controls_double_tap_space_and_autoland() {
    let mut mv = PlayerMovementState::default();
    assert_eq!(mv.mode, MovementMode::Walking);

    // Double-tap Space enables Creative flight
    assert!(!mv.update_space_tap(0.05, true, true));
    assert!(!mv.update_space_tap(0.05, false, false));
    assert!(mv.update_space_tap(0.05, true, true));
    assert_eq!(mv.mode, MovementMode::Flying);

    // Descending onto ground auto-lands back to Walking
    mv.resolve_vertical_collision(true, -0.5);
    assert_eq!(mv.mode, MovementMode::Walking);
    assert!(mv.grounded);
}

#[test]
fn test_grand_village_and_infinite_structures() {
    let ov_manifest = StructureManifest::generate_with_yaw(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        (0, 0),
        0.45,
    );
    assert!(ov_manifest.placements.iter().any(|p| p.kind == StructureKind::VillageBelltower));
    assert!(ov_manifest.placements.iter().any(|p| p.kind == StructureKind::VillageWindmill));
    assert!(ov_manifest.placements.iter().any(|p| p.kind == StructureKind::StoneKeep));

    let gen = TerrainGenerator::new(424242, TerrainPreset::Balanced);
    let far_villages = procedural_village_centers_near(&gen, IVec3::new(1500, 70, 1500), 1200);
    assert!(
        !far_villages.is_empty(),
        "infinite grid should continue generating villages beyond starter region"
    );
}

#[test]
fn test_no_cave_xray_streaming_coverage() {
    let blocks = Arc::new(BlockRegistry::new());
    let world = Arc::new(World::new_with_dimension(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        None,
        None,
        None,
    ));
    let mut streamer = WorldStreamer::new(Arc::clone(&world), blocks);
    let uploaded = FxHashMap::default();
    let center = SectionCoord::new(0, 1, 0);
    streamer.update_wanted(center, (1.0, 0.0), (0.0, 0.0), 10, &uploaded, &world);

    // Every near-field column within d2 <= 36 must include bottom subterranean sections (-2..=1)
    for dz in -3..=3 {
        for dx in -3..=3 {
            assert!(streamer.wanted_set().contains(&SectionCoord::new(dx, -2, dz)));
            assert!(streamer.wanted_set().contains(&SectionCoord::new(dx, -1, dz)));
            assert!(streamer.wanted_set().contains(&SectionCoord::new(dx, 0, dz)));
        }
    }
}

#[test]
fn test_real_flora_breakable_no_revive_and_support_cascade() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);

    // 1. Breaking tall grass removes real block; raycast hits it and placing grass back does NOT revive phantom flora
    let _ = world.set_block(8, 170, 8, block_id::GRASS);
    let _ = world.set_block(8, 171, 8, block_id::TALL_GRASS);
    let hit = world
        .raycast(DVec3::new(8.5, 175.0, 8.5), DVec3::new(0.0, -1.0, 0.0), 10.0, RaycastMode::SolidOnly)
        .expect("SolidOnly raycast should hit real TALL_GRASS");
    assert_eq!(hit.block, block_id::TALL_GRASS);
    assert_eq!(hit.block_pos, IVec3::new(8, 171, 8));

    // Break supporting GRASS -> cascade removes TALL_GRASS above
    let _ = world.set_block(8, 170, 8, block_id::AIR);
    let cascaded = world.cascade_unsupported_around(IVec3::new(8, 170, 8));
    assert!(cascaded.iter().any(|(p, _)| *p == IVec3::new(8, 171, 8)));
    assert_eq!(world.get_block(8, 171, 8, false), block_id::AIR);

    // Re-place GRASS -> TALL_GRASS stays AIR (zero phantom revival), mesh renders cleanly
    let _ = world.set_block(8, 170, 8, block_id::GRASS);
    assert_eq!(world.get_block(8, 171, 8, false), block_id::AIR);
    let nb = world.ensure_neighborhood_for_meshing(SectionCoord::new(0, 5, 0));
    let _ = build_section_mesh(&nb, &blocks);

    // 2. Lily pad atop Water cascades when water disappears; stacked Cactus cascades upward
    let _ = world.set_block(12, 170, 12, block_id::WATER);
    let _ = world.set_block(12, 171, 12, block_id::LILY_PAD);
    let _ = world.set_block(12, 170, 12, block_id::AIR);
    let _ = world.cascade_unsupported_around(IVec3::new(12, 170, 12));
    assert_eq!(world.get_block(12, 171, 12, false), block_id::AIR);

    let _ = world.set_block(15, 170, 15, block_id::SAND);
    let _ = world.set_block(15, 171, 15, block_id::CACTUS);
    let _ = world.set_block(15, 172, 15, block_id::CACTUS);
    let _ = world.set_block(15, 170, 15, block_id::AIR);
    let _ = world.cascade_unsupported_around(IVec3::new(15, 170, 15));
    assert_eq!(world.get_block(15, 171, 15, false), block_id::AIR);
    assert_eq!(world.get_block(15, 172, 15, false), block_id::AIR);
}

#[test]
fn test_entity_raycast_combat_knockback_and_death() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);
    let _ = world.set_block(10, 180, 10, block_id::GRASS);
    let mut mgr = EntityManager::new(123);
    let eid = mgr.summon(EntityKind::MeadowSheep, DVec3::new(10.5, 181.0, 10.5));

    let hit = mgr
        .raycast_entity(DVec3::new(6.0, 181.6, 10.5), DVec3::new(1.0, 0.0, 0.0), 8.0)
        .expect("should hit sheep hitbox");
    assert_eq!(hit.id, eid);

    let r1 = mgr
        .damage_entity(eid, 4.0, DVec3::new(1.0, 0.0, 0.0))
        .expect("damage applies");
    assert!(r1.applied && !r1.killed);
    assert_eq!(r1.remaining_hp, 4.0);
    assert!(mgr.entities[0].hurt_timer > 0.2);
    assert!(mgr.entities[0].vel.x > 1.0 && mgr.entities[0].vel.y > 1.0);

    // Clear hurt i-frame before second fatal strike
    mgr.entities[0].hurt_timer = 0.0;
    let r2 = mgr
        .damage_entity(eid, 4.0, DVec3::new(1.0, 0.0, 0.0))
        .expect("fatal strike");
    assert!(r2.applied && r2.killed);

    // Advance simulation until death animation finishes cleanly (~0.65s)
    for _ in 0..16 {
        mgr.update_with_spawning(0.05, DVec3::new(10.5, 181.0, 10.5), &world, &blocks, false);
    }
    assert!(mgr.entities.iter().all(|e| e.id != eid), "defeated entity should despawn");
}

#[test]
fn test_organic_procedural_village_variety_and_no_overlap() {
    let gen1 = TerrainGenerator::new(424242, TerrainPreset::Balanced);
    let gen2 = TerrainGenerator::new(99999, TerrainPreset::Balanced);
    let m1 = StructureManifest::generate(424242, TerrainPreset::Balanced, DimensionId::Overworld, (0, 0));
    let m2 = StructureManifest::generate(99999, TerrainPreset::Balanced, DimensionId::Overworld, (0, 0));
    let c1 = m1.village_centers[0];
    let c2 = m2.village_centers[0];
    let p1 = generate_village_plan(&gen1, c1.x, c1.z, 11111, true);
    let p2 = generate_village_plan(&gen2, c2.x, c2.z, 99999, true);

    assert!(p1.roads.len() > 20, "village should have branching road tiles, got {}", p1.roads.len());
    assert!(p1.buildings.len() >= 5, "village should generate varied buildings, got {}", p1.buildings.len());
    assert_ne!(p1.buildings.len() + p1.roads.len(), p2.buildings.len() + p2.roads.len());

    // Verify no non-center buildings overlap each other
    for i in 0..p1.buildings.len() {
        for j in (i + 1)..p1.buildings.len() {
            let a = &p1.buildings[i];
            let b = &p1.buildings[j];
            let dx = (a.anchor.x - b.anchor.x).abs();
            let dz = (a.anchor.z - b.anchor.z).abs();
            assert!(
                dx >= 2 || dz >= 2,
                "buildings {i} and {j} must not collide at same anchor"
            );
        }
    }
}

#[test]
fn test_chat_commands_and_gamerules() {
    assert!(parse_coord("NaN", 0.0).is_err());
    assert!(parse_coord("~inf", 0.0).is_err());
    assert!(parse_coord("2147483647", 0.0).is_err());
    assert_eq!(parse_coord("~-32.5", 4.0).unwrap(), -28.5);
    let blocks = BlockRegistry::new();
    let spawn = find_dimension_spawn(424242, TerrainPreset::Balanced, DimensionId::Overworld);
    let manifest = StructureManifest::generate(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        (spawn.position.x.floor() as i32, spawn.position.z.floor() as i32),
    );
    let world = Arc::new(World::new_with_dimension(
        424242,
        TerrainPreset::Balanced,
        DimensionId::Overworld,
        None,
        Some(Arc::new(manifest)),
        None,
    ));

    let mut chat = ChatState::default();
    let mut pos = DVec3::new(10.0, 175.0, 10.0);
    let mut yaw = 0.0;
    let mut pitch = 0.0;
    let mut mv = PlayerMovementState::default();
    let mut hb = HotbarState::default();
    let mut clk = WorldClock::default();
    let mut w = WeatherController::new(424242);
    let mut ents = EntityManager::new(424242);
    let mut fl = FluidSimulator::new();
    let mut gr = GameRules::default();
    let mut custom_sp = None;
    let mut world_mode = WorldMode::Creative;

    macro_rules! run_cmd {
        ($line:expr) => {{
            let mut ctx = CommandContext {
                player_pos: &mut pos,
                yaw: &mut yaw,
                pitch: &mut pitch,
                movement: &mut mv,
                mode: world_mode,
                hotbar: &mut hb,
                clock: &mut clk,
                weather: &mut w,
                world: &world,
                entities: &mut ents,
                fluids: &mut fl,
                gamerules: &mut gr,
                dimension: DimensionId::Overworld,
                custom_spawn: &mut custom_sp,
                blocks: &blocks,
                eye_height: 1.62,
            };
            execute_chat_input(&mut chat, $line, &mut ctx)
        }};
    }

    run_cmd!("/time set midnight");
    assert!((clk.ticks() - 18000.0).abs() < 1.0);

    run_cmd!("/weather rain");
    assert_eq!(w.state().phase, WeatherPhase::GentleRain);

    run_cmd!("/tp ~5 ~10 ~-2");
    assert!((pos.x - 15.0).abs() < 0.01 && (pos.y - 185.0).abs() < 0.01 && (pos.z - 8.0).abs() < 0.01);

    run_cmd!("/give amber_lantern");
    assert_eq!(hb.selected_block(), block_id::AMBER_LANTERN);

    let out = run_cmd!("/fill 1 170 1 2 170 2 stone");
    assert!(!out.touched_coords.is_empty());
    assert_eq!(world.get_block(1, 170, 1, false), block_id::STONE);
    assert_eq!(world.get_block(2, 170, 2, false), block_id::STONE);

    yaw = 0.0;
    run_cmd!("/setblock 1 171 1 bedroll");
    assert_eq!(world.bed_anchor(IVec3::new(1, 171, 1)), Some(IVec3::new(2, 171, 1)));
    run_cmd!("/fill 2 171 1 2 171 1 air");
    assert_eq!(world.get_block(1, 171, 1, false), block_id::AIR);
    run_cmd!("/fill 1 171 1 3 171 1 bedroll");
    assert_eq!(world.bed_anchor(IVec3::new(1, 171, 1)), Some(IVec3::new(2, 171, 1)));
    assert_eq!(world.get_block(3, 171, 1, false), block_id::AIR);
    run_cmd!("/summon sheep 10 175 10");
    assert_eq!(ents.count(), 1);
    run_cmd!("/kill sheep");
    assert_eq!(ents.count(), 0);

    run_cmd!("/gamerule randomTickSpeed 25");
    assert_eq!(gr.random_tick_speed, 25);

    run_cmd!("/locate 동굴");
    assert!(chat.messages.back().unwrap().text.contains("동굴 입구"));
    run_cmd!("/tp 광산");
    assert!(chat.messages.back().unwrap().text.contains("폐광 입구"));
    let p = IVec3::new(pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
    let mine = world.generator().locate_cave(p, koa_voxel::world::caves::Kind::Mine).unwrap();
    assert_eq!((p.x, p.z), (mine.mouth.x, mine.mouth.z));
    assert_eq!(yaw, mine.yaw());
    assert!(pitch < 0.0);
    run_cmd!("/locate structure village");
    assert!(chat.messages.back().unwrap().text.contains("Village"));
    run_cmd!("/locate city");
    assert!(chat.messages.back().unwrap().text.contains("City"), "bare /locate city works");
    run_cmd!("/locate structure 도시");
    assert!(chat.messages.back().unwrap().text.contains("City"));
    run_cmd!("/tp city");
    assert!(chat.messages.back().unwrap().text.contains("도시 입구"));
    let arrival = pos;
    assert!(pos.y > 64.0 && (yaw + std::f64::consts::FRAC_PI_2).abs() < 0.001);

    world_mode = WorldMode::Survival;
    run_cmd!("/locate mine");
    assert!(chat.messages.back().unwrap().text.contains("폐광 입구"));
    run_cmd!("/tp cave");
    assert_eq!(pos, arrival);
    run_cmd!("/tp city");
    assert_eq!(pos, arrival);
    run_cmd!("/gm creative");
    assert!(chat.messages.back().unwrap().text.contains("서바이벌"));
    run_cmd!("/fly");
    assert_eq!(mv.mode, MovementMode::Walking);
    run_cmd!("/give stone_sword");
    assert_eq!(hb.selected_item(), block_id::AMBER_LANTERN);
    run_cmd!("/time set noon");
    assert!((clk.ticks() - 18000.0).abs() < 1.0);
}

#[test]
fn test_random_tick_grass_spread_decay_and_ice_melt() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);
    let mut fluids = FluidSimulator::new();
    let mut ticker = RandomTicker::new();
    let mut touched = rustc_hash::FxHashSet::default();

    // 1. Clear open test pad at y=185 (all AIR above)
    for z in 1..=6 {
        for x in 1..=6 {
            for y in 185..=194 {
                let _ = world.set_block(x, y, z, block_id::AIR);
            }
        }
    }
    let _ = world.set_block(3, 185, 3, block_id::GRASS);
    for &(x, z) in &[(2, 3), (4, 3), (3, 2), (3, 4)] {
        let _ = world.set_block(x, 185, z, block_id::DIRT);
    }
    // Buried/covered dirt must NOT turn to grass
    let _ = world.set_block(2, 185, 2, block_id::DIRT);
    let _ = world.set_block(2, 186, 2, block_id::STONE);

    for _ in 0..24 {
        ticker.tick_single_block(IVec3::new(3, 185, 3), &world, &blocks, &mut fluids, &mut touched);
    }
    let any_spread = [(2, 3), (4, 3), (3, 2), (3, 4)]
        .iter()
        .any(|&(x, z)| world.get_block(x, 185, z, false) == block_id::GRASS);
    assert!(any_spread, "grass should spread onto adjacent lit dirt");
    assert_eq!(world.get_block(2, 185, 2, false), block_id::DIRT);

    // 2. Covered grass decays back to dirt
    let _ = world.set_block(3, 186, 3, block_id::STONE);
    ticker.tick_single_block(IVec3::new(3, 185, 3), &world, &blocks, &mut fluids, &mut touched);
    assert_eq!(world.get_block(3, 185, 3, false), block_id::DIRT);

    // 3. Ice melts near Amber Lantern
    let _ = world.set_block(5, 185, 5, block_id::ICE);
    let _ = world.set_block(5, 186, 5, block_id::AMBER_LANTERN);
    ticker.tick_single_block(IVec3::new(5, 185, 5), &world, &blocks, &mut fluids, &mut touched);
    assert_eq!(world.get_block(5, 185, 5, false), block_id::WATER);
}


#[test]
fn pickaxe_tiers_gate_ore_drops_and_speed_up_mining() {
    let blocks = BlockRegistry::new();
    // Coal and diamond ores drop their gems; metal ores drop the ore block for smelting.
    assert_eq!(items::block_drops(block_id::COAL_ORE, item::PICKAXE)[0], ItemStack::new(item::COAL, 1));
    assert_eq!(items::block_drops(block_id::IRON_ORE, item::PICKAXE)[0].count, 0);
    assert_eq!(items::block_drops(block_id::IRON_ORE, item::STONE_PICKAXE)[0], ItemStack::new(block_id::IRON_ORE, 1));
    assert_eq!(items::block_drops(block_id::DIAMOND_ORE, item::STONE_PICKAXE)[0].count, 0);
    assert_eq!(items::block_drops(block_id::DIAMOND_ORE, item::IRON_PICKAXE)[0], ItemStack::new(item::DIAMOND, 1));
    assert_eq!(items::block_drops(block_id::OBSIDIAN, item::IRON_PICKAXE)[0].count, 0);
    assert_eq!(items::block_drops(block_id::OBSIDIAN, item::DIAMOND_PICKAXE)[0].count, 1);
    // Stronger pickaxes mine strictly faster; the bare hand is much slower.
    let times: Vec<f32> = [items::EMPTY, item::PICKAXE, item::STONE_PICKAXE, item::IRON_PICKAXE, item::DIAMOND_PICKAXE]
        .iter().map(|&tool| items::mining_seconds(block_id::STONE, tool, &blocks)).collect();
    assert!(times.windows(2).all(|pair| pair[0] > pair[1]), "{times:?}");
    assert!(items::mining_seconds(block_id::DEEPSLATE, item::PICKAXE, &blocks)
        > items::mining_seconds(block_id::STONE, item::PICKAXE, &blocks));
    assert!(items::attack_damage(item::DIAMOND_SWORD) > items::attack_damage(item::IRON_SWORD));
    assert!(items::attack_damage(item::IRON_SWORD) > items::attack_damage(item::SWORD));
    assert!(items::is_sword(item::DIAMOND_SWORD) && !items::is_sword(item::AXE));
}

#[test]
fn recipes_need_their_station_and_every_result_is_a_valid_item() {
    use koa_voxel::game::items::{find_nearby_stations, NearbyStations, Station};
    let blocks = BlockRegistry::new();
    for recipe in RECIPES {
        assert!(items::valid_item(recipe.result.item), "invalid recipe result {}", recipe.result.item);
        assert!(recipe.inputs.iter().all(|&(id, count)| items::valid_item(id) && count > 0));
        assert!(items::definition(recipe.result.item, &blocks).is_some());
    }
    // The first workbench can be made by hand from planks.
    let bench = RECIPES.iter().find(|r| r.result.item == block_id::WORKBENCH).unwrap();
    assert_eq!(bench.station, Station::Hand);
    let ingot = RECIPES.iter().find(|r| r.result.item == item::IRON_INGOT).unwrap();
    assert_eq!(ingot.station, Station::Kiln);
    let none = NearbyStations::default();
    assert!(none.has(Station::Hand) && !none.has(Station::Workbench) && !none.has(Station::Kiln));

    let world = World::new(91, TerrainPreset::Balanced, None, None);
    world.set_block(3, 250, -2, block_id::KILN);
    let found = find_nearby_stations(|x, y, z| world.get_block(x, y, z, false), [0, 250, 0]);
    assert!(found.kiln && !found.workbench);
    world.set_block(9, 250, 0, block_id::WORKBENCH);
    let found = find_nearby_stations(|x, y, z| world.get_block(x, y, z, false), [0, 250, 0]);
    assert!(!found.workbench, "a workbench nine blocks away is out of reach");
    // Station blocks are placeable and save through the region format.
    for id in [block_id::WORKBENCH, block_id::KILN, block_id::BEDROLL, block_id::WOOL] {
        assert!(block_id_is_placeable(id));
        assert!(blocks.get(id).collidable);
    }
    assert!(blocks.get(block_id::KILN).light_level > 0);
}

fn block_id_is_placeable(id: u16) -> bool {
    koa_voxel::world::block::is_placeable(id)
}

#[test]
fn food_values_and_hunger_survive_save_round_trip() {
    use koa_voxel::game::homestead::MAX_HUNGER;
    assert!(items::food_value(item::COOKED_MEAT).unwrap().0 > items::food_value(item::RAW_MEAT).unwrap().0);
    assert!(items::food_value(item::RATION).is_some());
    assert!(items::food_value(item::GRAIN).is_none());
    let mut farm = Homestead::default();
    assert_eq!(farm.hunger, MAX_HUNGER);
    farm.hunger = 7.5;
    farm.bed = Some([4, 70, -9]);
    let restored: Homestead = toml::from_str(&toml::to_string(&farm).unwrap()).unwrap();
    assert_eq!(restored.hunger, 7.5);
    assert_eq!(restored.bed, Some([4, 70, -9]));
    // Saves written before hunger existed load with a full stomach.
    let legacy: Homestead = toml::from_str("health = 12.0\ncommissions = 0\ndawns = 3\n").unwrap();
    assert_eq!(legacy.hunger, MAX_HUNGER);
    assert_eq!(legacy.bed, None);
    let mut broken = Homestead::default();
    broken.hunger = f32::NAN;
    broken.sanitize();
    assert_eq!(broken.hunger, MAX_HUNGER);
}

#[test]
fn dusk_wraith_hunts_at_night_and_burns_in_daylight() {
    let blocks = BlockRegistry::new();
    let world = World::new(424242, TerrainPreset::Balanced, None, None);
    for x in -12..=12 {
        for z in -12..=12 {
            world.set_block(x, 249, z, block_id::STONE);
        }
    }
    let player = DVec3::new(0.5, 251.62, 0.5);
    let mut mgr = EntityManager::new(7);
    mgr.daylight = 0.0;
    let id = mgr.summon(EntityKind::DuskWraith, DVec3::new(6.5, 250.0, 0.5));
    let start = mgr.entities.iter().find(|e| e.id == id).unwrap().pos;
    for _ in 0..60 {
        mgr.update_with_spawning(0.05, player, &world, &blocks, false);
    }
    let after = mgr.entities.iter().find(|e| e.id == id).unwrap().pos;
    assert!((after - player).length() < (start - player).length() - 1.0, "wraith should approach the player");
    assert!(mgr.hostiles_near(player, 10.0) >= 1);

    // Sunlight on the open surface (above the generator's surface height) burns it away.
    mgr.daylight = 1.0;
    for _ in 0..200 {
        mgr.update_with_spawning(0.05, player, &world, &blocks, false);
    }
    assert!(mgr.entities.iter().all(|e| e.id != id || e.hp <= 0.0), "wraith should burn in daylight");
}

#[test]
fn camera_views_cycle_and_third_person_camera_stops_at_walls() {
    use koa_voxel::game::player::{third_person_camera, CameraView, THIRD_PERSON_DISTANCE};
    let mut view = CameraView::FirstPerson;
    for _ in 0..3 {
        view = view.next();
    }
    assert_eq!(view, CameraView::FirstPerson);
    let eye = DVec3::new(0.0, 80.0, 0.0);
    let (pos, yaw, pitch) = third_person_camera(CameraView::FirstPerson, eye, 0.3, 0.1, |_, _, _| Some(0.0));
    assert_eq!((pos, yaw, pitch), (eye, 0.3, 0.1));
    // Behind the player with nothing in the way: full distance, opposite the view direction.
    let (back, _, _) = third_person_camera(CameraView::ThirdPersonBack, eye, 0.0, 0.0, |_, _, _| None);
    assert!((back.x + THIRD_PERSON_DISTANCE).abs() < 1e-9);
    // A wall 1.5 blocks back pulls the camera in front of it.
    let (blocked, _, _) = third_person_camera(CameraView::ThirdPersonBack, eye, 0.0, 0.0, |_, _, _| Some(1.5));
    assert!((eye - blocked).length() < 1.5);
    // The front view looks back at the player.
    let (front, front_yaw, front_pitch) = third_person_camera(CameraView::ThirdPersonFront, eye, 0.0, 0.4, |_, _, _| None);
    assert!(front.x > 0.0);
    assert!((front_yaw - std::f64::consts::PI).abs() < 1e-9 && (front_pitch + 0.4).abs() < 1e-9);
}

#[test]
fn treasure_loot_is_deterministic_and_valid() {
    use koa_voxel::game::quests::treasure_loot;
    for dim in [DimensionId::Overworld, DimensionId::EmberDepths, DimensionId::AetherIsles] {
        for x in 0..20 {
            let loot = treasure_loot(99, [x * 37, 64, -x * 11], dim);
            assert_eq!(loot, treasure_loot(99, [x * 37, 64, -x * 11], dim));
            assert_eq!(loot.len(), 4);
            for stack in &loot {
                assert!(items::valid_item(stack.item) && stack.count > 0, "{stack:?}");
            }
            let mut ids: Vec<_> = loot[..3].iter().map(|s| s.item).collect();
            ids.dedup();
            assert_eq!(ids.len(), 3);
        }
    }
    assert_ne!(treasure_loot(1, [0, 64, 0], DimensionId::Overworld), treasure_loot(1, [900, 64, 0], DimensionId::Overworld));
}

#[test]
fn challenges_unlock_once_and_survive_old_journals() {
    use koa_voxel::game::quests::{Challenge, ChallengeBook};
    use koa_voxel::world::adventure::JournalState;
    let mut book = ChallengeBook::default();
    assert!(book.unlock(Challenge::TreasureHunter));
    assert!(!book.unlock(Challenge::TreasureHunter));
    assert!(book.has(Challenge::TreasureHunter) && !book.has(Challenge::FirstLog));
    assert_eq!(book.count(), 1);
    let bits: BTreeSet<u64> = Challenge::ALL.iter().map(|c| c.bit()).collect();
    assert_eq!(bits.len(), Challenge::ALL.len());
    let mut journal = JournalState::default();
    journal.challenges = book;
    journal.treasures_opened = 3;
    let restored: JournalState = toml::from_str(&toml::to_string(&journal).unwrap()).unwrap();
    assert_eq!(restored.challenges, book);
    assert_eq!(restored.treasures_opened, 3);
    let mut legacy = toml::to_string(&JournalState::default()).unwrap();
    legacy = legacy.lines().filter(|l| !l.starts_with("challenges") && !l.starts_with("treasures") && !l.starts_with("fish"))
        .collect::<Vec<_>>().join("\n");
    let old: JournalState = toml::from_str(&legacy).unwrap();
    assert_eq!(old.challenges.count(), 0);
}

#[test]
fn armor_equips_from_the_bag_and_reduces_damage() {
    let mut bag = Inventory::empty();
    bag.collect(ItemStack::new(item::IRON_ARMOR, 1));
    bag.collect(ItemStack::new(item::DIAMOND_ARMOR, 1));
    assert!(bag.equip(WorldMode::Survival, item::IRON_ARMOR));
    assert_eq!(bag.count(item::IRON_ARMOR), 0);
    assert!((bag.protection() - 0.40).abs() < 1e-6);
    // Swapping returns the old piece to the bag.
    assert!(bag.equip(WorldMode::Survival, item::DIAMOND_ARMOR));
    assert_eq!(bag.count(item::IRON_ARMOR), 1);
    assert_eq!(bag.worn(EquipSlot::Chest), item::DIAMOND_ARMOR);
    assert!(!bag.equip(WorldMode::Survival, item::SWORD));
    // Death drops include worn armor.
    let dropped = bag.clone().take_contents();
    assert!(dropped.iter().any(|s| s.item == item::DIAMOND_ARMOR));
    assert!(bag.unequip(WorldMode::Survival, EquipSlot::Chest));
    assert_eq!(bag.count(item::DIAMOND_ARMOR), 1);
    assert_eq!(bag.protection(), 0.0);
}

#[test]
fn wings_glide_only_when_worn_and_every_piece_survives_a_save() {
    // Neither owning wings nor playing in creative is enough.
    let mut bag = Inventory::default();
    assert!(!bag.can_glide());
    bag.collect(ItemStack::new(item::GLIDER, 1));
    assert!(!bag.can_glide());
    let set = [item::DIAMOND_HELMET, item::DIAMOND_ARMOR, item::DIAMOND_LEGGINGS, item::DIAMOND_BOOTS, item::GLIDER];
    for id in &set[..4] {
        bag.collect(ItemStack::new(*id, 1));
    }
    for id in set {
        assert!(bag.equip(WorldMode::Survival, id));
        assert_eq!(bag.count(id), 0);
    }
    assert!(bag.can_glide());
    assert!((bag.protection() - 0.80).abs() < 1e-6);
    let mut loaded: Inventory = toml::from_str(&toml::to_string_pretty(&bag).unwrap()).unwrap();
    loaded.sanitize(WorldMode::Survival);
    assert_eq!(EquipSlot::ALL.map(|s| loaded.worn(s)), set);
    // A save from before the other slots keeps its chest armor.
    let mut old: Inventory = toml::from_str("slots = [0,0,0,0,0,0,0,0,0]\nselected = 0\narmor = 284\n").unwrap();
    old.sanitize(WorldMode::Survival);
    assert_eq!(old.worn(EquipSlot::Chest), item::IRON_ARMOR);
    assert!(!old.can_glide());
    // Falling in battle drops all of it.
    let dropped = loaded.take_contents();
    assert!(set.iter().all(|id| dropped.iter().any(|s| s.item == *id)));
    assert!(!loaded.can_glide());
}

#[test]
fn deleted_worlds_can_be_restored_and_never_leave_their_folder() {
    use koa_voxel::app::world_catalog::*;
    let root = std::env::temp_dir().join(format!("koa-worlds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let meta = |id: &str, name: &str| WorldMeta {
        id: id.into(), name: name.into(), seed: 7, preset: TerrainPreset::Grand, mode: WorldMode::Survival,
        cities: WorldMeta::cities_for(WorldMode::Survival), last_played_secs: 1,
    };
    save_world_meta(&root, &meta("a", "첫째")).unwrap();
    save_world_meta(&root, &meta("b", "둘째")).unwrap();
    std::fs::write(worlds_root(&root).join("a/keep.txt"), "x").unwrap();
    assert_eq!(delete_world(&root, "a").unwrap(), "a");
    assert_eq!(list_worlds(&root).iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["둘째"]);
    assert_eq!(list_deleted(&root)[0].name, "첫째");
    // A new world took the id meanwhile, so the restored one gets another.
    save_world_meta(&root, &meta("a", "셋째")).unwrap();
    assert_eq!(restore_world(&root, "a").unwrap(), "a-2");
    assert!(worlds_root(&root).join("a-2/keep.txt").exists());
    assert_eq!(list_worlds(&root).len(), 3);
    for bad in ["", ".", "..", "../worlds", "a/b", "C:\\", "missing"] {
        assert!(delete_world(&root, bad).is_err(), "{bad:?}");
        assert!(purge_world(&root, bad).is_err(), "{bad:?}");
    }
    delete_world(&root, "b").unwrap();
    purge_world(&root, "b").unwrap();
    assert!(list_deleted(&root).is_empty());
    assert_eq!(list_worlds(&root).len(), 2);
    assert_eq!(clean_world_name("  나의 집\n ", "x"), "나의 집");
    assert_eq!(clean_world_name("   ", "그대로"), "그대로");
    assert_eq!(clean_world_name(&"가".repeat(80), "x").chars().count(), WORLD_NAME_LIMIT);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bow_arrows_fall_and_fishing_bites_inside_a_window() {
    use koa_voxel::game::quests::{bow_power, Arrow, FishingLine, BITE_WINDOW};
    assert_eq!(bow_power(0.0), 0.0);
    assert!(bow_power(0.3) < bow_power(0.6));
    assert!((bow_power(5.0) - 1.0).abs() < 1e-6);
    let mut arrow = Arrow::fire(DVec3::new(0.0, 100.0, 0.0), DVec3::new(1.0, 0.0, 0.0), 1.0, DimensionId::Overworld);
    for _ in 0..30 {
        arrow.integrate(1.0 / 60.0);
    }
    assert!(arrow.pos.x > 15.0 && arrow.pos.y < 100.0);
    let mut line = FishingLine::cast(DVec3::new(0.0, 62.0, 0.0), 7);
    let mut bites = 0;
    let mut t = 0.0;
    while t < 30.0 {
        if line.update(0.05) {
            bites += 1;
            assert!(line.biting());
            assert!(items::valid_item(line.catch().item));
        }
        t += 0.05;
    }
    assert!(bites >= 2, "a fish should bite a few times in 30 s, got {bites}");
    assert!(BITE_WINDOW > 0.5);
}

#[test]
fn leaves_sometimes_drop_apples_and_new_items_have_icons() {
    let drops = (0..200).filter_map(|x| items::bonus_drop(block_id::LEAVES, [x, 70, 3], 5)).count();
    assert!(drops > 5 && drops < 60, "{drops}");
    assert!(items::bonus_drop(block_id::STONE, [0, 70, 0], 5).is_none());
    let blocks = BlockRegistry::new();
    for id in item::BOW..=item::LAST {
        let def = items::definition(id, &blocks).expect("new item has a definition");
        assert!(!def.label.is_empty());
        assert!(icon_index(id).is_some());
    }
    assert!(items::food_value(item::GOLDEN_APPLE).unwrap().1 > items::food_value(item::APPLE).unwrap().1);
    assert_eq!(items::block_drops(block_id::TREASURE_CHEST, items::EMPTY)[0].item, block_id::CRATE);
}

#[test]
fn village_economy_balances_prices_jobs_and_daily_routines() {
    use koa_voxel::game::economy::{activity_at, Activity, Good, Job, VillageEconomy};
    let mut eco = VillageEconomy::new([0, 70, 0], 4321, 0, &[[6, 70, 6], [-6, 70, 6]], &[(Job::Smith, [9, 70, 0])]);
    assert_eq!(eco.citizens.len(), 8);
    let names: BTreeSet<_> = eco.citizens.iter().map(|c| c.name.clone()).collect();
    assert_eq!(names.len(), 8, "citizen names are unique");
    assert_eq!(eco.citizens.iter().find(|c| c.job == Job::Smith).unwrap().work, [9, 70, 0]);

    // Ten simulated days stay finite and keep goods flowing.
    eco.advance_to(240);
    for g in Good::ALL {
        assert!(eco.stock[g as usize].is_finite() && eco.stock[g as usize] >= 0.0);
        assert!(eco.price(g) > 0.0 && eco.price(g).is_finite());
    }
    assert!(eco.mood() > 0.4, "citizens stay reasonably happy: {}", eco.mood());
    // Catch-up is capped so a long absence cannot stall the frame.
    eco.advance_to(240 + 24 * 400);
    assert_eq!(eco.last_hour, 240 + 24 * 400);

    // Scarcity raises prices; gluts lower them.
    eco.stock[Good::Bread as usize] = 0.0;
    let scarce = eco.target_price(Good::Bread);
    eco.stock[Good::Bread as usize] = 200.0;
    let glut = eco.target_price(Good::Bread);
    assert!(scarce > Good::Bread.base_price() && glut < Good::Bread.base_price());

    // A bread shortage pulls a new baker into the trade at the next morning review.
    let mut town = VillageEconomy::new([0, 70, 0], 99, 0, &[[4, 70, 4]], &[]);
    for c in &mut town.citizens {
        c.job = if c.job == Job::Baker { Job::Idle } else { c.job };
    }
    town.stock[Good::Bread as usize] = 0.0;
    town.stock[Good::Grain as usize] = 120.0;
    town.prices[Good::Bread as usize] = town.target_price(Good::Bread);
    town.prices[Good::Grain as usize] = town.target_price(Good::Grain);
    town.advance_to(24);
    assert!(town.citizens.iter().any(|c| c.job == Job::Baker), "someone took up baking");

    // Routine: work by day, sleep at night.
    let worker = town.citizens.iter().find(|c| c.job != Job::Idle).unwrap();
    assert_eq!(activity_at(24 + 3, worker), Activity::Working);
    assert_eq!(activity_at(24 + 18, worker), Activity::Sleeping);
}

#[test]
fn market_trades_move_stock_and_coins_and_survive_saves() {
    use koa_voxel::game::economy::{Good, VillageEconomy};
    let mut eco = VillageEconomy::new([10, 70, 10], 7, 0, &[], &[]);
    let (units, tokens) = eco.buy_quote(Good::Grain);
    assert!(units >= 1 && tokens >= 1);
    let before = (eco.stock[Good::Grain as usize], eco.treasury);
    assert!(eco.can_sell_to_player(Good::Grain));
    eco.player_bought(Good::Grain);
    assert!(eco.stock[Good::Grain as usize] < before.0 && eco.treasury > before.1);
    let (sell_units, sell_tokens) = eco.sell_quote(Good::Iron);
    assert!(sell_units >= 1 && sell_tokens >= 1);
    // Selling never pays more than buying costs (no free money loop).
    let (bu, bt) = eco.buy_quote(Good::Iron);
    assert!(f32::from(sell_tokens) / f32::from(sell_units) <= f32::from(bt) / f32::from(bu) + 1e-4);
    eco.patronage(5);
    assert!(eco.reputation > 0.0);

    let mut farm = Homestead::default();
    farm.villages.push(eco.clone());
    let restored: Homestead = toml::from_str(&toml::to_string(&farm).unwrap()).unwrap();
    assert_eq!(restored.villages.len(), 1);
    assert_eq!(restored.villages[0].citizens.len(), 8);
    assert_eq!(restored.villages[0].center, [10, 70, 10]);
    let legacy: Homestead = toml::from_str("health = 12.0\n").unwrap();
    assert!(legacy.villages.is_empty());
}

#[test]
fn buried_vaults_hide_treasure_underground() {
    let world = World::new(2026, TerrainPreset::Balanced, None, None);
    let origin = IVec3::new(0, 80, 0);
    let (label, anchor) = locate_nearest_structure(world.generator(), world.structures().map(|m| &**m), origin, "vault")
        .expect("a vault exists near the origin");
    assert_eq!(label, "Buried Vault");
    assert!(anchor.y < world.generator().surface_height(anchor.x, anchor.z) - 10);
    let mut chests = 0;
    for dz in -5..=5 {
        for dx in -5..=5 {
            if world.get_block(anchor.x + dx, anchor.y, anchor.z + dz, true) == block_id::TREASURE_CHEST {
                chests += 1;
            }
        }
    }
    assert_eq!(chests, 2);
    let blocks = BlockRegistry::new();
    assert!(blocks.get(block_id::SPRING_PAD).collidable && blocks.get(block_id::BLAST_BARREL).collidable);
    assert!(RECIPES.iter().any(|r| r.result.item == item::GLIDER));
}

#[test]
fn village_farm_irrigation_stays_inside_its_rim() {
    use koa_voxel::world::structures::VillageBuildingKind;
    let blocks = BlockRegistry::new();
    let mut farms = 0;
    for seed in [2026u64, 99999, 7, 31337] {
        let world = World::new(seed, TerrainPreset::Balanced, None, None);
        let mut plans: Vec<_> = world.structures().map(|m| m.village_plans.clone()).unwrap_or_default();
        for c in world.nearby_village_centers(DVec3::new(0.0, 80.0, 0.0)).into_iter().take(3) {
            let _ = world.get_block(c.x, c.y, c.z, true);
            if let Some(p) = koa_voxel::world::structures::cached_village_plan(world.generator(), c) {
                plans.push((*p).clone());
            }
        }
        for plan in &plans {
            for b in plan.buildings.iter().filter(|b| b.kind == VillageBuildingKind::FarmPlot) {
                farms += 1;
                let a = b.anchor;
                let r = b.half_w.max(b.half_d) + 4;
                let waters = |w: &World| {
                    let mut n = Vec::new();
                    for y in a.y - 4..=a.y + 4 {
                        for z in a.z - r..=a.z + r {
                            for x in a.x - r..=a.x + r {
                                if is_water(w.get_block(x, y, z, true)) {
                                    n.push(IVec3::new(x, y, z));
                                }
                            }
                        }
                    }
                    n
                };
                let before = waters(&world);
                assert!(!before.is_empty());
                for p in &before {
                    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                        let n = world.get_block(p.x + dx, p.y + dy, p.z + dz, true);
                        assert!(is_water(n) || blocks.get(n).collidable, "farm water at {p:?} leaks toward {n}");
                    }
                }
                let mut sim = FluidSimulator::new();
                for p in &before {
                    sim.notify_neighbors(*p, &world);
                }
                for _ in 0..40 {
                    let _ = sim.step(0.25, &world, &blocks);
                }
                assert_eq!(waters(&world), before, "farm channel must not overflow");
                let ripe = (-b.half_w..=b.half_w).flat_map(|dx| (-b.half_d..=b.half_d).map(move |dz| (dx, dz)))
                    .filter(|&(dx, dz)| world.get_block(a.x + dx, a.y + 1, a.z + dz, true) == block_id::SUNGRAIN_RIPE
                        || world.get_block(a.x + dz, a.y + 1, a.z + dx, true) == block_id::SUNGRAIN_RIPE)
                    .count();
                assert!(ripe > 0, "village farms grow real crops");
            }
        }
    }
    assert!(farms >= 2, "found {farms} farms");
}

#[test]
fn cities_generate_on_flat_land_with_streets_and_lots() {
    use koa_voxel::world::city::{building_block, initial_lots, lot_at, lot_origin, LotKind, CITY_HALL_LOT};
    let mut found = None;
    for seed in [2026u64, 7, 99999, 424242, 31337, 5] {
        let world = World::new(seed, TerrainPreset::Balanced, None, None);
        if let Some((label, anchor)) = locate_nearest_structure(world.generator(), None, IVec3::new(0, 80, 0), "city") {
            assert_eq!(label, "City");
            found = Some((seed, world, anchor));
            break;
        }
    }
    let (seed, world, center) = found.expect("some seed has a city within reach");
    let cities = koa_voxel::world::structures::city_placements_near(world.generator(), center, 8);
    assert_eq!(cities.len(), 1, "seed {seed}");
    let (c, city_seed) = cities[0];
    let lots = initial_lots(city_seed);
    assert_eq!(lots[CITY_HALL_LOT].kind, LotKind::CityHall);
    assert!(lots.iter().any(|l| l.kind == LotKind::Barracks) && lots.iter().any(|l| l.kind == LotKind::PowerPlant));
    // Streets are asphalt at street level, the hall stands in the middle lot.
    let street = world.get_block(c.x - koa_voxel::world::city::CITY_HALF + 1, c.y, c.z, true);
    assert!(street == block_id::ASPHALT || street == block_id::ROAD_MARKING, "street block {street}");
    let hall = lot_origin(c, CITY_HALL_LOT);
    assert_eq!(lot_at(c, hall.x + 5, hall.z + 5), Some(CITY_HALL_LOT));
    let mut matches = 0;
    let mut total = 0;
    for y in 0..20 {
        for z in 0..16 {
            for x in 0..16 {
                let want = building_block(lots[CITY_HALL_LOT], x, y, z);
                total += 1;
                if world.get_block(hall.x + x, c.y + y, hall.z + z, true) == want {
                    matches += 1;
                }
            }
        }
    }
    assert_eq!(matches, total, "city hall matches its blueprint");
}


#[test]
fn city_simulation_stays_stable_for_a_month() {
    use koa_voxel::game::city::{CityState, MAX_RESIDENTS};
    use koa_voxel::world::city::LotKind;
    use koa_voxel::world::metro::CITY_HALL_LOT;
    for seed in [12345_u64, 0xDEAD_BEEF, 77, u64::MAX - 3] {
        let mut city = CityState::new([0, 70, 0], seed, 0);
        assert_eq!(city.lots[CITY_HALL_LOT].state.kind, LotKind::CityHall);
        assert!(city.lots.iter().any(|l| l.state.kind == LotKind::Barracks && l.state.level >= 2));
        let start_pop = city.population();
        let mut elections = std::collections::BTreeSet::new();
        let mut unemployment = 0.0;
        for day in 1..=30 {
            city.advance_to(day * 24);
            elections.insert(city.gov.terms);
            unemployment += city.unemployment();
            assert!(city.residents.len() <= MAX_RESIDENTS);
            assert!(city.gov.treasury.is_finite() && city.exchange.is_finite());
            assert!(city.prices.iter().all(|p| p.is_finite() && *p > 0.0));
            assert!(city.mood() > 0.2, "seed {seed} day {day}: mood {}", city.mood());
        }
        assert!(city.population() >= start_pop / 2, "seed {seed}: city emptied out");
        assert!(unemployment / 30.0 < 0.5, "seed {seed}: average unemployment {}", unemployment / 30.0);
        assert!(city.firms.len() >= 4, "seed {seed}: economy collapsed");
        assert!(elections.len() >= 3, "seed {seed}: weekly elections should run");
        assert_eq!(city.lots[CITY_HALL_LOT].state.kind, LotKind::CityHall);
    }
}

#[test]
fn city_state_survives_a_save_round_trip_with_large_seeds() {
    use koa_voxel::game::city::CityState;
    let mut farm = Homestead::default();
    let mut city = CityState::new([128, 72, -256], u64::MAX - 11, 0);
    city.advance_to(50);
    farm.cities.push(city);
    let restored: Homestead = toml::from_str(&toml::to_string(&farm).unwrap()).unwrap();
    assert_eq!(restored.cities.len(), 1);
    let c = &restored.cities[0];
    assert_eq!(c.seed, u64::MAX - 11);
    assert_eq!(c.name, farm.cities[0].name);
    assert_eq!(c.residents.len(), farm.cities[0].residents.len());
    assert_eq!(c.lots.len(), farm.cities[0].lots.len());
}

#[test]
fn city_players_can_trade_invest_and_govern() {
    use koa_voxel::game::city::{CityGood, CityState};
    use koa_voxel::world::city::LotKind;
    let mut city = CityState::new([0, 70, 0], 4242, 0);
    city.advance_to(24 * 3);
    let (units, tokens) = city.buy_quote(CityGood::Steel);
    assert!(units > 0 && tokens > 0);
    let firm = city.firms.iter().position(|f| f.last_profit > 0.0).unwrap_or(0);
    assert!(city.invest(firm, 5));
    assert!(city.firms[firm].player_shares > 0);
    // Voted out: no demolitions or policies.
    city.gov.player_mayor = false;
    let lot = (0..city.lots.len()).find(|&i| city.lots[i].state.kind == LotKind::Housing).unwrap();
    assert!(!city.order_demolition(lot));
    city.reputation = 35.0;
    assert!(city.run_for_mayor());
    city.gov.player_mayor = true;
    city.set_policy(0.3, [1.0, 1.0, 0.0, 0.0]);
    assert!((city.gov.tax_rate - 0.3).abs() < 1e-5);
    assert!((city.gov.budget.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    city.gov.treasury = 500.0;
    assert!(city.order_demolition(lot));
    assert!(city.lots[lot].construction.is_some());
    for h in 0..24 {
        city.advance_to(24 * 3 + h + 1);
    }
    assert_eq!(city.lots[lot].state.kind, LotKind::Vacant, "demolition finishes within a day");
    let (visual, height) = city.lots[lot].desired_visual();
    assert_eq!(visual.kind, LotKind::Vacant);
    assert!(height >= 1);
}

// ---------------------------------------------------------------------------------
// Homestead additions: circuits, storage, potions, experience, inscriptions, companions

fn circuit_world(parts: &[(IVec3, u16)]) -> std::collections::HashMap<IVec3, u16> {
    parts.iter().copied().collect()
}

#[test]
fn lever_powers_wire_line_and_lamp() {
    use koa_voxel::game::circuits::solve;
    let mut w = circuit_world(&[(IVec3::new(0, 0, 0), block_id::LEVER_ON)]);
    for x in 1..=5 {
        w.insert(IVec3::new(x, 0, 0), block_id::WIRE_OFF);
    }
    w.insert(IVec3::new(6, 0, 0), block_id::LAMP_OFF);
    let get = |p: IVec3| w.get(&p).copied().unwrap_or(block_id::AIR);
    let update = solve(get, IVec3::new(0, 0, 0));
    assert!(update.changes.contains(&(IVec3::new(6, 0, 0), block_id::LAMP_ON)));
    assert_eq!(update.changes.iter().filter(|(_, id)| *id == block_id::WIRE_ON).count(), 5);

    // Lever off: everything goes dark again.
    let mut lit = w.clone();
    lit.insert(IVec3::new(0, 0, 0), block_id::LEVER_OFF);
    for (p, id) in update.changes {
        lit.insert(p, id);
    }
    let get = |p: IVec3| lit.get(&p).copied().unwrap_or(block_id::AIR);
    let update = solve(get, IVec3::new(0, 0, 0));
    assert!(update.changes.contains(&(IVec3::new(6, 0, 0), block_id::LAMP_OFF)));
    assert_eq!(update.changes.iter().filter(|(_, id)| *id == block_id::WIRE_OFF).count(), 5);
}

#[test]
fn signal_fades_after_fifteen_wires() {
    use koa_voxel::game::circuits::solve;
    let mut w = circuit_world(&[(IVec3::new(0, 0, 0), block_id::LEVER_ON)]);
    for x in 1..=20 {
        w.insert(IVec3::new(x, 0, 0), block_id::WIRE_OFF);
    }
    let get = |p: IVec3| w.get(&p).copied().unwrap_or(block_id::AIR);
    let update = solve(get, IVec3::new(0, 0, 0));
    let on: Vec<i32> = update.changes.iter().filter(|(_, id)| *id == block_id::WIRE_ON).map(|(p, _)| p.x).collect();
    assert_eq!(on.len(), 15);
    assert!(on.iter().all(|&x| x <= 15));
}

#[test]
fn powered_plate_opens_tall_door_and_ignites_barrel() {
    use koa_voxel::game::circuits::solve;
    let w = circuit_world(&[
        (IVec3::new(0, 0, 0), block_id::PLATE_ON),
        (IVec3::new(1, 0, 0), block_id::WIRE_OFF),
        (IVec3::new(2, 0, 0), block_id::DOOR_CLOSED),
        (IVec3::new(2, 1, 0), block_id::DOOR_CLOSED),
        (IVec3::new(1, 0, 1), block_id::BLAST_BARREL),
    ]);
    let get = |p: IVec3| w.get(&p).copied().unwrap_or(block_id::AIR);
    let update = solve(get, IVec3::new(0, 0, 0));
    assert!(update.changes.contains(&(IVec3::new(2, 0, 0), block_id::DOOR_OPEN)));
    assert!(update.changes.contains(&(IVec3::new(2, 1, 0), block_id::DOOR_OPEN)));
    assert_eq!(update.ignite, vec![IVec3::new(1, 0, 1)]);
}

#[test]
fn unwired_door_is_left_alone() {
    use koa_voxel::game::circuits::solve;
    let w = circuit_world(&[(IVec3::new(0, 0, 0), block_id::DOOR_OPEN)]);
    let get = |p: IVec3| w.get(&p).copied().unwrap_or(block_id::AIR);
    assert!(solve(get, IVec3::new(0, 0, 0)).changes.is_empty());
}

#[test]
fn storage_box_limits_kinds_and_round_trips() {
    use koa_voxel::game::alchemy::{StorageBox, STORAGE_TYPES};
    let mut chest = StorageBox { dimension: DimensionId::Overworld, pos: [1, 2, 3], items: Vec::new() };
    for i in 0..STORAGE_TYPES as u16 {
        assert_eq!(chest.put(ItemStack::new(1 + i, 5)), 5);
    }
    assert_eq!(chest.put(ItemStack::new(item::DIAMOND, 1)), 0, "28th kind must not fit");
    assert_eq!(chest.put(ItemStack::new(1, 3)), 3, "existing kind still stacks");
    assert_eq!(chest.take(1, 100), 8);
    assert_eq!(chest.count(1), 0);
    assert_eq!(chest.put(ItemStack::new(item::DIAMOND, 2)), 2);

    let mut home = Homestead::default();
    home.storage.push(chest.clone());
    let text = toml::to_string(&home).unwrap();
    let back: Homestead = toml::from_str(&text).unwrap();
    assert_eq!(back.storage, vec![chest]);
}

#[test]
fn potions_grant_timed_effects() {
    use koa_voxel::game::alchemy::{Effect, EffectSet};
    for id in item::POTION_SWIFT..=item::POTION_STONESKIN {
        assert!(Effect::of_potion(id).is_some(), "potion {id} has an effect");
        assert!(RECIPES.iter().any(|r| r.result.item == id && r.station == items::Station::Cauldron));
    }
    assert!(Effect::of_potion(item::GLASS_VIAL).is_none());
    let mut set = EffectSet::default();
    set.add(Effect::Swift, 5.0);
    set.add(Effect::Swift, 2.0);
    assert!(set.has(Effect::Swift));
    assert!(set.tick(3.0).is_empty());
    assert_eq!(set.tick(3.0), vec![Effect::Swift]);
    assert!(!set.has(Effect::Swift));
}

#[test]
fn experience_levels_and_inscription_rules() {
    use koa_voxel::game::alchemy::{level_of, max_rank_for_shelves, points_for_level, Rune};
    assert_eq!(level_of(0).0, 0);
    for level in 0..30 {
        assert_eq!(level_of(points_for_level(level)).0, level);
    }
    assert!(Rune::Haste.fits(item::IRON_PICKAXE));
    assert!(Rune::Keen.fits(item::IRON_SWORD));
    assert!(Rune::Power.fits(item::BOW));
    assert!(!Rune::Power.fits(item::IRON_SWORD));
    assert!(Rune::Lure.fits(item::FISHING_ROD));
    assert_eq!(max_rank_for_shelves(0), 1);
    assert_eq!(max_rank_for_shelves(4), 2);
    assert_eq!(max_rank_for_shelves(8), 3);
}

#[test]
fn new_blocks_are_shaped_and_drop_base_state() {
    use koa_voxel::world::block::{base_state, is_shaped};
    let blocks = BlockRegistry::default();
    for id in [block_id::DOOR_CLOSED, block_id::LADDER, block_id::LEVER_OFF, block_id::WIRE_OFF, block_id::PLATE_OFF] {
        assert!(is_shaped(id));
        assert!(!blocks.get(id).opaque);
        assert!(is_placeable(id));
    }
    for (on, off) in [(block_id::DOOR_OPEN, block_id::DOOR_CLOSED), (block_id::LEVER_ON, block_id::LEVER_OFF),
        (block_id::WIRE_ON, block_id::WIRE_OFF), (block_id::PLATE_ON, block_id::PLATE_OFF), (block_id::LAMP_ON, block_id::LAMP_OFF)]
    {
        assert_eq!(base_state(on), off);
        assert!(!is_placeable(on));
        assert_eq!(items::block_drops(on, items::EMPTY)[0].item, off);
    }
    assert!(blocks.get(block_id::DOOR_CLOSED).collidable);
    assert!(!blocks.get(block_id::DOOR_OPEN).collidable);
    assert!(!blocks.get(block_id::LADDER).collidable);
    assert!(blocks.get(block_id::LAMP_ON).light_level > 0);
}

#[test]
fn tamed_fox_is_saved_and_restored() {
    let mut entities = EntityManager::new(7);
    let id = entities.summon(EntityKind::ForestFox, DVec3::new(5.0, 70.0, 5.0));
    assert!(entities.tame(id));
    assert!(!entities.tame(id), "already tamed");
    let saved = entities.companions();
    assert_eq!(saved.len(), 1);
    let mut fresh = EntityManager::new(7);
    fresh.restore_companions(&saved);
    assert_eq!(fresh.companions().len(), 1);
    assert!(fresh.entities.iter().any(|e| e.tamed && e.kind == EntityKind::ForestFox));
}

#[test]
fn every_default_binding_maps_to_a_key() {
    use koa_voxel::app::input::{keycode_to_str, str_to_keycode, ControlsConfig};
    for (action, name) in &ControlsConfig::default().bindings {
        let code = str_to_keycode(name).unwrap_or_else(|| panic!("{action:?} bound to unknown key {name}"));
        assert_eq!(keycode_to_str(code), Some(name.as_str()));
    }
}

#[test]
fn village_houses_have_two_high_doors() {
    use koa_voxel::world::structures::VillageBuildingKind;
    let mut doors = 0;
    let mut houses = 0;
    for seed in [2026u64, 99999, 7] {
        let world = World::new(seed, TerrainPreset::Balanced, None, None);
        let mut plans: Vec<_> = world.structures().map(|m| m.village_plans.clone()).unwrap_or_default();
        for c in world.nearby_village_centers(DVec3::new(0.0, 80.0, 0.0)).into_iter().take(3) {
            let _ = world.get_block(c.x, c.y, c.z, true);
            if let Some(p) = koa_voxel::world::structures::cached_village_plan(world.generator(), c) {
                plans.push((*p).clone());
            }
        }
        for plan in &plans {
            for b in plan.buildings.iter().filter(|b| b.kind == VillageBuildingKind::Cottage) {
                houses += 1;
                let a = b.anchor;
                let r = b.half_w.max(b.half_d) + 2;
                for y in a.y..=a.y + 3 {
                    for z in a.z - r..=a.z + r {
                        for x in a.x - r..=a.x + r {
                            if world.get_block(x, y, z, true) == block_id::DOOR_CLOSED
                                && world.get_block(x, y + 1, z, true) == block_id::DOOR_CLOSED
                            {
                                doors += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(houses > 0);
    assert!(doors >= houses, "each cottage has a two-high door ({doors} doors, {houses} houses)");
}

/// Villages stand on level land with enough houses, and every house meets its street at the door.
#[test]
fn villages_are_whole_level_and_furnished() {
    use koa_voxel::world::structures::VillageBuildingKind as K;
    for (seed, preset) in [(2026u64, TerrainPreset::Balanced), (7, TerrainPreset::Balanced), (424242, TerrainPreset::Grand), (5, TerrainPreset::Islands)] {
        let gen = TerrainGenerator::new(seed, preset);
        let starter = StructureManifest::generate(seed, preset, DimensionId::Overworld, (0, 0)).village_plans.remove(0);
        assert!(starter.buildings.len() >= 7, "seed {seed}: starter village has {} buildings", starter.buildings.len());
        let centers = procedural_village_centers_near(&gen, IVec3::new(0, 80, 0), 1600);
        assert!(centers.len() >= 3, "seed {seed}: {} villages", centers.len());
        let plans: Vec<_> = centers.iter().take(6).map(|c| generate_village_plan(&gen, c.x, c.z, seed, false)).collect();
        assert!(plans.iter().filter(|p| p.buildings.len() >= 6).count() * 6 >= plans.len() * 5, "seed {seed}: villages with few houses");
        for plan in plans.iter().chain([&starter]) {
            let streets: FxHashMap<_, _> = plan.roads.iter().map(|r| ((r.x, r.z), r.y)).collect();
            for g in &plan.grades {
                assert!((g.from - g.to).abs() <= 16, "seed {seed}: cut of {} at {},{}", g.from - g.to, g.x, g.z);
            }
            for b in plan.buildings.iter().filter(|b| b.kind != K::TownCenter) {
                let (fx, fz) = match b.rot & 3 { 0 => (0, 1), 1 => (-1, 0), 2 => (0, -1), _ => (1, 0) };
                let front = if b.kind == K::Windmill { 8 } else { b.half_d + 2 };
                let door = (b.anchor.x + fx * front, b.anchor.z + fz * front);
                assert_eq!(streets.get(&door), Some(&b.anchor.y), "seed {seed}: {:?} at {:?}", b.kind, b.anchor);
            }
        }
    }
    // Homes are rooms with a bed, light and windows, not filled boxes.
    let manifest = StructureManifest::generate(424242, TerrainPreset::Balanced, DimensionId::Overworld, (0, 0));
    let world = World::new_with_dimension(424242, TerrainPreset::Balanced, DimensionId::Overworld, None, Some(Arc::new(manifest)), None);
    let plan = world.structures().unwrap().village_plans[0].clone();
    let mut homes = 0;
    for b in plan.buildings.iter().filter(|b| b.kind == K::Cottage) {
        homes += 1;
        let (mut air, mut beds, mut glass, mut lamps) = (0, 0, 0, 0);
        let r = b.half_w.max(b.half_d);
        for y in 1..=b.wall_h + 2 {
            for z in -r..=r {
                for x in -r..=r {
                    match world.get_block(b.anchor.x + x, b.anchor.y + y, b.anchor.z + z, true) {
                        block_id::AIR => air += 1,
                        id if koa_voxel::world::block::is_bed(id) => {
                            let part = koa_voxel::world::block::BedPart::from_id(id).unwrap();
                            let (q, other) = part.partner(IVec3::new(b.anchor.x + x, b.anchor.y + y, b.anchor.z + z));
                            assert_eq!(world.get_block(q.x, q.y, q.z, true), other);
                            beds += 1;
                        }
                        block_id::CLEAR_GLASS => glass += 1,
                        block_id::AMBER_LANTERN => lamps += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(air > 60 && beds == 2 && glass >= 6 && lamps >= 1, "home at {:?}: {air} air, {beds} beds, {glass} panes, {lamps} lamps", b.anchor);
    }
    assert!(homes > 0);
}

/// A grounded player walks up slabs and stairs, but not up whole blocks, and stands on half height.
#[test]
fn half_blocks_are_climbed_by_walking() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(7, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);
    let cfg = PlayerCollisionConfig::default();
    let y = 200;
    for x in -2..8 {
        for z in -2..3 {
            let _ = world.get_block(x, y, z, true);
            let _ = world.get_block(x, y + 8, z, true);
            world.set_block(x, y, z, block_id::STONE);
        }
    }
    let walk = |start_y: f64, steps: usize| {
        let mut p = DVec3::new(0.5, start_y + cfg.eye_height + 0.002, 0.5);
        for _ in 0..steps {
            p = move_player_in_world_with_sneak(&world, &blocks, p, DVec3::new(0.08, -0.05, 0.0), &cfg, false).eye_position;
        }
        (p.x, p.y - cfg.eye_height)
    };
    let slab = block_id::SHAPED;
    let stair_up_x = block_id::SHAPED + 2;
    let fill = |x: i32, dy: i32, id| for z in -2..3 { world.set_block(x, y + dy, z, id); };
    // Slab, then a full block: two half steps.
    fill(2, 1, slab);
    for x in 3..8 { fill(x, 1, block_id::STONE); }
    let (x, h) = walk(201.0, 60);
    assert!(x > 4.0 && (h - 202.0).abs() < 0.02, "slab ramp: {x} {h}");
    // Without the slab the full block stops the player.
    fill(2, 1, block_id::AIR);
    let (x, h) = walk(201.0, 60);
    assert!(x < 3.0 && (h - 201.0).abs() < 0.02, "wall: {x} {h}");
    // One stair block replaces the slab.
    fill(2, 1, stair_up_x);
    let (x, h) = walk(201.0, 60);
    assert!(x > 4.0 && (h - 202.0).abs() < 0.02, "stairs: {x} {h}");
    // A low slab carries the player half a block up.
    for x in 2..8 { fill(x, 1, slab); }
    let (_, h) = walk(201.0, 60);
    assert!((h - 201.5).abs() < 0.02, "on slabs: {h}");
    assert!(has_ground_support(&world, &blocks, DVec3::new(4.5, 201.5 + cfg.eye_height, 0.5), &cfg));
}

/// Climbing a flight of stairs or slabs lifts the eye gradually, and it catches up at the top.
#[test]
fn the_eye_glides_up_stairs_and_slabs() {
    let blocks = BlockRegistry::new();
    let world = World::new_with_dimension(7, TerrainPreset::Balanced, DimensionId::Overworld, None, None, None);
    let cfg = PlayerCollisionConfig::default();
    let y = 200;
    for x in -2..20 {
        for z in -2..3 {
            for dy in [0, 8] { let _ = world.get_block(x, y + dy, z, true); }
            world.set_block(x, y, z, block_id::STONE);
        }
    }
    let fill = |x: i32, dy: i32, id| for z in -2..3 { world.set_block(x, y + dy, z, id); };
    for (name, id, speed) in [("slab", block_id::SHAPED, 4.3), ("stairs", block_id::SHAPED + 2, 4.3), ("stairs", block_id::SHAPED + 2, 5.8)] {
        let top = if name == "slab" { 0.5 } else { 5.0 };
        for x in 3..20 {
            for dy in 1..=5 {
                let step = x - 2;
                let solid = name == "stairs" && (dy < step || step > 5);
                fill(x, dy, if solid { block_id::STONE } else if dy == if name == "slab" { 1 } else { step } { id } else { block_id::AIR });
            }
        }
        for fps in [30.0, 60.0, 144.0] {
            let dt = 1.0 / fps;
            let mut state = PlayerMovementState::default();
            let mut p = DVec3::new(0.5, 201.0 + cfg.eye_height + 0.002, 0.5);
            let (mut eye, mut fastest, mut lowest) = (p.y, 0.0_f64, 0.0_f64);
            for _ in 0..(2.6 * fps) as usize {
                state.apply_gravity(dt);
                let dy = state.vertical_velocity * dt;
                let r = move_player_in_world_with_sneak(&world, &blocks, p, DVec3::new(speed * dt, dy, 0.0), &cfg, false);
                p = r.eye_position;
                state.resolve_vertical_collision(r.hit_y, dy);
                state.ease_step(dt);
                state.absorb_step(r.stepped);
                let now = p.y + state.eye_shift();
                assert!(now > eye - 0.03, "{name} at {fps}: sank from {eye} to {now}");
                fastest = fastest.max((now - eye) / dt);
                lowest = lowest.min(state.step_lag);
                eye = now;
            }
            assert!((p.y - cfg.eye_height - 201.0 - top).abs() < 0.02 && (eye - p.y).abs() < 0.01, "{name} at {fps}: {p:?} {eye}");
            println!("{name} {speed} at {fps}: {fastest:.2} m/s, lag {lowest:.2}");
            assert!(fastest < speed * 1.6 && lowest > -1.0, "{name} at {fps}: rose at {fastest} m/s, lag {lowest}");
        }
    }
}

/// Sessions written before game rules were saved still load, and new ones keep them.
#[test]
fn sessions_keep_gamerules_and_spawn_point() {
    let rules = GameRules { do_mob_spawning: false, random_tick_speed: 9, ..GameRules::default() };
    let text = toml::to_string(&rules).unwrap();
    let back: GameRules = toml::from_str(&text).unwrap();
    assert!(!back.do_mob_spawning && back.random_tick_speed == 9);
    let old: GameRules = toml::from_str("").unwrap();
    assert!(old.do_mob_spawning && old.random_tick_speed == 3);
}

/// Every symbol the interface draws has a glyph; missing ones would show up as empty boxes.
#[cfg(windows)]
#[test]
fn interface_symbols_have_glyphs() {
    if !std::path::Path::new(r"C:\Windows\Fonts\malgun.ttf").exists() { return; }
    let ctx = egui::Context::default();
    koa_voxel::render::ui::configure_korean_fonts(&ctx);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let sources = [
        include_str!("../src/render/ui.rs"), include_str!("../src/render/hud.rs"), include_str!("../src/render/bag.rs"), include_str!("../src/main.rs"),
        include_str!("../src/play.rs"), include_str!("../src/game/quests.rs"), include_str!("../src/game/city.rs"),
        include_str!("../src/game/alchemy.rs"), include_str!("../src/game/economy.rs"), include_str!("../src/game/commands.rs"),
        include_str!("../src/game/items.rs"), include_str!("../src/game/weather.rs"),
    ];
    let font = egui::FontId::proportional(14.0);
    let mut missing: BTreeSet<char> = BTreeSet::new();
    for line in sources.iter().flat_map(|s| s.lines()) {
        let line = line.trim_start();
        if line.starts_with("//") { continue; }
        missing.extend(line.chars().filter(|c| !c.is_ascii() && *c != '\u{fe0f}' && !ctx.fonts(|f| f.has_glyph(&font, *c))));
    }
    assert!(missing.is_empty(), "no glyph for {missing:?}");
}

#[test]
fn bed_pairs_cross_sections_and_share_one_anchor() {
    use koa_voxel::world::block::{BedPart, base_state, half_solid};
    use koa_voxel::game::build::{turn_block, mirror_block};
    let blocks = BlockRegistry::new();
    let world = World::new(7, TerrainPreset::Balanced, None, None);
    for turns in 0..4 {
        let p = IVec3::new(if turns == 0 { 31 } else { 0 }, 250, if turns == 1 { 31 } else { 0 });
        let foot = BedPart { head: false, turns };
        let (q, head) = foot.partner(p);
        for pos in [p, q] {
            world.set_block(pos.x, pos.y - 1, pos.z, block_id::STONE);
        }
        let edits = world.plan_bed(&blocks, p, turns).unwrap();
        world.set_block(q.x, q.y, q.z, block_id::STONE);
        assert!(world.plan_bed(&blocks, p, turns).is_none());
        assert_eq!(world.apply_block_batch(&edits).status, BlockBatchStatus::ExpectedMismatch);
        assert_eq!(world.get_block(p.x, p.y, p.z, true), block_id::AIR);
        world.set_block(q.x, q.y, q.z, block_id::AIR);
        assert_eq!(world.apply_block_batch(&edits).changed_sections.len(), 2);
        for (cell, id) in [(q, head), (p, foot.id())] {
            assert_eq!(world.bed_anchor(cell), Some(q));
            assert!(!is_placeable(id));
            assert_eq!(base_state(id), block_id::BEDROLL);
            assert_eq!(items::block_drops(id, items::EMPTY)[0], ItemStack::new(block_id::BEDROLL, 1));
            assert!(half_solid(id, 0, 0, 0) && !half_solid(id, 0, 1, 0));
            assert_eq!(turn_block(id, 4), id);
            assert_eq!(mirror_block(mirror_block(id, true, false), true, false), id);
            let origin = DVec3::new(cell.x as f64 + 0.5, 252.0, cell.z as f64 + 0.5);
            let hit = world.raycast(origin, DVec3::new(0.0,-1.0,0.0), 4.0, RaycastMode::SolidOnly).unwrap();
            assert_eq!(hit.distance, 1.5);
        }
        let hit = edits[turns as usize % 2];
        let other = world.bed_partner_removal(hit.position, hit.replacement).unwrap();
        assert_eq!(world.apply_block_batch(&[other, BlockEdit {
            position: hit.position, expected: hit.replacement, replacement: block_id::AIR,
        }]).changed_blocks, 2);
        assert_eq!(world.bed_anchor(p), None);
        assert_eq!(world.bed_anchor(q), None);
    }
    let legacy = IVec3::new(0,250,0);
    world.set_block(0,250,0,block_id::BEDROLL);
    assert_eq!(world.bed_anchor(legacy), Some(legacy));
}

#[test]
fn close_creature_details_use_valid_mesh_indices_and_distance_culling() {
    use EntityKind::*;
    let mut creatures = EntityManager::new(7);
    let (mut v, mut i) = (Vec::new(), Vec::new());
    for kind in [MeadowSheep, WoodlandDeer, ForestFox, SkySongbird, Villager, EmberWisp, StarlightWisp,
        DuskWraith, ThornArcher, CaveCrawler, Puffcap, WildBoar, MeadowHen, DuskLord] {
        creatures.clear();
        creatures.summon(kind, DVec3::default());
        creatures.build_mesh(&mut v, &mut i);
        let close = v.len();
        assert!(v.iter().all(|v| v.pos.iter().chain(&v.normal).all(|x| x.is_finite())));
        assert!(i.iter().all(|&index| (index as usize) < close));
        creatures.build_mesh_for_view(Some(DVec3::new(100.0, 0.0, 0.0)), &mut v, &mut i);
        assert!(v.len() < close && !v.is_empty());
    }
}

#[test]
fn side_on_attack_hits_the_visible_head_without_expanding_the_back() {
    let mut manager = EntityManager::new(19);
    manager.summon(EntityKind::MeadowSheep, DVec3::default());
    manager.entities[0].yaw = 0.0;
    let look = DVec3::new(0.0, 0.0, 1.0);
    assert!(manager.raycast_entity(DVec3::new(0.73, 0.9, -3.0), look, 5.0).is_some());
    assert!(manager.raycast_entity(DVec3::new(-0.73, 0.9, -3.0), look, 5.0).is_none());
}
