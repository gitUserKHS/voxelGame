use koa_voxel::game::city::{CityGood, CityState, FirmKind};
use koa_voxel::game::items::{item, Inventory, ItemStack, STACK_LIMIT};
use koa_voxel::world::block::block_id::*;
use koa_voxel::world::city::*;
use koa_voxel::world::structures::{cities_near, locate_nearest_structure};
use koa_voxel::world::terrain::TerrainPreset;
use koa_voxel::world::types::{IVec3, SectionCoord};
use koa_voxel::world::world::World;

#[test]
fn waterfront_layout_has_safe_addresses_and_essential_industries() {
    let center = IVec3::new(-375, 91, -263);
    for i in 0..LOT_COUNT {
        let (col, row) = lot_grid(i);
        assert_eq!(lot_index(col, row), i);
        let o = lot_origin(center, i);
        assert_eq!(lot_at(center, o.x, o.z), Some(i));
        assert_eq!(lot_at(center, o.x + 15, o.z + 15), Some(i));
        assert_eq!(lot_at(center, o.x - 1, o.z), None);
    }
    for seed in 0..256 {
        let plan = initial_lots(seed * 18731);
        assert_eq!(plan[CITY_HALL_LOT].kind, LotKind::CityHall);
        assert_eq!(
            plan.iter()
                .filter(|s| s.kind == LotKind::Observatory)
                .count(),
            1
        );
        assert!(plan.iter().any(|s| s.kind == LotKind::Barracks));
        assert!(plan.iter().any(|s| s.kind == LotKind::Wild));
        assert!(plan.iter().any(|s| s.kind == LotKind::Avenue));
        for k in [
            FirmKind::Utility,
            FirmKind::Retail,
            FirmKind::Steelworks,
            FirmKind::CementWorks,
            FirmKind::Electronics,
        ] {
            assert!(
                plan.iter().any(|s| FirmKind::for_lot(*s) == Some(k)),
                "{seed} {k:?}"
            );
        }
        for x in 0..9 {
            assert_eq!(plan[lot_index(x, 2)].kind, LotKind::Waterfront);
        }
    }
}

#[test]
fn real_world_bridges_avenue_and_freight_stairs_cross_section_seams() {
    let world = World::new(424242, TerrainPreset::Balanced, None, None);
    let gen = world.generator();
    let (_, c) = locate_nearest_structure(gen, None, IVec3::new(0, 80, 0), "city").unwrap();
    let (_, seed) = cities_near(gen, None, c, 4)[0];
    let at = |x, y, z| world.get_block(c.x + x, c.y + y, c.z + z, true);
    for x in BRIDGES {
        for z in -52..=-29 {
            assert!(matches!(at(x, 0, z), ASPHALT | ROAD_MARKING));
            assert_eq!((at(x, 1, z), at(x, 2, z)), (AIR, AIR));
        }
    }
    assert_eq!(at(14, 20, -48), AMBER_LANTERN);
    for x in -70..=70 {
        assert_eq!(at(x, -4, -40), WATER, "water at {x}");
        let z = avenue_z(seed, x);
        if boundary_distance(&initial_lots(seed), x, z) <= 0 && !(8..=11).contains(&z) {
            assert!(matches!(at(x, 0, z), ASPHALT | ROAD_MARKING), "{x} {z}");
        }
    }
    for start in [-70, 0, 70] {
        for step in 0..=8 {
            assert_eq!(at(start + step, -step, 9), LIMESTONE);
            assert_eq!(at(start + step, 2 - step, 9), AIR);
        }
    }
    for x in -83..=83 {
        assert_eq!(at(x, -6, 7), AIR);
    }
    for x in [-83, 83] {
        assert_eq!(at(x, -7, 9), TREASURE_CHEST);
    }
    for x in [-30, 30] {
        let (_, bank) = banks(seed, x);
        for y in -3..=0 {
            assert_eq!(at(x, y, bank - 6), LADDER);
        }
    }
    let plan = initial_lots(seed);
    for x in [-96, -87, -56, -34, -4, 4, 34, 56, 87, 95] {
        for z in -96..96 {
            if (2..=4).contains(&boundary_distance(&plan, x, z)) {
                assert!(matches!(at(x, 0, z), SANDSTONE | TERRACOTTA_OCHRE));
                assert_eq!(at(x, 1, z), AIR);
            }
        }
    }
    assert_eq!(at(2, 45, -79), TREASURE_CHEST);
    for y in 1..49 {
        assert_eq!(at(-1, y, -81), LADDER);
    }
    let tower = SectionCoord::from_world_block(c.x, c.y, c.z - 80);
    assert!(gen.estimate_column_y_range(tower.x, tower.z).1 >= c.y + 60);
}

