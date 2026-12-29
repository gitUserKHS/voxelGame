use koa_voxel::game::minecart::{view_turn, Controls, ParkedCart, Ride};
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
                        glance: 0,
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
                        glance: 0,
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
            let turned = ride.advance(&world, Controls { thrust: 1, steer, brake: false, glance: 0 }, 1.0 / 120.0);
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
            ride.advance(&world, Controls { thrust: 1, steer, brake: false, glance: 0 }, 1.0 / 120.0);
            if ride.cart.cross { break; }
        }
        ride.speed = 1.0;
        for _ in 0..240 {
            let before = ride.pose().0;
            ride.advance(&world, Controls { thrust: -1, steer: 0, brake: false, glance: 0 }, 1.0 / 120.0);
            assert!((ride.pose().0 - before).length() < 0.16);
        }
        assert!(!ride.cart.cross && ride.cart.offset < 0.0);
    }
}

/// Holds forward (or back) for `seconds` with the view starting at `view`; returns the final view.
fn hold(world: &World, ride: &mut Ride, mut view: f64, ahead: i8, seconds: f64, until: impl Fn(&Ride) -> bool) -> f64 {
    for _ in 0..(seconds * 60.0) as usize {
        let input = ride.controls(view, ahead, 0, false);
        let push = view + if ahead < 0 { std::f64::consts::PI } else { 0.0 };
        let (travel, before) = (ride.travel(input.thrust >= 0), ride.pose().0);
        let turned = ride.advance(world, input, 1.0 / 60.0);
        assert!((ride.pose().0 - before).length() < 0.3, "jumped");
        view += view_turn(Some(push), travel, turned);
        if ride.stopped || until(ride) { break; }
    }
    view
}

#[test]
fn mine_cars_go_where_the_rider_looks() {
    use std::f64::consts::{FRAC_PI_2, PI};
    let (world, start) = mine(424242, TerrainPreset::Grand);
    let yaw = start.pose().1;
    // Forward, back, and forward again while facing the other way, at rest and in motion.
    let mut ride = start;
    hold(&world, &mut ride, yaw + 0.5, 1, 1.0, |_| false);
    let far = ride.cart.offset;
    assert!(far > start.cart.offset + 2.0 && ride.speed > 0.0);
    hold(&world, &mut ride, yaw + PI - 0.4, 1, 1.5, |_| false);
    assert!(ride.speed < -2.0 && ride.cart.offset < far + 5.0, "turned back: {}", ride.speed);
    hold(&world, &mut ride, yaw + PI, -1, 2.0, |_| false);
    assert!(ride.speed > 2.0);

    // Looking down a branch takes it, also from rest beside the junction, and the rider ends up facing along it.
    for side in [-1.0, 1.0] {
        for offset in [-12.0, -1.0, 1.0] {
            let mut ride = start;
            ride.cart.offset = offset;
            let mut view = yaw;
            if offset < -9.0 { view = hold(&world, &mut ride, view, 1, 5.0, |r| r.cart.offset > -4.0); }
            let look = view + side * FRAC_PI_2;
            let view = hold(&world, &mut ride, look, 1, 6.0, |r| r.cart.cross && r.cart.offset.abs() > 6.0);
            assert!(ride.cart.cross, "side {side} from {offset}");
            let travel = ride.travel(true);
            assert!((view - look).sin().abs() < 0.02 && (view - travel).cos() > 0.99, "side {side} from {offset}: view {view} travel {travel}");
        }
    }
}
