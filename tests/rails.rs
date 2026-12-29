use koa_voxel::game::build::{mirror_block, turn_block};
use koa_voxel::game::carts::{self, Cart, CartEvent, Drive};
use koa_voxel::game::circuits::solve;
use koa_voxel::game::homestead::Homestead;
use koa_voxel::game::items::{self, item};
use koa_voxel::render::item_models::{HeldView, ItemMesh, HELD_BOXES};
use koa_voxel::world::block::{block_id::*, BlockRegistry};
use koa_voxel::world::dimension::DimensionId;
use koa_voxel::world::rail::{self, link, Form, Kind, Rail, BOOST_REACH};
use koa_voxel::world::terrain::TerrainPreset;
use koa_voxel::world::types::{BlockId, DVec3, IVec3};
use koa_voxel::world::world::World;
use std::collections::HashMap;

const Y: i32 = 170;
type Cells = HashMap<IVec3, BlockId>;

fn at(x: i32, y: i32, z: i32) -> IVec3 {
    IVec3::new(x, y, z)
}

fn get(cells: &Cells) -> impl Fn(IVec3) -> BlockId + '_ {
    |p| cells.get(&p).copied().unwrap_or(AIR)
}

fn lay(cells: &mut Cells, p: IVec3, kind: Kind, ahead: u8) {
    for (q, id) in rail::place(get(cells), p, kind, ahead, false) {
        cells.insert(q, id);
    }
}

fn form(cells: &Cells, p: IVec3) -> Form {
    Rail::from_id(cells[&p]).expect("a rail").form
}

fn power(cells: &mut Cells, origin: IVec3) {
    for (p, id) in solve(get(cells), origin).changes {
        cells.insert(p, id);
    }
}

/// A closed oval, laid one piece at a time the way a player walks it.
fn oval() -> (Cells, Vec<IVec3>) {
    let mut path = Vec::new();
    path.extend((0..12).map(|x| (at(x, Y, 0), 0)));
    path.extend((1..6).map(|z| (at(11, Y, z), 1)));
    path.extend((0..11).rev().map(|x| (at(x, Y, 5), 2)));
    path.extend((1..5).rev().map(|z| (at(0, Y, z), 3)));
    let mut cells = Cells::new();
    for &(p, ahead) in &path {
        lay(&mut cells, p, Kind::Plain, ahead);
    }
    (cells, path.into_iter().map(|p| p.0).collect())
}

/// Puts the cells in an empty stretch of sky, each rail on a stone block.
fn build(cells: &Cells) -> World {
    let world = World::new(424242, TerrainPreset::Balanced, None, None);
    for x in -48..=64 {
        for z in -20..=24 {
            for y in [Y - 8, Y, Y + 8] {
                if x % 4 == 0 && z % 4 == 0 { world.get_block(x, y, z, true); }
            }
        }
    }
    for x in -40..=56 {
        for z in -12..=16 {
            for y in Y - 4..=Y + 8 {
                world.set_block(x, y, z, if y < Y { STONE } else { AIR });
            }
        }
    }
    for (&p, &id) in cells {
        for y in Y..p.y { world.set_block(p.x, y, p.z, STONE); }
        world.set_block(p.x, p.y, p.z, id);
        assert_eq!(world.loaded_block(p.x, p.y, p.z), Some(id));
    }
    world
}

fn put(list: &mut Vec<Cart>, cells: &Cells, p: IVec3, yaw: f64) -> u32 {
    carts::set_on_rail(list, DimensionId::Overworld, p, Rail::from_id(cells[&p]).unwrap(), yaw).expect("room for a cart")
}

struct Line {
    world: World,
    blocks: BlockRegistry,
    carts: Vec<Cart>,
}

impl Line {
    fn new(cells: &Cells) -> Self {
        Self { world: build(cells), blocks: BlockRegistry::new(), carts: Vec::new() }
    }
    fn run(&mut self, seconds: f64, rider: Option<(u32, Drive)>) -> Vec<CartEvent> {
        let mut out = Vec::new();
        for _ in 0..(seconds * 60.0) as usize {
            out.extend(carts::update(&mut self.carts, &self.world, &self.blocks, DimensionId::Overworld,
                DVec3::new(0.0, f64::from(Y), 0.0), rider, 1.0 / 60.0));
        }
        out
    }
}

