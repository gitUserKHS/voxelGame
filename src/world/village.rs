//! Shapes of village houses, streets and graded ground. `structures.rs` decides where they stand.

use super::block::{block_id::{self, *}, Shape, SHAPE_MATERIALS};
use super::structures::{farm_surface, BoxWriter, VillageBuilding, VillageBuildingKind, VillagePalette, VillagePaletteKind, VillagePlan};
use super::types::{BlockId, Section, SECTION_SIZE_I32};

/// Slab or stair state of `material`; the material itself if it has no such shapes.
fn shaped(material: BlockId, shape: Shape) -> BlockId {
    let Some(n) = SHAPE_MATERIALS.iter().position(|m| m.0 == material) else { return material };
    SHAPED + n as BlockId * 6 + match shape {
        Shape::LowSlab => 0,
        Shape::HighSlab => 1,
        Shape::Stairs(dir) => 2 + BlockId::from(dir),
    }
}

/// Which way a roof ridge runs in local coordinates.
#[derive(Clone, Copy, PartialEq)]
enum Ridge {
    X,
    Z,
}

impl BoxWriter<'_> {
    fn bed(&mut self, x: i32, z: i32) {
        let turns = match self.rot_xz(0, -1) {
            (1, 0) => 0, (0, 1) => 1, (-1, 0) => 2, _ => 3,
        };
        self.set(x, 1, z, BED_HEAD + turns);
        self.set(x, 1, z + 1, BED_FOOT + turns);
    }

    /// Stairs climbing toward local direction `(dx, dz)`.
    fn stairs(&mut self, x: i32, y: i32, z: i32, material: BlockId, (dx, dz): (i32, i32)) {
        let dir = match self.rot_xz(dx, dz) {
            (1, 0) => 0,
            (-1, 0) => 1,
            (0, 1) => 2,
            _ => 3,
        };
        self.set(x, y, z, shaped(material, Shape::Stairs(dir)));
    }

    /// Hollow walls of height `h`: a stone base course, log corners and a log beam on top.
    fn walls(&mut self, [x0, z0, x1, z1]: [i32; 4], h: i32, pal: &VillagePalette) {
        for y in 1..=h {
            let block = if y == 1 { pal.foundation } else if y == h { pal.trim } else { pal.wall };
            self.fill(x0, y, z0, x1, y, z0, block);
            self.fill(x0, y, z1, x1, y, z1, block);
            self.fill(x0, y, z0, x0, y, z1, block);
            self.fill(x1, y, z0, x1, y, z1, block);
        }
        for (x, z) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
            self.fill(x, 1, z, x, h, z, pal.trim);
        }
    }

    /// Foundation, floor boards and cleared air over a footprint.
    fn plot(&mut self, [x0, z0, x1, z1]: [i32; 4], clear: i32, floor: BlockId, pal: &VillagePalette) {
        self.fill(x0, -8, z0, x1, 0, z1, pal.foundation);
        self.fill(x0 + 1, 0, z0 + 1, x1 - 1, 0, z1 - 1, floor);
        self.fill(x0, 1, z0, x1, clear, z1, AIR);
    }

    /// Hollow gable roof of stairs over walls whose top row is `y`, with eaves one block out
    /// on every side. The triangles under the ridge ends are filled with `gable`.
    fn gable_roof(&mut self, [x0, z0, x1, z1]: [i32; 4], y: i32, ridge: Ridge, roof: BlockId, gable: BlockId) {
        // `u` runs across the slope, `v` along the ridge.
        let (u0, u1, v0, v1) = if ridge == Ridge::Z { (x0, x1, z0, z1) } else { (z0, z1, x0, x1) };
        let at = |u: i32, v: i32| if ridge == Ridge::Z { (u, v) } else { (v, u) };
        let mut s = 0;
        loop {
            let (a, b) = (u0 - 1 + s, u1 + 1 - s);
            if a > b { break; }
            for v in v0 - 1..=v1 + 1 {
                if a == b {
                    let (x, z) = at(a, v);
                    self.set(x, y + s - 1, z, roof);
                    self.set(x, y + s, z, shaped(roof, Shape::LowSlab));
                } else {
                    for (u, d) in [(a, 1), (b, -1)] {
                        let ((x, z), dir) = (at(u, v), at(d, 0));
                        self.stairs(x, y + s, z, roof, dir);
                    }
                }
            }
            if s > 0 {
                for u in a + 1..b {
                    for v in [v0, v1] {
                        let (x, z) = at(u, v);
                        self.set(x, y + s, z, gable);
                    }
                }
            }
            s += 1;
        }
    }

    /// Hollow four-sided roof from half width `r` at height `y`, ending in a point.
    fn pyramid_roof(&mut self, r: i32, y: i32, roof: BlockId) -> i32 {
        for s in 0..r {
            let e = r - s;
            for i in -e..=e {
                self.stairs(i, y + s, -e, roof, (0, 1));
                self.stairs(i, y + s, e, roof, (0, -1));
                if i.abs() < e {
                    self.stairs(-e, y + s, i, roof, (1, 0));
                    self.stairs(e, y + s, i, roof, (-1, 0));
                }
            }
        }
        self.set(0, y + r - 1, 0, roof);
        self.set(0, y + r, 0, shaped(roof, Shape::LowSlab));
        y + r
    }

    /// A slim lamp post standing on `y - 1`.
    fn lamp(&mut self, x: i32, y: i32, z: i32) {
        self.fill(x, y, z, x, y + 1, z, FENCE);
        self.set(x, y + 2, z, AMBER_LANTERN);
    }

    /// Fence post with a torch on it, beside doors.
    fn torch_post(&mut self, x: i32, z: i32) {
        self.set(x, 1, z, FENCE);
        self.set(x, 2, z, TORCH);
    }

    fn door(&mut self, x: i32, z: i32) {
        self.fill(x, 1, z, x, 2, z, DOOR_CLOSED);
    }
}

