use koa_voxel::game::homestead::Homestead;
use koa_voxel::world::adventure::{LandmarkKind, LandmarkManifest, LandmarkPlacement};
use koa_voxel::world::block::{block_id::*, is_water, BlockRegistry};
use koa_voxel::world::dimension::DimensionId;
use koa_voxel::world::fluids::FluidSimulator;
use koa_voxel::world::structures::{
    garden_in_cell, locate_nearest_structure, StructureManifest, VillageBuilding,
    VillageBuildingKind, VillagePalette, VillagePlan,
};
use koa_voxel::world::terrain::{Biome, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3};
use koa_voxel::world::world::World;
use std::sync::Arc;

#[test]
fn rotated_farms_have_dry_gates_crossings_and_sealed_inset_water() {
    let a = IVec3::new(-32, 192, 31);
    for rot in 0..4 {
        for (hw, hd) in [(4, 3), (4, 4), (5, 3), (5, 4)] {
            let field = VillageBuilding {
                anchor: a,
                rot,
                half_w: hw,
                half_d: hd,
                wall_h: 2,
                seed: 15,
                roof_style: 0,
                kind: VillageBuildingKind::FarmPlot,
            };
            let plan = VillagePlan {
                center: a,
                seed: 15,
                palette: VillagePalette::from_biome(Biome::Meadow),
                buildings: vec![field],
                roads: vec![],
                grades: vec![],
                min_x: a.x - 10,
                max_x: a.x + 10,
                min_z: a.z - 10,
                max_z: a.z + 10,
            };
            let manifest = StructureManifest {
                dimension: DimensionId::Overworld,
                placements: vec![],
                village_centers: vec![a],
                village_plans: vec![plan],
            };
            let world = World::new_with_dimension(
                15,
                TerrainPreset::Balanced,
                DimensionId::Overworld,
                None,
                Some(Arc::new(manifest)),
                None,
            );
            let get = |x: i32, y: i32, z: i32| {
                let (dx, dz) = match rot {
                    0 => (x, z),
                    1 => (-z, x),
                    2 => (-x, -z),
                    _ => (z, -x),
                };
                world.get_block(a.x + dx, a.y + y, a.z + dz, true)
            };
            for z in -hd..=hd {
                for x in -hw..=hw {
                    let wet = x == 0 && z != 0 && z.abs() <= hd - 2;
                    assert_eq!(get(x, -1, z), CLAY);
                    assert_eq!(is_water(get(x, 0, z)), wet);
                    assert!(!is_water(get(x, 1, z)));
                }
            }
            for z in [0, hd - 1, hd] {
                assert!(!matches!(get(0, 0, z), WATER | AIR));
                assert_eq!(get(0, 1, z), AIR);
            }
        }
    }
}

#[test]
fn fluids_do_not_replace_unloaded_section_borders() {
    let blocks = BlockRegistry::new();
    for liquid in [WATER, LAVA] {
        let world = World::new(22, TerrainPreset::Balanced, None, None);
        let p = IVec3::new(-1, 192, 31);
        world.set_block(p.x, p.y, p.z, liquid);
        world.set_block(-2, 192, 31, STONE);
        world.set_block(-1, 192, 30, STONE);
        let mut sim = FluidSimulator::new();
        sim.notify_neighbors(p, &world);
        for _ in 0..10 {
            sim.step(0.25, &world, &blocks);
        }
        assert_eq!(world.loaded_section_count(), 1);
        for (x, y, z) in [(0, 192, 31), (-1, 192, 32), (-1, 191, 31)] {
            assert_eq!(world.loaded_block(x, y, z), None);
        }
        // Let the missing sections arrive. The queued source now sees the
        // real foundation and side wall, with one opening to the east.
        world.set_block(-1, 191, 31, CLAY);
        world.set_block(-1, 192, 32, STONE);
        world.set_block(0, 192, 31, AIR);
        for _ in 0..4 {
            sim.step(0.25, &world, &blocks);
        }
        assert_eq!(world.get_block(-1, 191, 31, false), CLAY);
        assert_eq!(world.get_block(-1, 192, 32, false), STONE);
        assert_ne!(world.get_block(0, 192, 31, false), AIR);
    }
}

