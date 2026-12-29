use koa_voxel::game::minecart::{Controls, ParkedCart, Ride};
use koa_voxel::world::block::{block_id::*, BlockRegistry};
use koa_voxel::world::caves::{Kind, MAIN_TRACK, SIDE_TRACK};
use koa_voxel::world::terrain::{CityRule, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3};
use koa_voxel::world::world::World;

fn mine(seed: u64, preset: TerrainPreset) -> (World, Ride) {
    let world = World::new(seed, preset, None, None).with_cities(CityRule::None);
    let site = world
        .generator()
        .locate_cave(IVec3::default(), Kind::Mine)
        .unwrap();
    for (cross, span) in [(false, MAIN_TRACK), (true, SIDE_TRACK)] {
        for k in span {
            let (p, half) = site.rail_bed(cross, k);
            assert_eq!(
                world.get_block(p.x, p.y, p.z, true),
                OAK_PLANKS,
                "{site:?}, {cross} {k}"
            );
            for dy in 1..=3 {
                assert_eq!(
                    world.get_block(p.x, p.y + dy, p.z, true),
                    if half && dy == 1 { SHAPED } else { AIR }
                );
            }
        }
    }
    for f in (4..=44).step_by(8) {
        let p = site.at(f, 0);
        assert_eq!(world.get_block(p.x, p.y + 4, p.z, true), LOG);
    }
    (world, Ride::board(site, ParkedCart::at_mine(site, &[])))
}

#[test]
fn mine_trains_follow_grade_and_both_exits_then_reverse() {
    let blocks = BlockRegistry::new();
    for preset in [
        TerrainPreset::Grand,
        TerrainPreset::Alps,
        TerrainPreset::Islands,
    ] {
        let (world, initial) = mine(424242, preset);
        let site = initial.site;
        let eye = initial.seat() + DVec3::new(0., 1.62, 0.);
        let aim = (initial.cart.position(site) + DVec3::new(0., 0.6, 0.) - eye).normalized();
        assert!(initial.cart.boardable(&world, site, eye, aim, true));
        assert!(!initial.cart.boardable(&world, site, eye, aim * (-1.), true));
        for steer in [-1, 0, 1] {
            let mut ride = initial;
            let mut yaw = 0.0;
            for _ in 0..220 {
                yaw += ride.advance(
                    &world,
                    Controls {
                        thrust: 1,
                        steer,
                        brake: false,
                    },
                    0.05,
                );
                if ride.stopped {
                    break;
                }
            }
            assert!(ride.stopped);
            assert_eq!(ride.cart.cross, steer != 0);
            assert!((yaw - std::f64::consts::FRAC_PI_2 * f64::from(steer)).abs() < 0.001);
            assert!(ride.cart.offset.abs() > 24.7);
            assert!(ride.exit(&world, &blocks).is_some());
            use koa_voxel::game::homestead::Homestead;
            let mut saved = Homestead::default();
            ride.cart.store(&mut saved.minecarts);
            let text = toml::to_string_pretty(&saved).unwrap();
            let restored: Homestead = toml::from_str(&text).unwrap();
            let parked = ParkedCart::at_mine(site, &restored.minecarts);
            assert!((parked.position(site) - ride.cart.position(site)).length() < 0.001);
            let mut back = Ride::board(site, parked);
            for _ in 0..220 {
                back.advance(
                    &world,
                    Controls {
                        thrust: -1,
                        steer: -steer,
                        brake: false,
                    },
                    0.05,
                );
                if back.stopped {
                    break;
                }
            }
            assert!(!back.cart.cross && back.cart.offset < -50.7);
        }
    }
}

#[test]
fn broken_track_obstacles_and_braking_stop_the_rider() {
    let (world, mut ride) = mine(2718, TerrainPreset::Grand);
    let drive = Controls {
        thrust: 1,
        ..Default::default()
    };
    for _ in 0..10 {
        ride.advance(&world, drive, 0.1);
    }
    let p = ride.seat();
    for _ in 0..10 {
        ride.advance(
            &world,
            Controls {
                brake: true,
                ..drive
            },
            0.1,
        );
    }
    assert_eq!(ride.speed, 0.0);
    assert!((ride.seat() - p).length() < 3.0);
    let (bed, _) = ride.site.rail_bed(false, -32);
    world.set_block(bed.x, bed.y + 2, bed.z, STONE);
    for _ in 0..20 {
        ride.advance(&world, drive, 0.1);
    }
    assert!(ride.cart.offset < -32.5 && ride.stopped);
    world.set_block(bed.x, bed.y + 2, bed.z, AIR);
    world.set_block(bed.x, bed.y, bed.z, AIR);
    for _ in 0..20 {
        ride.advance(&world, drive, 0.1);
    }
    assert!(ride.cart.offset < -32.5 && ride.stopped);
    world.set_block(bed.x, bed.y, bed.z, OAK_PLANKS);
    for _ in 0..20 {
        ride.advance(&world, drive, 0.1);
    }
    assert!(ride.cart.offset > -32.0 && !ride.stopped);
}

#[test]
fn mine_cars_round_the_junction_without_snapping() {
    let (world, start) = mine(424242, TerrainPreset::Grand);
    for (steer, late) in [(-1, false), (1, false), (1, true)] {
        let mut ride = start;
        let mut total = 0.0;
        for _ in 0..1200 {
            // The late rider presses the key with the junction right ahead.
            let steer = if late && ride.cart.offset < -1.0 { 0 } else { steer };
            let before = ride.pose();
            let turned = ride.advance(&world, Controls { thrust: 1, steer, brake: false }, 1.0 / 120.0);
            let after = ride.pose();
            assert!((after.0 - before.0).length() < 0.16, "jumped {before:?} to {after:?}");
            assert!(turned.abs() < 0.12, "turned {turned} in one step");
            total += turned;
            if ride.stopped { break; }
        }
        assert!(ride.cart.cross);
        assert!((total - std::f64::consts::FRAC_PI_2 * f64::from(steer)).abs() < 0.01);
        // Rolling back through the curve before leaving it returns to the main line.
        let mut ride = start;
        for _ in 0..2400 {
            ride.advance(&world, Controls { thrust: 1, steer, brake: false }, 1.0 / 120.0);
            if ride.cart.cross { break; }
        }
        ride.speed = 1.0;
        for _ in 0..240 {
            let before = ride.pose().0;
            ride.advance(&world, Controls { thrust: -1, steer: 0, brake: false }, 1.0 / 120.0);
            assert!((ride.pose().0 - before).length() < 0.16);
        }
        assert!(!ride.cart.cross && ride.cart.offset < 0.0);
    }
}