pub(super) fn stamp_village_plan(section: &mut Section, ox: i32, oy: i32, oz: i32, plan: &VillagePlan) {
    let size = SECTION_SIZE_I32;
    if plan.max_x < ox || plan.min_x >= ox + size || plan.max_z < oz || plan.min_z >= oz + size {
        return;
    }
    let pal = &plan.palette;
    let mut w = BoxWriter { sec: section, ox, oy, oz, ax: 0, ay: 0, az: 0, rot: 0 };

    // 1. Ground graded toward the streets and houses.
    for g in &plan.grades {
        if g.x < ox || g.x >= ox + size || g.z < oz || g.z >= oz + size || g.from.max(g.to) + 8 < oy || g.from.min(g.to) - 4 >= oy + size {
            continue;
        }
        (w.ax, w.ay, w.az) = (g.x, 0, g.z);
        let under = if matches!(g.top, SAND | RED_SAND) { SANDSTONE } else { DIRT };
        w.fill(0, g.from.min(g.to) - 3, 0, 0, g.to - 1, 0, under);
        w.set(0, g.to, 0, g.top);
        w.fill(0, g.to + 1, 0, 0, g.from.max(g.to) + 8, 0, AIR);
    }

    // 2. Streets, bridges and lamps.
    for r in &plan.roads {
        if r.x < ox || r.x >= ox + size || r.z < oz || r.z >= oz + size || r.y + 8 < oy || r.y - 6 >= oy + size {
            continue;
        }
        (w.ax, w.ay, w.az) = (r.x, r.y, r.z);
        w.fill(0, 1, 0, 0, 4, 0, AIR);
        if r.is_bridge {
            // Piles every few blocks carry the deck.
            if (r.x + r.z).rem_euclid(5) == 0 {
                w.fill(0, -7, 0, 0, -1, 0, pal.trim);
            }
            w.set(0, 0, 0, pal.bridge);
        } else {
            w.fill(0, -2, 0, 0, -1, 0, pal.foundation);
            let edge = (r.x * 7 + r.z * 11).rem_euclid(5) == 0;
            w.set(0, 0, 0, if edge { pal.road_edge } else { pal.road });
        }
        if r.ramp {
            w.set(0, 1, 0, shaped(pal.foundation, Shape::LowSlab));
        } else if r.lamp {
            w.lamp(0, 1, 0);
        }
    }

    // 3. Houses facing their street.
    for b in &plan.buildings {
        let reach = b.half_w.max(b.half_d) + 5;
        if b.anchor.x + reach < ox || b.anchor.x - reach >= ox + size || b.anchor.z + reach < oz || b.anchor.z - reach >= oz + size
            || b.anchor.y + 34 < oy || b.anchor.y - 16 >= oy + size
        {
            continue;
        }
        (w.ax, w.ay, w.az, w.rot) = (b.anchor.x, b.anchor.y, b.anchor.z, b.rot);
        if b.kind != VillageBuildingKind::TownCenter {
            // Doorstep up to the street, laid first so porches can stand beside it.
            let front = if b.kind == VillageBuildingKind::Windmill { 7 } else { b.half_d + 1 };
            w.fill(0, -3, b.half_d + 1, 0, -1, front, pal.foundation);
            w.fill(0, 0, b.half_d + 1, 0, 0, front, pal.road);
            w.fill(0, 1, b.half_d + 1, 0, 3, front, AIR);
        }
        build(&mut w, b, pal);
    }
}