#[test]
fn foxes_wait_for_distinct_safe_ground_after_a_flight() {
    use koa_voxel::game::entities::{EntityKind, EntityManager};
    let world = World::new(93, TerrainPreset::Balanced, None, None);
    let blocks = BlockRegistry::new();
    let mut entities = EntityManager::new(93);
    for x in [40.0, 43.0] {
        let id = entities.summon(EntityKind::ForestFox, DVec3::new(x, 200.0, 0.0));
        assert!(entities.tame(id));
    }
    let player = DVec3::new(0.5, 202.62, 0.5);
    let original = entities.companions();
    entities.update_companions(player, 0.5, &world, &blocks);
    assert_eq!(entities.companions(), original);
    assert_eq!(world.loaded_section_count(), 0);
    world.set_block(0, 200, 2, MAGMA);
    world.set_block(0, 200, -2, STONE);
    world.set_block(0, 201, -2, WATER);
    for x in [-2, 2] {
        world.set_block(x, 200, 0, STONE);
    }
    entities.update_companions(player, 0.5, &world, &blocks);
    let spots = entities.companions();
    assert_ne!(spots[0], spots[1]);
    for [x, y, z] in spots {
        assert_eq!((y, z), (201.0, 0.5));
        assert!(x == -1.5 || x == 2.5);
    }
}

#[test]
fn moon_well_has_a_floor_across_section_seams() {
    let anchor = IVec3::new(-32, 192, 0);
    let landmarks = LandmarkManifest {
        seed: 31,
        preset: TerrainPreset::Balanced,
        landmarks: vec![LandmarkPlacement {
            kind: LandmarkKind::MoonWell,
            anchor,
            index: 1,
        }],
    };
    let world = World::new(31, TerrainPreset::Balanced, Some(landmarks), None);
    for z in -4..=4 {
        for x in -4..=4 {
            if x * x + z * z < 15 {
                assert_eq!(world.get_block(anchor.x + x, 192, z, true), WATER);
                assert_eq!(world.get_block(anchor.x + x, 191, z, true), CLAY);
            }
        }
    }
}

#[test]
fn naturally_planted_and_player_crops_grow_once_and_heat_beds_double_speed() {
    let world = World::new(23, TerrainPreset::Balanced, None, None);
    let mut farm = Homestead::default();
    let pos = DVec3::new(-1.0, 193.0, 0.0);
    world.set_block(0, 191, 0, WATER);
    for x in [-4, 1, 4, 6] {
        world.set_block(x, 191, 0, GARDEN_SOIL);
        world.set_block(x, 190, 0, if x == 1 { SUN_TILE } else { CLAY });
        world.set_block(x, 193, 0, AIR);
        if x == 4 {
            assert!(farm.plant(&world, IVec3::new(x, 191, 0)));
        } else {
            world.set_block(x, 192, 0, SUNGRAIN_SEEDLING);
        }
    }
    let count = world.loaded_section_count();
    let crop = |x| world.get_block(x, 192, 0, false);
    for _ in 0..16 {
        farm.grow(&world, pos, 1.0, false);
    }
    assert_eq!(crop(1), SUNGRAIN_RIPE);
    for x in [-4, 4] {
        assert_eq!(crop(x), SUNGRAIN_GREEN);
    }
    assert_eq!(crop(6), SUNGRAIN_SEEDLING);
    assert!(farm.harvest(&world, IVec3::new(1, 192, 0)));
    for _ in 0..16 {
        farm.grow(&world, pos, 1.0, false);
    }
    assert_eq!(crop(1), SUNGRAIN_RIPE);
    for x in [-4, 4] {
        assert_eq!(crop(x), SUNGRAIN_RIPE);
    }
    assert_eq!(crop(6), SUNGRAIN_SEEDLING);
    assert_eq!(world.loaded_section_count(), count);
}