#[test]
fn every_piece_round_trips_and_its_path_reaches_both_ends() {
    for id in RAIL..BLOCK_COUNT as BlockId {
        let r = Rail::from_id(id).unwrap();
        assert_eq!(r.id(), id);
        let [a, b] = r.ends();
        for (end, s) in [(a, 0.0), (b, r.length())] {
            let (x, z) = rail::DIRS[usize::from(end.dir)];
            let want = DVec3::new(f64::from(x) * 0.5, f64::from(u8::from(end.up)), f64::from(z) * 0.5);
            assert!((r.at(s).0 - want).length() < 1e-9, "{r:?} at {s}");
        }
        for i in 0..=10 {
            let s = r.length() * f64::from(i) / 10.0;
            assert!((r.at(s).1.length() - 1.0).abs() < 1e-9);
            assert!((r.project(r.at(s).0) - s).abs() < 1e-9);
        }
        // Four quarter turns, or the same mirror twice, bring any piece back.
        assert_eq!(turn_block(turn_block(id, 1), 3), id);
        assert_eq!(turn_block(turn_block(id, 2), 2), id);
        for (x, z) in [(true, false), (false, true), (true, true)] {
            assert_eq!(mirror_block(mirror_block(id, x, z), x, z), id);
        }
        let t = Rail::from_id(turn_block(id, 1)).unwrap();
        for e in r.ends() {
            assert!(t.ends().iter().any(|n| n.dir == (e.dir + 1) % 4 && n.up == e.up), "{r:?} turned to {t:?}");
        }
        assert_eq!(items::block_drops(id, items::EMPTY)[0].item, if r.booster { BOOSTER_RAIL } else { RAIL });
    }
}

#[test]
fn rails_join_bend_and_climb_by_themselves() {
    let (cells, path) = oval();
    for &p in &path {
        for e in Rail::from_id(cells[&p]).unwrap().ends() {
            assert!(link(&get(&cells), p, e).is_some(), "{p:?} {:?} is open at {e:?}", form(&cells, p));
        }
    }
    let bends = path.iter().filter(|&&p| matches!(form(&cells, p), Form::Curve(_))).count();
    assert_eq!(bends, 4);

    // The lower piece tilts when the next one is a block higher, laid in either order.
    for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
        let mut c = Cells::new();
        for i in order {
            lay(&mut c, at(i, Y + (i - 1).max(0), 0), Kind::Plain, 0);
        }
        assert_eq!(form(&c, at(0, Y, 0)), Form::Flat(0));
        assert_eq!(form(&c, at(1, Y, 0)), Form::Rise(0));
        assert_eq!(form(&c, at(2, Y + 1, 0)), Form::Rise(0));
        assert_eq!(form(&c, at(3, Y + 2, 0)), Form::Flat(0));
    }

    // A finished line is left alone by a track that passes beside it.
    let mut c = Cells::new();
    for x in 0..5 { lay(&mut c, at(x, Y, 0), Kind::Plain, 0); }
    let before = c.clone();
    lay(&mut c, at(2, Y, 1), Kind::Plain, 1);
    for (p, id) in before { assert_eq!(c[&p], id); }
}

#[test]
fn boosters_stay_straight_and_curved_rails_follow_the_view() {
    let mut c = Cells::new();
    lay(&mut c, at(0, Y, 0), Kind::Booster, 0);
    lay(&mut c, at(1, Y, 0), Kind::Plain, 0);
    lay(&mut c, at(0, Y, 1), Kind::Plain, 1);
    assert_eq!(form(&c, at(0, Y, 0)), Form::Flat(0));

    for ahead in 0..4u8 {
        for right in [false, true] {
            let mut c = Cells::new();
            lay(&mut c, at(0, Y, 0), Kind::Curved(right), ahead);
            let ends = Rail::from_id(c[&at(0, Y, 0)]).unwrap().ends().map(|e| e.dir);
            assert!(ends.contains(&((ahead + 2) % 4)), "comes from the player");
            assert!(ends.contains(&((ahead + if right { 1 } else { 3 }) % 4)), "{ahead} {right} {ends:?}");
        }
    }
}