fn build(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    match b.kind {
        VillageBuildingKind::TownCenter => town_center(w, b.roof_style, pal),
        VillageBuildingKind::Cottage => cottage(w, b, pal),
        VillageBuildingKind::LHall => hall(w, b, pal),
        VillageBuildingKind::Blacksmith => smithy(w, b, pal),
        VillageBuildingKind::MarketHall => market(w, b, pal),
        VillageBuildingKind::BarnStable => barn(w, b, pal),
        VillageBuildingKind::Belltower => belltower(w, b, pal),
        VillageBuildingKind::Windmill => windmill(w, b, pal),
        VillageBuildingKind::FarmPlot => {
            let (hw, hd) = (b.half_w, b.half_d);
            w.fill(-hw, -8, -hd, hw, -2, hd, DIRT);
            w.fill(-hw, -1, -hd, hw, -1, hd, CLAY);
            w.fill(-hw, 3, -hd, hw, 7, hd, AIR);
            for z in -hd..=hd {
                for x in -hw..=hw {
                    for (y, id) in farm_surface(hw, hd, x, z, pal.trim, b.seed).into_iter().enumerate() {
                        w.set(x, y as i32, z, id);
                    }
                }
            }
        }
    }
}

/// Desert houses get flat roofs with a parapet; everyone else gets a gable.
fn house_roof(w: &mut BoxWriter<'_>, area: [i32; 4], wh: i32, ridge: Ridge, pal: &VillagePalette) {
    let [x0, z0, x1, z1] = area;
    if pal.kind != VillagePaletteKind::Desert {
        w.gable_roof(area, wh, ridge, pal.roof_main, pal.wall);
        return;
    }
    w.fill(x0, wh, z0, x1, wh, z1, pal.wall);
    w.fill(x0 + 1, wh, z0 + 1, x1 - 1, wh, z1 - 1, pal.roof_main);
    for x in x0..=x1 {
        for z in [z0, z1] {
            w.set(x, wh + 1, z, if x == x0 || x == x1 { pal.wall } else { shaped(pal.wall, Shape::LowSlab) });
        }
    }
    for z in z0 + 1..z1 {
        for x in [x0, x1] {
            w.set(x, wh + 1, z, shaped(pal.wall, Shape::LowSlab));
        }
    }
    // Beam ends poke out under the parapet.
    for x in (x0 + 1..x1).step_by(2) {
        for z in [z0 - 1, z1 + 1] {
            w.set(x, wh, z, pal.trim);
        }
    }
}

