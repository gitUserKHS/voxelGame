//! A mine's two lines share a junction at offset zero. The plank bed and
//! half-block sleepers are ordinary editable terrain, so a gap really stops a car.
use crate::world::block::{block_id::*, shape_of, BlockRegistry, Shape};
use crate::world::caves::{Cave, Kind, MAIN_TRACK, SIDE_TRACK};
use crate::world::types::{DVec3, IVec3};
use crate::world::world::{RaycastMode, World};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ParkedCart {
    mouth: IVec3,
    pub cross: bool,
    pub offset: f64,
    heading: i8,
}

fn limits(cross: bool) -> (f64, f64) {
    let span = if cross { SIDE_TRACK } else { MAIN_TRACK };
    (f64::from(*span.start() + 1), f64::from(*span.end() - 1))
}

pub fn nearby_mine(world: &World, p: DVec3) -> Option<Cave> {
    if world.dimension() != crate::world::dimension::DimensionId::Overworld {
        return None;
    }
    world
        .generator()
        .large_site(p.x.floor() as i32, p.z.floor() as i32)
        .filter(|c| c.kind == Kind::Mine && (p.y - f64::from(c.mouth.y) + 16.0).abs() < 52.0)
}

impl ParkedCart {
    pub fn at_mine(site: Cave, parked: &[Self]) -> Self {
        parked
            .iter()
            .find(|c| c.mouth == site.mouth)
            .copied()
            .unwrap_or(Self {
                mouth: site.mouth,
                cross: false,
                offset: -48.0,
                heading: 1,
            })
    }

    pub fn store(self, parked: &mut Vec<Self>) {
        if let Some(c) = parked.iter_mut().find(|c| c.mouth == self.mouth) {
            *c = self;
        } else {
            parked.push(self);
        }
    }

    pub fn valid(&self) -> bool {
        let (a, b) = limits(self.cross);
        (a..=b).contains(&self.offset) && matches!(self.heading, -1 | 1)
    }

    pub fn yaw(self, site: Cave) -> f64 {
        site.yaw()
            + if self.cross { FRAC_PI_2 } else { 0.0 }
            + if self.heading < 0 { PI } else { 0.0 }
    }

    pub fn position(self, site: Cave) -> DVec3 {
        let k = self.offset.floor() as i32;
        let a = node(site, self.cross, k);
        a + (node(site, self.cross, k + 1) - a) * (self.offset - f64::from(k))
    }

    pub fn on_track(self, world: &World, site: Cave) -> bool {
        let k = self.offset.round() as i32;
        let (p, half) = site.rail_bed(self.cross, k);
        intact(world, site, self.cross, k)
            && (1 + i32::from(half)..=3)
                .all(|dy| world.loaded_block(p.x, p.y + dy, p.z) == Some(AIR))
    }

    pub fn boardable(
        self,
        world: &World,
        site: Cave,
        eye: DVec3,
        look: DVec3,
        aimed: bool,
    ) -> bool {
        let d = self.position(site) + DVec3::new(0.0, 0.6, 0.0) - eye;
        let distance = d.length();
        if distance > 4.3 || !self.on_track(world, site) {
            return false;
        }
        if aimed && (d.dot(look) < 0.0 || d.cross(look).length() > 0.86) {
            return false;
        }
        world
            .raycast(
                eye,
                d.normalized(),
                (distance - 0.4).max(0.0),
                RaycastMode::SolidOnly,
            )
            .is_none()
    }
}

fn intact(world: &World, site: Cave, cross: bool, k: i32) -> bool {
    let (p, half) = site.rail_bed(cross, k);
    world.loaded_block(p.x, p.y, p.z) == Some(OAK_PLANKS)
        && (!half || world.loaded_block(p.x, p.y + 1, p.z) == Some(SHAPED))
}

fn node(site: Cave, cross: bool, k: i32) -> DVec3 {
    let (p, half) = site.rail_bed(cross, k);
    DVec3::new(
        p.x as f64 + 0.5,
        p.y as f64 + 1.39 + if half { 0.5 } else { 0.0 },
        p.z as f64 + 0.5,
    )
}