#[test]
fn levers_light_boosters_along_the_track_and_throw_junctions() {
    let mut c = Cells::new();
    for x in 0..14 { lay(&mut c, at(x, Y, 0), Kind::Booster, 0); }
    let lever = at(0, Y, 1);
    c.insert(lever, LEVER_ON);
    power(&mut c, lever);
    for x in 0..14 {
        assert_eq!(Rail::from_id(c[&at(x, Y, 0)]).unwrap().on, x <= i32::from(BOOST_REACH), "booster {x}");
    }
    c.insert(lever, LEVER_OFF);
    power(&mut c, lever);
    assert!((0..14).all(|x| !Rail::from_id(c[&at(x, Y, 0)]).unwrap().on));

    // Stem from +Z, arms along X.
    let mut c = Cells::new();
    for p in [at(-2, Y, 0), at(-1, Y, 0), at(1, Y, 0), at(2, Y, 0)] { lay(&mut c, p, Kind::Plain, 0); }
    for z in [2, 1] { lay(&mut c, at(0, Y, z), Kind::Plain, 3); }
    let fork = at(0, Y, 0);
    lay(&mut c, fork, Kind::Plain, 3);
    let first = form(&c, fork);
    assert!(matches!(first, Form::Curve(_)), "{first:?}");
    let lever = at(0, Y, -1);
    c.insert(lever, LEVER_ON);
    power(&mut c, lever);
    let second = form(&c, fork);
    assert!(matches!(second, Form::Curve(_)) && second != first, "{first:?} -> {second:?}");
    c.insert(lever, LEVER_OFF);
    power(&mut c, lever);
    assert_eq!(form(&c, fork), first);
}

#[test]
fn a_boosted_cart_laps_an_oval_without_leaving_the_rails() {
    let (mut c, path) = oval();
    for x in 4..7 {
        c.insert(at(x, Y, 0), Rail { form: Form::Flat(0), booster: true, on: true }.id());
    }
    let mut line = Line::new(&c);
    let id = put(&mut line.carts, &c, at(2, Y, 0), 0.0);
    line.carts[0].vel = [2.0, 0.0, 0.0];
    let mut seen = std::collections::HashSet::new();
    let mut joints = 0;
    for _ in 0..1200 {
        joints += line.run(1.0 / 60.0, None).len();
        let cart = carts::find(&line.carts, id).unwrap();
        assert!(cart.on_rail && cart.speed() <= 14.0);
        let p = cart.position();
        seen.insert(at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32));
    }
    assert!(path.iter().all(|p| seen.contains(p)), "passes every piece");
    assert!(joints > path.len() * 3, "{joints} joints in 20 seconds");
}

#[test]
fn carts_roll_downhill_stop_at_walls_and_run_off_open_ends() {
    let mut c = Cells::new();
    for x in 0..12 { lay(&mut c, at(x, Y + (3 - x).max(0), 0), Kind::Plain, 0); }
    let mut line = Line::new(&c);
    line.world.set_block(12, Y, 0, STONE);
    put(&mut line.carts, &c, at(1, Y + 2, 0), 0.0);
    let events = line.run(1.2, None);
    assert!(line.carts[0].position().x > 3.5 && line.carts[0].speed() > 2.0, "{:?}", line.carts[0]);
    let events = [events, line.run(30.0, None)].concat();
    assert!(events.iter().any(|e| matches!(e, CartEvent::Bump(_))));
    let cart = &line.carts[0];
    assert!(cart.on_rail && cart.position().x < 12.0 && cart.speed() < 0.1, "{cart:?}");

    line.world.set_block(12, Y, 0, AIR);
    line.carts[0].vel = [5.0, 0.0, 0.0];
    line.run(8.0, None);
    let cart = &line.carts[0];
    assert!(!cart.on_rail && cart.position().x > 12.0 && cart.speed() < 0.2, "{cart:?}");
    assert!((cart.position().y - f64::from(Y)).abs() < 0.1, "rests on the ground: {cart:?}");
}

#[test]
fn boosters_launch_from_a_wall_and_brake_when_dark() {
    let mut c = Cells::new();
    for x in 0..20 { lay(&mut c, at(x, Y, 0), if x < 3 || x == 12 { Kind::Booster } else { Kind::Plain }, 0); }
    let mut line = Line::new(&c);
    line.world.set_block(-1, Y, 0, STONE);
    put(&mut line.carts, &c, at(0, Y, 0), 0.0);
    line.run(2.0, None);
    assert!(line.carts[0].speed() == 0.0, "a dark booster holds the cart");
    for x in 0..3 {
        let on = Rail { on: true, ..Rail::from_id(c[&at(x, Y, 0)]).unwrap() };
        line.world.set_block(x, Y, 0, on.id());
    }
    line.run(1.0, None);
    assert!(line.carts[0].velocity().x > 5.0, "{:?}", line.carts[0]);
    line.run(5.0, None);
    let x = line.carts[0].position().x;
    assert!((12.0..=14.5).contains(&x) && line.carts[0].speed() < 0.1, "stopped by the dark booster, at {x}");
}