fn cottage(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let (hw, hd, wh) = (b.half_w, b.half_d, b.wall_h.max(4));
    let area = [-hw, -hd, hw, hd];
    w.plot(area, wh + 7, OAK_PLANKS, pal);
    w.walls(area, wh, pal);
    let ridge = if b.roof_style == 0 { Ridge::X } else { Ridge::Z };
    house_roof(w, area, wh, ridge, pal);
    let glass = |w: &mut BoxWriter<'_>, x: i32, z: i32| w.fill(x, 2, z, x, wh - 1, z, CLEAR_GLASS);
    for x in [-2, 2] {
        glass(w, x, hd);
    }
    for z in [-1, 1] {
        glass(w, hw, z);
    }
    glass(w, -hw, 1);
    glass(w, 0, -hd);
    w.door(0, hd);
    // Hearth with a chimney through the roof.
    if pal.kind != VillagePaletteKind::Desert {
        w.set(-hw + 1, 1, -hd + 1, KILN);
        w.fill(-hw + 1, 2, -hd + 1, -hw + 1, wh + hw.max(hd) + 2, -hd + 1, pal.foundation);
        // A tie beam carries the lamp.
        w.fill(-hw + 1, wh, 0, hw - 1, wh, 0, pal.trim);
        w.set(0, wh + 1, 0, AMBER_LANTERN);
    } else {
        w.set(-hw + 1, 1, -hd + 1, KILN);
        w.set(0, wh - 1, 0, AMBER_LANTERN);
        // Cloth shade over the door.
        w.fill(-1, 3, hd + 1, 1, 3, hd + 1, pal.roof_accent);
    }
    w.bed(hw - 1, -hd + 1);
    w.set(hw - 2, 1, -hd + 1, CRATE);
    w.set(hw - 1, 1, hd - 1, if b.seed & 1 == 0 { BOOKSHELF } else { WORKBENCH });
    w.set(-hw + 1, 1, hd - 1, STORAGE_BOX);
    w.torch_post(-1, hd + 1);
    if b.seed & 2 == 0 {
        w.torch_post(1, hd + 1);
    }
}

/// A long house with a gabled entrance wing in the middle.
fn hall(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let (hw, hd, wh) = (b.half_w, b.half_d, b.wall_h);
    let (main, wing) = ([-hw, -hd, hw, 0], [-3, 0, 3, hd]);
    w.plot(main, wh + 7, OAK_PLANKS, pal);
    w.plot(wing, wh + 7, OAK_PLANKS, pal);
    w.walls(main, wh, pal);
    w.walls(wing, wh, pal);
    // One room: open the wall between the two wings.
    w.fill(-2, 0, 0, 2, 0, 0, OAK_PLANKS);
    w.fill(-2, 1, 0, 2, wh - 1, 0, AIR);
    house_roof(w, main, wh, Ridge::X, pal);
    if pal.kind == VillagePaletteKind::Desert {
        house_roof(w, wing, wh, Ridge::Z, pal);
        w.fill(-2, wh + 1, 0, 2, wh + 1, 0, AIR);
        w.set(0, wh - 1, -hd / 2, AMBER_LANTERN);
    } else {
        // The wing's roof runs back into the long roof until it meets its slope.
        w.fill(-2, wh, 1, 2, wh, 1, AIR);
        for s in 0..=4 {
            let (a, y) = (4 - s, wh + s);
            for z in (1 - s).max(-hd / 2)..=hd + 1 {
                if a == 0 {
                    w.set(0, y - 1, z, pal.roof_main);
                    w.set(0, y, z, shaped(pal.roof_main, Shape::LowSlab));
                } else {
                    w.stairs(-a, y, z, pal.roof_main, (1, 0));
                    w.stairs(a, y, z, pal.roof_main, (-1, 0));
                }
            }
            if s > 0 && a > 0 {
                w.fill(-a + 1, y, hd, a - 1, y, hd, pal.wall);
                w.fill(-a + 1, y, 1 - s, a - 1, y, hd - 1, AIR);
            }
        }
        w.fill(-hw + 1, wh, -hd / 2, hw - 1, wh, -hd / 2, pal.trim);
        w.set(0, wh + 1, -hd / 2, AMBER_LANTERN);
        w.set(0, wh + 1, hd, CLEAR_GLASS);
    }
    for x in [-2, 2] {
        w.fill(x, 2, hd, x, wh - 1, hd, CLEAR_GLASS);
    }
    for x in [-3, 0, 3] {
        w.fill(x, 2, -hd, x, wh - 1, -hd, CLEAR_GLASS);
    }
    for x in [-hw, hw] {
        w.fill(x, 2, -hd / 2, x, wh - 1, -hd / 2, CLEAR_GLASS);
    }
    w.door(0, hd);
    w.bed(-hw + 1, -hd + 1);
    w.bed(-hw + 1, -1);
    for (x, z, id) in [(hw - 1, -hd + 1, BOOKSHELF), (hw - 1, -1, STORAGE_BOX),
        (hw - 2, -hd + 1, BOOKSHELF), (-2, hd - 1, CRATE), (2, hd - 1, WORKBENCH)]
    {
        w.set(x, 1, z, id);
    }
    w.torch_post(-1, hd + 1);
    w.torch_post(1, hd + 1);
}