#[derive(Default, Clone, Copy)]
pub struct Controls {
    pub thrust: i8,
    pub steer: i8,
    pub brake: bool,
    /// Turn suggested by where the rider looks. Unlike `steer` it is not remembered.
    pub glance: i8,
}

/// How far a passenger's view turns with a car that turned by `turned`. A rider pushing toward
/// `push` who already looks into the bend ends up facing along the track, not past it.
pub fn view_turn(push: Option<f64>, travel: f64, turned: f64) -> f64 {
    let ahead = push.map_or(0.0, |p| wrapped(p - travel));
    if ahead * turned > 0.0 && ahead.abs() < 1.95 {
        turned - turned.signum() * turned.abs().min(ahead.abs())
    } else {
        turned
    }
}

#[derive(Clone, Copy)]
pub struct Ride {
    pub site: Cave,
    pub cart: ParkedCart,
    pub speed: f64,
    pub stopped: bool,
    turn: i8,
    /// Turn the car is rounding within `BEND` blocks of the junction.
    bend: Option<i8>,
    /// Left over from a turn chosen inside the bend; fades out.
    slip: (DVec3, f64),
}

/// Blocks before and after the junction over which a turn is rounded.
const BEND: f64 = 2.0;

/// Point on the rounded corner between two track points, and how far the heading has turned.
fn corner(a: DVec3, middle: DVec3, b: DVec3, u: f64) -> (DVec3, f64) {
    let v = 1.0 - u;
    (a * (v * v) + middle * (2.0 * u * v) + b * (u * u), u.atan2(v))
}

fn wrapped(a: f64) -> f64 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

impl Ride {
    pub fn board(site: Cave, cart: ParkedCart) -> Self {
        Self {
            site,
            cart,
            speed: 0.0,
            stopped: false,
            turn: 0,
            bend: None,
            slip: (DVec3::default(), 0.0),
        }
    }

    pub fn seat(self) -> DVec3 {
        self.pose().0 + DVec3::new(0.0, 0.23, 0.0)
    }

    /// Position and heading, following the curved rails while turning.
    pub fn pose(self) -> (DVec3, f64) {
        let c = self.cart;
        let (mut p, mut yaw) = (c.position(self.site), c.yaw(self.site));
        if let Some(turn) = self.bend.filter(|_| c.offset.abs() < BEND) {
            let side = if c.offset < 0.0 { -1.0 } else { 1.0 };
            let sign = f64::from(if c.cross { -turn } else { turn });
            let point = |cross, offset| ParkedCart { cross, offset, ..c }.position(self.site);
            let u = (BEND - c.offset.abs()) / (2.0 * BEND);
            let (at, angle) = corner(point(c.cross, side * BEND), node(self.site, false, 0), point(!c.cross, -side * sign * BEND), u);
            p = at;
            yaw += f64::from(turn) * angle;
        }
        (p + self.slip.0, yaw + self.slip.1)
    }

    /// Heading of the motion; `forward` tells a car at rest which way it is about to go.
    pub fn travel(self, forward: bool) -> f64 {
        let ahead = if self.speed.abs() > 0.05 { self.speed > 0.0 } else { forward };
        self.pose().1 + if ahead { 0.0 } else { PI }
    }

    /// Turns held keys into controls: the car rolls whichever way along the track is nearer to
    /// where the rider pushes, and takes the branch on the side they look or steer to.
    pub fn controls(self, view: f64, ahead: i8, side: i8, brake: bool) -> Controls {
        let push = view + if ahead < 0 { PI } else { 0.0 };
        let along = (push - self.pose().1).cos();
        let near = self.cart.offset.abs() < 9.0;
        let thrust = if ahead == 0 {
            0
        } else if along.abs() > 0.2 {
            along.signum() as i8
        } else if self.speed.abs() > 0.3 {
            // Looking straight out to the side keeps the car rolling.
            self.speed.signum() as i8
        } else if near {
            // From rest, go and fetch the branch.
            if self.cart.offset * f64::from(self.cart.heading) < 0.0 { 1 } else { -1 }
        } else {
            along.signum() as i8
        };
        let travel = self.travel(thrust >= 0);
        let mirrored = (view - travel).cos() < -0.2;
        let toward = wrapped(push - travel);
        let glance = if ahead != 0 && (0.6..1.8).contains(&toward.abs()) { toward.signum() as i8 } else { 0 };
        Controls { thrust, steer: if mirrored { -side } else { side }, brake, glance }
    }