#[test]
fn riders_push_brake_and_climb_and_carts_knock_each_other() {
    let mut c = Cells::new();
    for x in 0..24 { lay(&mut c, at(x, Y + (x - 8).clamp(0, 3), 0), Kind::Plain, 0); }
    let mut line = Line::new(&c);
    let id = put(&mut line.carts, &c, at(1, Y, 0), 0.0);
    let push = DVec3::new(1.0, 0.0, 0.0);
    line.run(6.0, Some((id, Drive { push, ..Drive::default() })));
    assert!(line.carts[0].position().y > f64::from(Y) + 2.9, "pushed over the hill: {:?}", line.carts[0]);
    line.run(1.0, Some((id, Drive { brake: true, ..Drive::default() })));
    assert!(line.carts[0].speed() < 0.05);

    let mut flat = Cells::new();
    for x in 0..30 { lay(&mut flat, at(x, Y, 0), Kind::Plain, 0); }
    let mut line = Line::new(&flat);
    put(&mut line.carts, &flat, at(2, Y, 0), 0.0);
    put(&mut line.carts, &flat, at(8, Y, 0), 0.0);
    line.carts[0].vel = [6.0, 0.0, 0.0];
    line.run(3.0, None);
    let (a, b) = (line.carts[0].position().x, line.carts[1].position().x);
    assert!(b > 9.5 && b - a > 0.9, "first {a}, second {b}");
    assert!(line.carts[0].speed() + line.carts[1].speed() < 6.3);
    let there = Rail::from_id(flat[&at(b.floor() as i32, Y, 0)]).unwrap();
    line.carts[1].vel = [0.0; 3];
    assert!(carts::set_on_rail(&mut line.carts, DimensionId::Overworld, at(b.floor() as i32, Y, 0), there, 0.0).is_none());
    assert!(carts::step_out(&line.world, &line.blocks, line.carts[1].position(), 0.0).is_some());
}

#[test]
fn placed_carts_are_saved_and_bad_ones_dropped() {
    let mut c = Cells::new();
    lay(&mut c, at(0, Y, 0), Kind::Plain, 0);
    let mut home = Homestead::default();
    put(&mut home.carts, &c, at(0, Y, 0), 0.0);
    let mut broken = home.carts[0].clone();
    broken.id = 9;
    broken.pos[0] = f64::NAN;
    let text = toml::to_string_pretty(&home).unwrap();
    let mut back: Homestead = toml::from_str(&text).unwrap();
    back.carts.push(broken);
    back.sanitize();
    assert_eq!(back.carts.len(), 1);
    assert_eq!((back.carts[0].id, back.carts[0].pos), (home.carts[0].id, home.carts[0].pos));
    // Worlds saved before carts existed still open.
    let mut old: toml::Table = toml::from_str(&text).unwrap();
    old.remove("carts");
    assert!(toml::from_str::<Homestead>(&toml::to_string(&old).unwrap()).unwrap().carts.is_empty());
}

#[test]
fn railway_items_can_be_crafted_and_held() {
    for id in [RAIL, BOOSTER_RAIL, item::CURVED_RAIL, item::MINE_CART] {
        assert!(items::valid_item(id));
        assert!(items::RECIPES.iter().any(|r| r.result.item == id), "no recipe makes {id}");
    }
    assert!((RAIL + 1..BOOSTER_RAIL).all(|id| items::placeable_block(id).is_none()));
}

#[test]
fn every_item_fits_the_buffers_it_is_held_in() {
    let blocks = BlockRegistry::new();
    let mut mesh = ItemMesh::default();
    for id in (0..=item::LAST).filter(|&id| items::valid_item(id)) {
        mesh.held(&blocks, HeldView { item: id, bob_phase: 0.0, bob_amount: 0.0, swing: 0.0, guard: false });
        assert!(mesh.vertices.len() <= HELD_BOXES * 24 && mesh.indices.len() <= HELD_BOXES * 36, "item {id} has {} vertices", mesh.vertices.len());
    }
}