/// Workshop at the back, open forge under the roof in front.
fn smithy(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let (hw, hd, wh) = (b.half_w, b.half_d, b.wall_h.max(4));
    let area = [-hw, -hd, hw, hd];
    w.plot(area, wh + 8, COBBLESTONE, pal);
    w.walls([-hw, -hd, hw, 0], wh, pal);
    for x in [-hw, hw] {
        w.fill(x, 1, hd, x, wh, hd, pal.trim);
        w.fill(x, wh, 0, x, wh, hd, pal.trim);
    }
    w.fill(-hw, wh, hd, hw, wh, hd, pal.trim);
    house_roof(w, area, wh, Ridge::X, pal);
    w.door(0, 0);
    for x in [-2, 2] {
        w.fill(x, 2, 0, x, wh - 1, 0, CLEAR_GLASS);
        w.fill(x, 2, -hd, x, wh - 1, -hd, CLEAR_GLASS);
    }
    // Forge: glowing coals in a stone hearth under a brick hood and chimney.
    w.fill(-hw, 1, 1, -hw + 2, 1, 2, COBBLESTONE);
    w.set(-hw + 1, 1, 2, MAGMA);
    w.fill(-hw, 1, 1, -hw, wh - 1, 2, BRICKS);
    w.fill(-hw + 1, 2, 1, -hw + 1, wh + hd + 3, 1, BRICKS);
    w.set(hw - 1, 1, 1, KILN);
    w.set(hw - 1, 1, 2, CRATE);
    w.set(2, 1, 2, shaped(DEEPSLATE, Shape::Stairs(0)));
    w.set(-hw + 1, 1, -hd + 1, STORAGE_BOX);
    w.set(hw - 1, 1, -hd + 1, WORKBENCH);
    w.set(0, wh - 1, -hd + 1, AMBER_LANTERN);
    w.torch_post(hw + 1, hd);
}