#[test]
fn commuters_approach_a_crossing_before_they_cross_the_water() {
    for (start, goal) in [(0.0, -60.0), (-64.0, 20.0)] {
        for x in [-66.0, -8.0, 72.0] {
            let (bridge, approach) = crossing_waypoint(x, start, goal).unwrap();
            assert!(BRIDGES.iter().any(|b| f64::from(*b) + 0.5 == bridge));
            assert_eq!(start < -40.0, approach < -40.0);
            let (other, exit) = crossing_waypoint(bridge, approach, goal).unwrap();
            assert_eq!(bridge, other);
            assert_eq!(goal < -40.0, exit < -40.0);
            assert!(crossing_waypoint(other, exit, goal).is_none());
        }
    }
}

#[test]
fn delivery_is_atomic_saves_and_refreshes_at_dawn() {
    let mut city = CityState::new([0, 80, 0], 99, 0);
    let mut bag = Inventory::empty();
    let order = city.freight.orders[0];
    let old = city.stock[order.good as usize];
    assert!(!city.deliver(0, &mut bag, false));
    bag.collect(ItemStack::new(order.good.item(), order.units));
    bag.collect(ItemStack::new(item::TOKEN, STACK_LIMIT));
    assert!(!city.deliver(0, &mut bag, false));
    assert_eq!(bag.count(order.good.item()), order.units);
    bag.spend(item::TOKEN, STACK_LIMIT);
    assert!(city.deliver(0, &mut bag, false));
    assert_eq!(bag.count(item::TOKEN), order.reward);
    assert_eq!(
        city.stock[order.good as usize],
        old + f32::from(order.units)
    );
    let mut loaded: CityState = toml::from_str(&toml::to_string(&city).unwrap()).unwrap();
    loaded.sanitize();
    assert!(!loaded.deliver(0, &mut bag, true));
    loaded.advance_to(24);
    assert_ne!(loaded.project(), city.project());
    assert_eq!(loaded.freight.delivered, 1);
    assert!(loaded.freight.orders.iter().all(|o| !o.complete));
}

#[test]
fn time_batching_and_municipal_protections() {
    let mut city = CityState::new([0, 80, 0], 77, 0);
    let mut hourly = city.clone();
    city.advance_to(48);
    for h in 1..=48 {
        hourly.advance_to(h);
    }
    assert_eq!(city.stock, hourly.stock);
    assert_eq!(city.exchange, hourly.exchange);
    city.gov.player_mayor = true;
    city.gov.treasury = 500.0;
    for i in 0..LOT_COUNT {
        if city.lots[i].state.kind.corridor() {
            assert!(!city.order_demolition(i));
            assert!(!city.order_build(i, LotKind::Factory, 48));
            assert!(city.lots[i].construction.is_none());
        }
    }
    assert!(!city.order_demolition(usize::MAX));
    city.reputation = 100.0;
    for good in CityGood::ALL {
        for price in 1..=500 {
            city.prices[good as usize] = price as f32 / 100.0;
            let (bu, bt) = city.buy_quote(good);
            let (su, st) = city.sell_quote(good);
            assert!(u32::from(st) * u32::from(bu) <= u32::from(bt) * u32::from(su));
        }
    }
}

#[test]
fn legacy_firm_and_tenants_follow_relocated_parcels_once() {
    let mut city = CityState::new([0, 70, 0], 42, 0);
    city.lots.truncate(CORE_LOTS);
    city.firms.truncate(1);
    city.firms[0].lot = 0;
    city.firms[0].kind = FirmKind::Retail;
    city.firms[0].player_shares = 80;
    city.lots[0].state = LotState::new(LotKind::Shop, 2, 12);
    city.lots[1].state = LotState::new(LotKind::Housing, 2, 14);
    city.residents.truncate(1);
    city.residents[0].employer = Some(0);
    city.residents[0].home = 1;
    let mut data = toml::Value::try_from(city).unwrap();
    data.as_table_mut().unwrap().remove("freight");
    for lot in data["lots"].as_array_mut().unwrap() {
        lot.as_table_mut().unwrap().remove("reserved_until");
    }
    let mut loaded: CityState = data.try_into().unwrap();
    loaded.sanitize();
    assert_eq!(loaded.lots.len(), LOT_COUNT);
    assert_eq!(loaded.lots[0].state.kind, LotKind::Waterfront);
    assert_eq!(loaded.lots[1].state.kind, LotKind::Waterfront);
    let r = &loaded.residents[0];
    assert_eq!(loaded.lots[r.home as usize].state.style, 14);
    let job = r.employer.unwrap() as usize;
    assert_eq!(loaded.lots[job].state.style, 12);
    assert_eq!(loaded.firms[loaded.firm_at(job).unwrap()].player_shares, 80);
    let count = loaded.firms.len();
    loaded.sanitize();
    assert_eq!(loaded.firms.len(), count);
    assert_eq!(loaded.freight.orders.len(), 3);
}