/// Rides from `from` toward +X with `steer` held and returns the cells passed, checking that
/// position never jumps and the drawn heading never snaps.
fn steer_through(cells: &Cells, from: IVec3, steer: i8, seconds: f64) -> Vec<IVec3> {
    let mut line = Line::new(cells);
    let id = put(&mut line.carts, cells, from, 0.0);
    line.carts[0].vel = [6.0, 0.0, 0.0];
    let mut passed = Vec::new();
    for _ in 0..(seconds * 60.0) as usize {
        let (p, body, view) = (line.carts[0].position(), line.carts[0].body().0, line.carts[0].view_yaw());
        let (sin, cos) = view.sin_cos();
        let drive = Drive { steer, right: DVec3::new(-sin, 0.0, cos), ..Drive::default() };
        line.run(1.0 / 60.0, Some((id, drive)));
        let c = &line.carts[0];
        assert!((c.position() - p).length() < 0.13, "jumped from {p:?} to {:?}", c.position());
        let turned = |a: f64, b: f64| (a - b).sin().abs().max(if (a - b).cos() < 0.0 { 1.0 } else { 0.0 });
        assert!(turned(c.body().0, body) < 0.45 && turned(c.view_yaw(), view) < 0.25, "snapped round");
        let q = c.position();
        let cell = at(q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
        if passed.last() != Some(&cell) { passed.push(cell); }
    }
    passed
}

#[test]
fn carts_turn_smoothly_where_a_track_branches() {
    // A finished line along X with tracks butting against it on both sides.
    let mut c = Cells::new();
    for x in 0..12 { lay(&mut c, at(x, Y, 0), Kind::Plain, 0); }
    for z in 1..8 {
        lay(&mut c, at(5, Y, z), Kind::Plain, 1);
        lay(&mut c, at(5, Y, -z), Kind::Plain, 3);
    }
    let ends = [(0, at(8, Y, 0)), (1, at(5, Y, 3)), (-1, at(5, Y, -3))];
    for (steer, goal) in ends {
        let passed = steer_through(&c, at(1, Y, 0), steer, 1.2);
        for (other, end) in ends {
            assert_eq!(passed.contains(&end), other == steer, "steer {steer} to {goal:?}: {passed:?}");
        }
    }

    // Coming out of a side track with nothing ahead, the cart joins the line instead of leaving it.
    let mut c = Cells::new();
    for z in -4..=4 { lay(&mut c, at(6, Y, z), Kind::Plain, 1); }
    for x in 0..6 { lay(&mut c, at(x, Y, 0), Kind::Plain, 0); }
    for (steer, z) in [(1, 2), (0, 2), (-1, -2)] {
        let passed = steer_through(&c, at(1, Y, 0), steer, 1.2);
        assert!(passed.contains(&at(6, Y, z)) && passed.iter().all(|p| p.x <= 6), "steer {steer}: {passed:?}");
    }
}

#[test]
fn a_switched_junction_leads_empty_carts() {
    let mut c = Cells::new();
    for x in 0..12 { if x != 5 { lay(&mut c, at(x, Y, 0), Kind::Plain, 0); } }
    for z in (1..8).rev() { lay(&mut c, at(5, Y, z), Kind::Plain, 3); }
    // The bend joins the side track to either half of the line.
    for (form, goal) in [(Form::Curve(1), at(5, Y, 3)), (Form::Curve(0), at(8, Y, 0))] {
        c.insert(at(5, Y, 0), Rail::plain(form).id());
        let mut line = Line::new(&c);
        put(&mut line.carts, &c, at(1, Y, 0), 0.0);
        line.carts[0].vel = [6.0, 0.0, 0.0];
        let mut met = false;
        for _ in 0..90 {
            line.run(1.0 / 60.0, None);
            let p = line.carts[0].position();
            met |= at(p.x.floor() as i32, Y, p.z.floor() as i32) == goal;
        }
        assert!(met, "{form:?} should lead to {goal:?}, cart {:?}", line.carts[0]);
    }
}

#[test]
fn chests_move_whole_stacks_both_ways_without_losing_any() {
    use koa_voxel::game::alchemy::StorageBox;
    use koa_voxel::game::items::{ItemStack, STACK_LIMIT};
    use koa_voxel::game::player::HotbarState;
    use koa_voxel::game::quests::treasure_loot;
    let loot = treasure_loot(7, [3, 40, -9], DimensionId::Overworld);
    let mut chest = StorageBox { dimension: DimensionId::Overworld, pos: [3, 40, -9], items: loot.clone() };
    let mut bag = HotbarState::empty();
    let total: u32 = loot.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!(chest.take_all(&mut bag), total);
    assert!(chest.items.is_empty() && loot.iter().all(|s| bag.count(s.item) == s.count));

    // Only kinds already in the chest go back, and a full bag leaves the rest behind.
    let kind = loot[0].item;
    bag.add(ItemStack::new(DIRT, 30));
    chest.put(ItemStack::new(kind, 1));
    assert_eq!(chest.store_matching(&mut bag), u32::from(loot[0].count));
    assert_eq!((bag.count(kind), bag.count(DIRT), chest.count(kind)), (0, 30, loot[0].count + 1));
    bag.add(ItemStack::new(kind, STACK_LIMIT - 1));
    assert_eq!(chest.take_all(&mut bag), 1);
    assert_eq!((bag.count(kind), chest.count(kind)), (STACK_LIMIT, loot[0].count));
}

/// Holds a push along the view for `seconds`; the view turns with the cart as it does in play.
fn look_and_push(line: &mut Line, id: u32, mut view: f64, seconds: f64) -> f64 {
    for _ in 0..(seconds * 60.0) as usize {
        let (sin, cos) = view.sin_cos();
        let drive = Drive { push: DVec3::new(cos, 0.0, sin), right: DVec3::new(-sin, 0.0, cos), ..Drive::default() };
        let (travel, before, seat) = (line.carts[0].travel(), line.carts[0].view_yaw(), line.carts[0].seat());
        line.run(1.0 / 60.0, Some((id, drive)));
        let c = &line.carts[0];
        assert!((c.seat() - seat).length() < 0.2, "jumped from {seat:?} to {:?}", c.seat());
        let turned = (c.view_yaw() - before).sin().atan2((c.view_yaw() - before).cos());
        view += koa_voxel::game::minecart::view_turn(Some(view), travel, turned);
    }
    view
}

#[test]
fn placed_carts_go_where_the_rider_looks() {
    use std::f64::consts::{FRAC_PI_2, PI};
    let mut c = Cells::new();
    for x in 0..24 { lay(&mut c, at(x, Y, 0), Kind::Plain, 0); }
    for z in 1..10 {
        lay(&mut c, at(12, Y, z), Kind::Plain, 1);
        lay(&mut c, at(12, Y, -z), Kind::Plain, 3);
    }
    // Turning round while rolling sends the cart back.
    let mut line = Line::new(&c);
    let id = put(&mut line.carts, &c, at(4, Y, 0), 0.0);
    look_and_push(&mut line, id, 0.6, 1.0);
    assert!(line.carts[0].velocity().x > 2.0);
    line.carts[0].vel = [7.0, 0.0, 0.0];
    look_and_push(&mut line, id, PI - 0.5, 0.9);
    assert!(line.carts[0].velocity().x < -2.0, "{:?}", line.carts[0]);

    // Rolling up to the junction, or standing just before, on or after it.
    for side in [-1.0, 1.0] {
        for x in [8, 11, 12, 13, 16] {
            let mut line = Line::new(&c);
            let id = put(&mut line.carts, &c, at(x, Y, 0), 0.0);
            let look = side * FRAC_PI_2;
            let view = look_and_push(&mut line, id, look, 2.4);
            let p = line.carts[0].position();
            assert!(p.z * side > 1.0 && (p.x - 12.5).abs() < 0.01, "side {side} from {x}: {p:?}");
            assert!((view - look).abs() < 0.1, "side {side} from {x}: view {view}");
        }
    }

    // Lit boosters can be left the way the rider looks.
    let mut c = Cells::new();
    for x in 0..30 { lay(&mut c, at(x, Y, 0), if (8..20).contains(&x) { Kind::Booster } else { Kind::Plain }, 0); }
    for x in 8..20 { c.insert(at(x, Y, 0), Rail { on: true, ..Rail::from_id(c[&at(x, Y, 0)]).unwrap() }.id()); }
    let mut line = Line::new(&c);
    let id = put(&mut line.carts, &c, at(10, Y, 0), 0.0);
    line.carts[0].vel = [6.0, 0.0, 0.0];
    look_and_push(&mut line, id, PI, 1.0);
    assert!(line.carts[0].velocity().x < -3.0, "{:?}", line.carts[0]);
}