/// Open hall of posts with stalls along both sides of the aisle.
fn market(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let (hw, hd, wh) = (b.half_w, b.half_d, b.wall_h);
    let area = [-hw, -hd, hw, hd];
    w.plot(area, wh + 8, pal.road_edge, pal);
    for z in [-hd, hd] {
        for x in [-hw, -2, 2, hw] {
            w.fill(x, 1, z, x, wh, z, pal.trim);
        }
        w.fill(-hw, wh, z, hw, wh, z, pal.trim);
    }
    for x in [-hw, hw] {
        w.fill(x, wh, -hd, x, wh, hd, pal.trim);
    }
    if pal.kind == VillagePaletteKind::Desert {
        // Striped cloth instead of a roof.
        for x in -hw - 1..=hw + 1 {
            w.fill(x, wh + 1, -hd - 1, x, wh + 1, hd + 1, if x.rem_euclid(2) == 0 { pal.roof_accent } else { WOOL });
        }
    } else {
        w.gable_roof(area, wh, Ridge::X, pal.roof_main, pal.wall);
    }
    // Counters, a gap for the keeper behind them, and goods.
    let counter = shaped(OAK_PLANKS, Shape::HighSlab);
    for side in [-1, 1] {
        for x in 2..hw {
            w.set(side * x, 1, hd, if x == 2 { pal.trim } else { counter });
            w.set(side * x, 1, 0, counter);
        }
        w.set(side * (hw - 1), 1, -hd + 1, CRATE);
        w.set(side * (hw - 1), 2, -hd + 1, CRATE);
        w.set(side * 2, 1, -hd + 1, if side == 1 { WOOL } else { STORAGE_BOX });
    }
    w.set(-hw + 1, 2, 0, MUSHROOM);
    w.set(0, wh, 0, pal.trim);
    w.fill(0, wh, -hd, 0, wh, hd, pal.trim);
    w.set(0, wh - 1, 0, AMBER_LANTERN);
}

/// Tall barn with a wide door, stalls and a hay loft.
fn barn(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let (hw, hd, wh) = (b.half_w, b.half_d, b.wall_h.max(4));
    let area = [-hw, -hd, hw, hd];
    w.plot(area, wh + 8, DIRT, pal);
    w.walls(area, wh, pal);
    house_roof(w, area, wh, Ridge::Z, pal);
    // Doorway three wide, framed by posts.
    w.fill(-1, 1, hd, 1, 3, hd, AIR);
    w.set(0, 0, hd, pal.road);
    for x in [-2, 2] {
        w.fill(x, 1, hd, x, wh, hd, pal.trim);
    }
    for z in [-2, 0, 2] {
        w.set(-hw, 2, z, CLEAR_GLASS);
        w.set(hw, 2, z, CLEAR_GLASS);
    }
    // Stalls on both sides, hay at the back and in the loft.
    for x in [-2, 2] {
        w.fill(x, 1, -1, x, 1, hd - 2, FENCE);
    }
    w.fill(-hw + 1, 1, -hd + 1, -2, 1, -hd + 1, TERRACOTTA_OCHRE);
    w.set(-hw + 1, 2, -hd + 1, TERRACOTTA_OCHRE);
    w.set(hw - 1, 1, -hd + 1, CRATE);
    if pal.kind != VillagePaletteKind::Desert {
        w.fill(-hw + 1, wh, -hd + 1, hw - 1, wh, -1, OAK_PLANKS);
        w.fill(-hw + 2, wh + 1, -hd + 1, -1, wh + 1, -hd + 2, TERRACOTTA_OCHRE);
        w.fill(1, 1, -hd + 1, 1, wh, -hd + 1, LADDER);
        w.set(0, wh + 2, hd, CLEAR_GLASS);
        w.set(0, wh - 1, -1, AMBER_LANTERN);
    } else {
        w.set(0, wh - 1, 0, AMBER_LANTERN);
    }
    w.torch_post(-2, hd + 1);
    w.torch_post(2, hd + 1);
}