#[test]
fn hoe_harvest_targets_only_supported_ripe_crops_and_replants() {
    let world = World::new(11, TerrainPreset::Balanced, None, None);
    for x in -2..=2 {
        for z in -1..=1 {
            world.set_block(
                x,
                200,
                z,
                if x == 1 && z == 1 { STONE } else { GARDEN_SOIL },
            );
            world.set_block(
                x,
                201,
                z,
                if x == -1 && z == 1 {
                    SUNGRAIN_GREEN
                } else {
                    SUNGRAIN_RIPE
                },
            );
        }
    }
    let center = IVec3::new(0, 201, 0);
    assert_eq!(
        Homestead::harvest_targets(&world, center, false),
        vec![center]
    );
    let targets = Homestead::harvest_targets(&world, center, true);
    assert_eq!(targets.len(), 7);
    let mut farm = Homestead::default();
    for p in targets {
        assert!(farm.harvest(&world, p));
        assert_eq!(world.get_block(p.x, p.y, p.z, false), SUNGRAIN_SEEDLING);
        assert!(!farm.harvest(&world, p));
    }
    assert_eq!(world.get_block(-1, 201, 1, false), SUNGRAIN_GREEN);
    assert_eq!(world.get_block(2, 201, 0, false), SUNGRAIN_RIPE);
}

#[test]
fn garden_locator_points_to_a_real_dome_with_four_entries_and_tree_house() {
    for seed in [424242, 2026, 7, 99999] {
        let world = World::new(seed, TerrainPreset::Balanced, None, None);
        let origin = IVec3::new(0, 80, 0);
        let (label, a) = locate_nearest_structure(world.generator(), None, origin, "온실").unwrap();
        assert_eq!(label, "Sun Garden");
        assert_eq!(
            locate_nearest_structure(world.generator(), None, origin, "garden"),
            Some((label, a))
        );
        let get = |x, y, z| world.get_block(a.x + x, a.y + y, a.z + z, true);
        assert_eq!(get(0, 18, 0), GLOW_CRYSTAL);
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for i in 10..=14 {
                for y in 1..=3 {
                    assert_eq!(get(dx * i, y, dz * i), AIR);
                }
                assert!(matches!(get(dx * i, 0, dz * i), SUN_TILE | LIMESTONE));
            }
        }
        let site = garden_in_cell(world.generator(), None, a).unwrap();
        let p = site.local_position(2, 6, -2);
        let entry = site.local_position(0, 0, 14);
        assert_eq!(world.get_block(entry.x, entry.y + 1, entry.z, true), AIR);
        assert!((f64::from(a.x - entry.x) - 14.0 * site.entrance_yaw().cos()).abs() < 0.01);
        assert!((f64::from(a.z - entry.z) - 14.0 * site.entrance_yaw().sin()).abs() < 0.01);
        assert_eq!(world.get_block(p.x, p.y, p.z, true), TREASURE_CHEST);
        assert_eq!(world.get_block(p.x, p.y - 1, p.z, true), PRISM_TILE);
        let mut ladders = 0;
        let mut beds = 0;
        for z in -9..=9 {
            for x in -9..=9 {
                if get(x, 1, z) == LADDER {
                    for y in 1..=6 {
                        assert_eq!(get(x, y, z), LADDER);
                    }
                    assert_eq!(get(x, 7, z), AIR);
                    ladders += 1;
                }
                if get(x, 0, z) == GARDEN_SOIL {
                    assert_eq!(get(x, -1, z), SUN_TILE);
                    beds += 1;
                }
            }
        }
        assert_eq!((ladders, beds), (1, 40));
    }
}