    /// Accept a turn in the approach to the junction. Return the camera rotation,
    /// preserving how far the rider was looking away from the direction of travel.
    pub fn advance(&mut self, world: &World, input: Controls, dt: f64) -> f64 {
        let dt = dt.clamp(0.0, 0.1);
        let before = self.pose().1;
        let fade = (-7.0 * dt).exp();
        self.slip = (self.slip.0 * fade, self.slip.1 * fade);
        if self.cart.offset.abs() < 9.0 && input.steer != 0 {
            self.turn = input.steer.signum();
        } else if self.cart.offset.abs() >= 9.0 {
            self.turn = 0;
        }
        let old = self.cart;
        let height = |k| node(self.site, old.cross, k).y;
        let k = old.offset.round() as i32;
        let slope = (height(k - 1) - height(k + 1)) * 0.5 * f64::from(old.heading);
        if input.brake || input.thrust == 0 {
            let friction = if input.brake { 28.0 } else { 3.8 };
            self.speed -= self.speed.signum() * (friction * dt).min(self.speed.abs());
        } else {
            let force = if self.speed * f64::from(input.thrust) < 0.0 {
                19.0
            } else {
                10.0
            };
            self.speed = (self.speed + dt * (force * f64::from(input.thrust) + 5.0 * slope))
                .clamp(-12.0, 12.0);
        }
        self.stopped = false;
        // Substep short enough to inspect every sleeper in either direction.
        let steps = (self.speed.abs() * dt / 0.18).ceil().max(1.0) as i32;
        for _ in 0..steps {
            let mut next = self.cart;
            let delta = self.speed * f64::from(next.heading) * dt / f64::from(steps);
            next.offset += delta;
            if next.offset == 0.0 {
                // Never exactly on the junction: the sign tells which side the car is on.
                next.offset = 1e-9 * self.cart.offset.signum();
            }
            if self.cart.offset.abs() >= BEND {
                self.bend = None;
            } else if let Some(turn) = [self.turn, input.glance].into_iter().find(|&t| t != 0)
                .filter(|_| self.bend.is_none() && self.cart.offset * delta < 0.0)
            {
                let (p, yaw) = self.pose();
                self.bend = Some(turn);
                let (q, turned) = self.pose();
                self.slip = (self.slip.0 + p - q, self.slip.1 + wrapped(yaw - turned));
            }
            let mut crossed = None;
            if let Some(turn) = self.bend.filter(|_| self.cart.offset * next.offset <= 0.0 && delta != 0.0) {
                crossed = Some(-turn);
                let sign = if next.cross { -turn } else { turn };
                next.cross = !next.cross;
                next.heading *= sign;
                next.offset *= f64::from(sign);
            }
            let (a, b) = limits(next.cross);
            let mut front = next;
            front.offset += 0.62 * self.speed.signum() * f64::from(next.heading);
            if !(a..=b).contains(&next.offset)
                || !next.on_track(world, self.site)
                || !front.on_track(world, self.site)
            {
                self.speed = 0.0;
                self.stopped = true;
                break;
            }
            if crossed.is_some() {
                // Rolling back over the junction undoes the same turn.
                self.bend = crossed;
                self.turn = 0;
            }
            self.cart = next;
        }
        wrapped(self.pose().1 - before)
    }