fn belltower(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let wh = b.wall_h;
    w.plot([-2, -2, 2, 2], wh + 10, OAK_PLANKS, pal);
    w.walls([-2, -2, 2, 2], wh, pal);
    for y in 2..wh {
        // Stone up to the first floor, then a stone band at each floor.
        if y <= 3 || y % 4 == 0 {
            for i in -1..=1 {
                for (x, z) in [(i, -2), (i, 2), (-2, i), (2, i)] {
                    w.set(x, y, z, pal.foundation);
                }
            }
        } else if y % 4 == 2 {
            for (x, z) in [(0, 2), (-2, 0), (2, 0)] {
                w.fill(x, y, z, x, y + 1, z, CLEAR_GLASS);
            }
        }
    }
    w.door(0, 2);
    // Ladder up to the bell deck.
    w.fill(-1, wh, -1, 1, wh, 1, OAK_PLANKS);
    w.fill(1, 1, -1, 1, wh, -1, LADDER);
    w.set(-1, 1, -1, CRATE);
    w.set(0, wh - 1, 0, AMBER_LANTERN);
    for i in -1..=1 {
        for (x, z) in [(i, -2), (i, 2), (-2, i), (2, i)] {
            w.set(x, wh + 1, z, FENCE);
        }
    }
    for (x, z) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
        w.fill(x, wh + 1, z, x, wh + 3, z, pal.trim);
    }
    // The bell hangs from a beam under the roof.
    w.fill(-2, wh + 4, 0, 2, wh + 4, 0, pal.trim);
    w.set(0, wh + 3, 0, SUN_TILE);
    let top = w.pyramid_roof(3, wh + 4, pal.roof_main);
    w.set(0, top, 0, pal.roof_main);
    w.fill(0, top + 1, 0, 0, top + 2, 0, FENCE);
    w.torch_post(-1, 3);
    w.torch_post(1, 3);
}

fn windmill(w: &mut BoxWriter<'_>, b: &VillageBuilding, pal: &VillagePalette) {
    let wh = b.wall_h;
    let waist = wh / 2;
    w.plot([-3, -3, 3, 3], wh + 8, OAK_PLANKS, pal);
    w.fill(-5, 3, 4, 5, wh + 5, 5, AIR);
    w.walls([-3, -3, 3, 3], waist, pal);
    w.fill(-2, 2, -3, 2, 2, -3, pal.foundation);
    // A skirt of stairs where the tower narrows, then the upper half.
    for i in -3..=3 {
        w.stairs(i, waist + 1, -3, pal.roof_main, (0, 1));
        w.stairs(i, waist + 1, 3, pal.roof_main, (0, -1));
        if i.abs() < 3 {
            w.stairs(-3, waist + 1, i, pal.roof_main, (1, 0));
            w.stairs(3, waist + 1, i, pal.roof_main, (-1, 0));
        }
    }
    for y in waist + 1..=wh {
        let block = if y == wh { pal.trim } else { pal.wall };
        for i in -2..=2_i32 {
            for (x, z) in [(i, -2), (i, 2), (-2, i), (2, i)] {
                w.set(x, y, z, if i.abs() == 2 { pal.trim } else { block });
            }
        }
    }
    for (x, z) in [(-3, 0), (3, 0), (0, -3)] {
        w.fill(x, 2, z, x, 3, z, CLEAR_GLASS);
    }
    for (x, z) in [(-2, 0), (2, 0), (0, -2)] {
        w.set(x, waist + 3, z, CLEAR_GLASS);
    }
    w.fill(-2, waist, -2, 2, waist, 2, OAK_PLANKS);
    w.fill(2, 1, -2, 2, waist, -2, LADDER);
    w.set(0, waist - 1, 0, AMBER_LANTERN);
    w.set(-2, 1, -2, KILN);
    w.set(-2, 1, -1, CRATE);
    w.set(-2, 1, 2, STORAGE_BOX);
    w.door(0, 3);
    let top = w.pyramid_roof(3, wh + 1, pal.roof_main);
    w.set(0, top, 0, FENCE);
    // Four sails around the axle: a pole with cloth on its trailing side.
    let hub = wh - 1;
    w.fill(0, hub, 2, 0, hub, 4, pal.trim);
    for k in 1..=5 {
        for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
            w.set(dx * k, hub + dy * k, 4, if dx == 0 { FENCE } else { OAK_PLANKS });
            if k >= 2 {
                w.set(dx * k + dy, hub + dy * k - dx, 4, WOOL);
            }
        }
    }
    w.torch_post(-2, 4);
    w.torch_post(2, 4);
}

