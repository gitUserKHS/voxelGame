use koa_voxel::app::settings::{ColorMood, GraphicsPreset, Settings};
use koa_voxel::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks, WorldClock};
use koa_voxel::game::commands::{execute_chat_input, ChatState, CommandContext, GameRules};
use koa_voxel::game::entities::{EntityKind, EntityManager};
use koa_voxel::game::player::{
    move_player_with_collisions, player_overlaps_block, CollisionCell, HotbarState, MovementMode,
    PlayerCollisionConfig, PlayerMovementState,
};
use koa_voxel::game::weather::{WeatherController, WeatherPhase};
use koa_voxel::render::icons::{generate_block_icon_images, ICON_SIZE};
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
    generate_village_plan, procedural_village_centers_near, StructureKind, StructureManifest,
};
use koa_voxel::world::terrain::{find_dimension_spawn, find_scenic_spawn, Biome, TerrainGenerator, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3, Section, SectionCoord, SEA_LEVEL};
use koa_voxel::world::world::{BlockBatchStatus, BlockEdit, RaycastMode, World};
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;
use std::sync::Arc;

#[test]
fn test_block_registry_and_placeable() {
    let reg = BlockRegistry::new();
    assert_eq!(reg.all().len(), block_id::BLOCK_COUNT);
    assert_eq!(block_id::BLOCK_COUNT, 96);
    assert_eq!(tex_layer::TEXTURE_LAYER_COUNT, 91);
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
    assert!(is_placeable(block_id::RIFT_PORTAL));
    assert!(is_placeable(block_id::AETHER_PORTAL));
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
    let _ = std::fs::remove_dir_all(&tmp);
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
                || b == block_id::LIMESTONE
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

    macro_rules! run_cmd {
        ($line:expr) => {{
            let mut ctx = CommandContext {
                player_pos: &mut pos,
                yaw: &mut yaw,
                pitch: &mut pitch,
                movement: &mut mv,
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

    run_cmd!("/summon sheep 10 175 10");
    assert_eq!(ents.count(), 1);
    run_cmd!("/kill sheep");
    assert_eq!(ents.count(), 0);

    run_cmd!("/gamerule randomTickSpeed 25");
    assert_eq!(gr.random_tick_speed, 25);

    run_cmd!("/locate structure village");
    assert!(chat.messages.back().unwrap().text.contains("Village"));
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