    /// Stay underground when leaving. Search adjacent treads before falling back
    /// to the track itself, with two clear blocks over a solid landing.
    pub fn exit(self, world: &World, blocks: &BlockRegistry) -> Option<DVec3> {
        let (pos, yaw) = self.pose();
        for (side, along) in [
            (1., 0.),
            (-1., 0.),
            (1., 1.),
            (-1., 1.),
            (1., -1.),
            (-1., -1.),
            (0., 0.),
        ] {
            let x = (pos.x - yaw.sin() * side + yaw.cos() * along).floor() as i32;
            let z = (pos.z + yaw.cos() * side + yaw.sin() * along).floor() as i32;
            for y in (pos.y.floor() as i32 - 2..=pos.y.floor() as i32).rev() {
                let Some(b) = world.loaded_block(x, y, z) else {
                    continue;
                };
                if !blocks.get(b).collidable || b == MAGMA || b == AMBER_LANTERN {
                    continue;
                }
                let half = matches!(shape_of(b), Some((_, Shape::LowSlab)));
                let feet = y as f64 + if half { 0.5 } else { 1.0 };
                if (feet - pos.y).abs() < 1.3
                    && (1..=2).all(|d| world.loaded_block(x, y + d, z) == Some(AIR))
                {
                    return Some(DVec3::new(x as f64 + 0.5, feet + 0.02, z as f64 + 0.5));
                }
            }
        }
        None
    }
}

// Keep geometry on the same continuous grade used by the physics.
use super::entities::{emit_part_fx, emit_segment, EntityVertex};

pub fn emit(
    world: &World,
    eye: DVec3,
    parked: &[ParkedCart],
    ride: Option<Ride>,
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let Some(site) = nearby_mine(world, eye) else {
        return;
    };
    let cart = ParkedCart::at_mine(site, parked);
    let iron = [0.085, 0.105, 0.12, 0.12];
    let edge = [0.55, 0.59, 0.63, 0.12];
    let wood = [0.28, 0.105, 0.036, 0.1];
    for cross in [false, true] {
        let span = if cross { SIDE_TRACK } else { MAIN_TRACK };
        let yaw = site.yaw() + if cross { FRAC_PI_2 } else { 0.0 };
        let side = DVec3::new(-yaw.sin(), 0.0, yaw.cos());
        let mut previous = None;
        for k in span {
            let p = node(site, cross, k);
            if (p - eye).length() > 52.0 || !intact(world, site, cross, k) {
                previous = None;
                continue;
            }
            if let Some(last) = previous {
                for s in [-0.34, 0.34] {
                    let shift = side * s + DVec3::new(0.0, if cross { 0.008 } else { 0.0 }, 0.0);
                    emit_segment(last + shift, p + shift, 0.105, iron, verts, indices);
                    let cap = shift + DVec3::new(0.0, 0.055, 0.0);
                    emit_segment(last + cap, p + cap, 0.072, edge, verts, indices);
                }
            }
            previous = Some(p);
            if cross && k == 0 {
                continue;
            }
            let origin = [p.x as f32, p.y as f32, p.z as f32];
            emit_part_fx(
                verts,
                indices,
                origin,
                yaw as f32,
                [0., -0.23, 0.],
                [0.; 3],
                [0.23, 0.36, 1.12],
                0.,
                0.,
                0.,
                wood,
            );
            if (p - eye).length() < 20.0 {
                for s in [-0.48, 0.48] {
                    emit_part_fx(
                        verts,
                        indices,
                        origin,
                        yaw as f32,
                        [0., -0.038, s],
                        [0.; 3],
                        [0.105, 0.055, 0.09],
                        0.,
                        0.,
                        0.,
                        iron,
                    );
                }
            }
        }
    }
    // Curved rails link the two lines around the junction.
    if (node(site, false, 0) - eye).length() < 52.0
        && (-2..=2).all(|k| intact(world, site, false, k) && intact(world, site, true, k))
    {
        let point = |cross, offset| ParkedCart { mouth: site.mouth, cross, offset, heading: 1 }.position(site);
        for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let (from, to, middle) = (point(false, a * BEND), point(true, b * BEND), node(site, false, 0));
            for s in [-0.34, 0.34] {
                let rail = |i: i32| {
                    let u = f64::from(i) / 10.0;
                    let t = ((middle - from) * (1.0 - u) + (to - middle) * u).normalized();
                    corner(from, middle, to, u).0 + DVec3::new(-t.z, 0.0, t.x).normalized() * s
                };
                for i in 0..10 {
                    let (p, q) = (rail(i), rail(i + 1));
                    let low = DVec3::new(0.0, -0.004, 0.0);
                    emit_segment(p + low, q + low, 0.105, iron, verts, indices);
                    let cap = DVec3::new(0.0, 0.051, 0.0);
                    emit_segment(p + cap, q + cap, 0.072, edge, verts, indices);
                }
            }
        }
    }
    let ride = ride.filter(|r| r.site.mouth == site.mouth);
    let (p, yaw) = ride.map_or_else(|| (cart.position(site), cart.yaw(site)), Ride::pose);
    if (p - eye).length() > 52.0 || !intact(world, site, cart.cross, cart.offset.round() as i32) {
        return;
    }
    let k = cart.offset.round() as i32;
    let grade = (node(site, cart.cross, k + 1).y - node(site, cart.cross, k - 1).y)
        * 0.5
        * f64::from(cart.heading);
    let pitch = grade.atan() as f32;
    let yaw = yaw as f32;
    emit_cart(p, yaw, pitch, 0., 1., verts, indices);
}