fn town_center(w: &mut BoxWriter<'_>, style: u8, pal: &VillagePalette) {
    w.fill(-5, -10, -5, 5, -1, 5, pal.foundation);
    w.fill(-5, 1, -5, 5, 9, 5, AIR);
    for z in -5..=5_i32 {
        for x in -5..=5_i32 {
            let ring = x.abs().max(z.abs());
            w.set(x, 0, z, if ring == 5 || ring == 3 || x.abs() == z.abs() { pal.road_edge } else { pal.road });
        }
    }
    for (x, z) in [(-4, -4), (4, -4), (-4, 4), (4, 4)] {
        w.lamp(x, 1, z);
    }
    let stone = if pal.kind == VillagePaletteKind::Desert { SANDSTONE } else { LIMESTONE };
    match style {
        0 => {
            // Roofed well.
            w.fill(-1, 1, -1, 1, 1, 1, pal.foundation);
            w.fill(0, -2, 0, 0, 1, 0, WATER);
            for (x, z) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                w.fill(x, 2, z, x, 3, z, FENCE);
            }
            let top = w.pyramid_roof(2, 4, pal.roof_main);
            w.set(0, top - 1, 0, pal.roof_main);
            w.set(0, 3, 0, AMBER_LANTERN);
        }
        1 => {
            // Old tree in a stone planter with benches around it.
            for i in -2..=2_i32 {
                for (x, z) in [(i, -2), (i, 2), (-2, i), (2, i)] {
                    w.set(x, 1, z, shaped(stone, Shape::LowSlab));
                }
            }
            w.fill(-1, 1, -1, 1, 1, 1, block_id::GRASS);
            let (log, leaves) = match pal.kind {
                VillagePaletteKind::Cherry => (CHERRY_LOG, CHERRY_LEAVES),
                VillagePaletteKind::Autumn => (BIRCH_LOG, AUTUMN_LEAVES_GOLD),
                VillagePaletteKind::Savanna => (ACACIA_LOG, ACACIA_LEAVES),
                VillagePaletteKind::Desert => (PALM_LOG, PALM_LEAVES),
                VillagePaletteKind::Alpine => (PINE_LOG, PINE_LEAVES),
                _ => (LOG, LEAVES),
            };
            for y in -2..=3_i32 {
                for z in -3..=3_i32 {
                    for x in -3..=3_i32 {
                        if x * x + z * z + y * y * 2 <= 11 {
                            w.set(x, y + 6, z, leaves);
                        }
                    }
                }
            }
            w.fill(0, 1, 0, 0, 6, 0, log);
        }
        2 => {
            // Tiered fountain.
            for i in -2..=2_i32 {
                for (x, z) in [(i, -2), (i, 2), (-2, i), (2, i)] {
                    w.set(x, 1, z, stone);
                }
            }
            w.fill(-1, 0, -1, 1, 0, 1, stone);
            w.fill(-1, 1, -1, 1, 1, 1, WATER);
            w.fill(0, 1, 0, 0, 3, 0, stone);
            w.set(0, 4, 0, AMBER_LANTERN);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                w.stairs(dx, 3, dz, stone, (-dx, -dz));
            }
        }
        _ => {
            // Bandstand.
            w.fill(-3, 0, -3, 3, 0, 3, OAK_PLANKS);
            for i in -3..=3_i32 {
                for (x, z) in [(i, -3), (i, 3), (-3, i), (3, i)] {
                    if i.abs() == 3 {
                        w.fill(x, 1, z, x, 4, z, pal.trim);
                    } else if i.abs() == 2 {
                        w.set(x, 1, z, FENCE);
                    }
                }
            }
            for i in -3..=3 {
                for (x, z) in [(i, -3), (i, 3), (-3, i), (3, i)] {
                    w.set(x, 4, z, pal.trim);
                }
            }
            let top = w.pyramid_roof(4, 5, pal.roof_main);
            w.set(0, top, 0, pal.roof_main);
            w.fill(0, 5, 0, 0, top - 1, 0, FENCE);
            w.set(0, 4, 0, AMBER_LANTERN);
        }
    }
}