/// The ore cart standing at `p`. `stretch` scales its length and `sway` tips it sideways.
pub fn emit_cart(
    p: DVec3,
    yaw: f32,
    pitch: f32,
    sway: f32,
    stretch: f32,
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
) {
    let iron = [0.085, 0.105, 0.12, 0.12];
    let edge = [0.55, 0.59, 0.63, 0.12];
    let wood = [0.28, 0.105, 0.036, 0.1];
    let brass = [0.79, 0.39, 0.07, 0.23];
    let origin = [p.x as f32, p.y as f32, p.z as f32];
    let mut part = |at: [f32; 3], size: [f32; 3], color| {
        let at = [at[0] * stretch, at[1], at[2]];
        let size = [size[0] * stretch, size[1], size[2]];
        emit_part_fx(
            verts, indices, origin, yaw, [0.; 3], at, size, pitch, sway, 0., color,
        )
    };
    // Open ore hopper with a timber lining, iron underframe, rim, axles and hubs.
    part([0., 0.38, 0.], [1.38, 0.16, 0.94], iron);
    part([0., 0.5, 0.], [1.18, 0.1, 0.81], wood);
    for s in [-1.0, 1.0] {
        part([0., 0.76, s * 0.46], [1.36, 0.57, 0.105], iron);
        part(
            [0., 0.76, s * 0.518],
            [1.21, 0.39, 0.03],
            [0.18, 0.23, 0.27, 0.18],
        );
        part([0., 1.06, s * 0.47], [1.55, 0.095, 0.14], edge);
        part([s * 0.65, 0.76, 0.], [0.11, 0.58, 0.95], iron);
        part([s * 0.71, 0.77, 0.], [0.045, 0.34, 0.75], wood);
        part([s * 0.705, 1.06, 0.], [0.14, 0.095, 0.9], edge);
        part([s * 0.735, 0.78, 0.], [0.06, 0.14, 0.29], brass);
        part([s * 0.45, 0.26, 0.], [0.1, 0.1, 1.03], iron);
        for z in [-1.0, 1.0] {
            part([s * 0.49, 0.76, z * 0.54], [0.083, 0.56, 0.048], brass);
            part([s * 0.45, 0.26, z * 0.365], [0.34, 0.35, 0.21], iron);
            part([s * 0.45, 0.26, z * 0.485], [0.22, 0.22, 0.05], edge);
            part([s * 0.45, 0.26, z * 0.52], [0.1, 0.1, 0.05], brass);
        }
    }
}
