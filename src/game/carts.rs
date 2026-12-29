//! Carts the player sets on their own rails. A cart keeps only a position and a velocity:
//! its place along the track is worked out from them, so rails can change under it, and
//! where the track ends it rolls on across the ground.

use super::player::{move_player_in_world, PlayerCollisionConfig};
use crate::world::block::{block_id, is_fluid, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::rail::{self, link, step, Form, Rail};
use crate::world::types::{BlockId, DVec3, IVec3, WORLD_COORD_LIMIT, WORLD_MIN_Y};
use crate::world::world::World;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Most carts one world keeps.
pub const MAX_CARTS: usize = 256;
/// Speed a booster brings a cart to, in blocks per second.
pub const BOOST_SPEED: f64 = 11.0;
const TOP_SPEED: f64 = 14.0;
/// Speed the rider reaches by pushing alone.
const PUSH_SPEED: f64 = 3.6;
const SLOPE_PULL: f64 = 7.0;
/// Carts closer than this touch.
const GAP: f64 = 0.98;
/// Carts farther from the player than this stand still.
const ACTIVE: f64 = 128.0;
const STEP: f64 = 0.02;
/// Seconds the body takes to swing into a new heading.
const TURN_TIME: f64 = 0.07;
/// Seconds a tapped side key is remembered before the junction.
const STEER_TIME: f64 = 1.2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cart {
    pub id: u32,
    pub dimension: DimensionId,
    pub pos: [f64; 3],
    #[serde(default)]
    pub vel: [f64; 3],
    #[serde(default)]
    pub yaw: f64,
    #[serde(skip)]
    pub pitch: f64,
    /// Rises with each blow and fades; the cart breaks at 1.
    #[serde(skip)]
    pub hurt: f32,
    #[serde(skip)]
    pub on_rail: bool,
    #[serde(skip)]
    rolled: bool,
    /// Cell, its piece and the way chosen through it, kept until the cart leaves the cell.
    #[serde(skip)]
    way: Option<(IVec3, Form, Form)>,
    /// Side asked for at the next junction (-1 left, 1 right) and how long it is remembered.
    #[serde(skip)]
    steer: (i8, f64),
    /// How far the drawn body, then the rider's view, still trail behind `yaw`; and the
    /// drawn tilt behind `pitch`.
    #[serde(skip)]
    trail: [f64; 3],
    /// How far it is still drawn from `pos` after swinging onto another track at rest.
    #[serde(skip)]
    slip: DVec3,
}

/// What the rider asks of the cart.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drive {
    /// Horizontal direction to push toward; zero to coast.
    pub push: DVec3,
    pub brake: bool,
    /// Side to take at junctions: -1 left, 1 right of the rider's view.
    pub steer: i8,
    /// The rider's right-hand direction.
    pub right: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CartEvent {
    /// Wheels crossed a rail joint at this speed.
    Joint(DVec3, f64),
    Bump(DVec3),
}

fn vec(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

fn floor_of(p: IVec3) -> DVec3 {
    DVec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5)
}

fn wrapped(a: f64) -> f64 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

struct Ground<'a> {
    world: &'a World,
    blocks: &'a BlockRegistry,
}

impl Ground<'_> {
    fn get(&self, p: IVec3) -> BlockId {
        self.world.loaded_block(p.x, p.y, p.z).unwrap_or(block_id::AIR)
    }
    fn loaded(&self, p: IVec3) -> bool {
        self.world.loaded_block(p.x, p.y, p.z).is_some()
    }
    fn solid(&self, p: IVec3) -> bool {
        self.blocks.get(self.get(p)).collidable
    }
    /// Rail cell whose surface is under `p`.
    fn rail_under(&self, p: DVec3) -> Option<(IVec3, Rail)> {
        let y = (p.y + 0.02).floor() as i32;
        [y, y - 1].into_iter().find_map(|y| {
            let cell = IVec3::new(p.x.floor() as i32, y, p.z.floor() as i32);
            let rail = Rail::from_id(self.get(cell))?;
            let (q, _) = rail.at(rail.project(p - floor_of(cell)));
            ((p.y - f64::from(y) - q.y).abs() < 0.32).then_some((cell, rail))
        })
    }
    /// Whether something stands where the cart, or the head of its rider, would go.
    fn blocked(&self, cell: IVec3, rail: Rail, ridden: bool) -> bool {
        let above = |dy| self.solid(IVec3::new(cell.x, cell.y + dy, cell.z));
        ridden && (above(1) || matches!(rail.form, Form::Rise(_)) && above(2))
    }
}

/// Adds a cart standing on the rail at `cell`. None if the piece is taken or the world is full.
pub fn set_on_rail(carts: &mut Vec<Cart>, dimension: DimensionId, cell: IVec3, rail: Rail, yaw: f64) -> Option<u32> {
    let (p, t) = rail.at(rail.length() * 0.5);
    let pos = floor_of(cell) + p;
    let near = |c: &Cart| c.dimension == dimension && (vec(c.pos) - pos).length() < GAP * 0.8;
    if carts.len() >= MAX_CARTS || carts.iter().any(near) {
        return None;
    }
    let id = carts.iter().map(|c| c.id).max().unwrap_or(0).wrapping_add(1);
    let along = t.z.atan2(t.x);
    let yaw = if wrapped(along - yaw).abs() > PI * 0.5 { wrapped(along + PI) } else { along };
    let mut cart = Cart {
        id, dimension, pos: [pos.x, pos.y, pos.z], vel: [0.0; 3], yaw, pitch: 0.0, hurt: 0.0, on_rail: true, rolled: false,
        way: None, steer: (0, 0.0), trail: [0.0; 3], slip: DVec3::default(),
    };
    cart.face(t);
    carts.push(cart);
    Some(id)
}

pub fn find(carts: &[Cart], id: u32) -> Option<&Cart> {
    carts.iter().find(|c| c.id == id)
}

pub fn sanitize(carts: &mut Vec<Cart>) {
    let mut seen = std::collections::HashSet::new();
    carts.retain(|c| {
        c.pos.iter().chain(&c.vel).chain([&c.yaw]).all(|v| v.is_finite())
            && c.pos.iter().all(|v| v.abs() <= WORLD_COORD_LIMIT)
            && seen.insert(c.id)
    });
    carts.truncate(MAX_CARTS);
}

impl Cart {
    pub fn position(&self) -> DVec3 {
        vec(self.pos)
    }
    pub fn velocity(&self) -> DVec3 {
        vec(self.vel)
    }
    pub fn speed(&self) -> f64 {
        self.velocity().length()
    }
    /// Where to draw it.
    pub fn drawn(&self) -> DVec3 {
        self.position() + self.slip
    }
    /// Heading of the motion as the rider sees it.
    pub fn travel(&self) -> f64 {
        let yaw = self.view_yaw();
        let v = self.velocity();
        yaw + if v.x * yaw.cos() + v.z * yaw.sin() < 0.0 { PI } else { 0.0 }
    }
    /// Feet of a rider sitting inside.
    pub fn seat(&self) -> DVec3 {
        self.drawn() - DVec3::new(0.0, 0.07, 0.0)
    }

    /// Heading and tilt to draw: they swing through a bend instead of snapping.
    pub fn body(&self) -> (f64, f64) {
        (self.yaw + self.trail[0], self.pitch + self.trail[2])
    }
    /// Heading that carries the rider's view along.
    pub fn view_yaw(&self) -> f64 {
        self.yaw + self.trail[0] + self.trail[1]
    }
    /// Side the rider asked for at the next junction.
    pub fn steering(&self) -> i8 {
        self.steer.0
    }

    fn ease(&mut self, yaw: f64, pitch: f64, h: f64) {
        let keep = (-h / TURN_TIME).exp();
        self.slip = self.slip * keep;
        let body = wrapped(self.trail[0] + yaw - self.yaw);
        self.trail[0] = body * keep;
        // The view follows the body, not the wheels, so a turn also starts softly.
        self.trail[1] = wrapped(self.trail[1] + body * (1.0 - keep)) * keep;
        self.trail[2] = (self.trail[2] + pitch - self.pitch) * keep;
    }

    /// Turns the body along `t`, keeping front and back.
    fn face(&mut self, t: DVec3) {
        let along = t.z.atan2(t.x);
        let front = wrapped(along - self.yaw).abs() <= PI * 0.5;
        self.yaw = if front { along } else { wrapped(along + PI) };
        self.pitch = if front { t.y.asin() } else { -t.y.asin() };
    }

    /// Distance along a ray to the body.
    pub fn hit(&self, eye: DVec3, dir: DVec3, reach: f64) -> Option<f64> {
        let c = self.position() + DVec3::new(0.0, 0.6, 0.0) - eye;
        let (mut near, mut far) = (0.0_f64, reach);
        for (o, d, half) in [(c.x, dir.x, 0.56), (c.y, dir.y, 0.55), (c.z, dir.z, 0.56)] {
            if d.abs() < 1e-9 {
                if o.abs() > half { return None; }
                continue;
            }
            let (a, b) = ((o - half) / d, (o + half) / d);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }

    /// Sets the cart rolling away from someone walking into it at `walk`.
    pub fn shove(&mut self, walk: DVec3) {
        let v = self.velocity();
        let speed = walk.length();
        if speed < 0.2 { return; }
        let dir = walk * (1.0 / speed);
        let lack = speed * 1.15 - v.dot(dir);
        if lack > 0.0 {
            let v = v + dir * lack;
            self.vel = [v.x, v.y, v.z];
        }
    }

    fn advance(&mut self, ground: &Ground, drive: Option<Drive>, h: f64, events: &mut Vec<CartEvent>) {
        let p = self.position();
        let cell = IVec3::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if !ground.loaded(cell) { return; }
        self.steer.1 -= h;
        if let Some(side) = drive.map(|d| d.steer).filter(|&s| s != 0) {
            self.steer = (side, STEER_TIME);
        } else if self.steer.1 <= 0.0 {
            self.steer = (0, 0.0);
        }
        let (yaw, pitch) = (self.yaw, self.pitch);
        match ground.rail_under(p).filter(|_| self.vel[1] < 4.0 || self.on_rail) {
            Some((cell, rail)) => self.roll(ground, cell, rail, drive, h, events),
            None => self.slide(ground, drive, h, events),
        }
        self.ease(yaw, pitch, h);
    }

    fn roll(&mut self, ground: &Ground, mut cell: IVec3, rail: Rail, drive: Option<Drive>, h: f64, events: &mut Vec<CartEvent>) {
        let v = self.velocity();
        let mut path = match self.way {
            Some((at, piece, form)) if at == cell && piece == rail.form => Rail { form, ..rail },
            _ => crossing(rail, v),
        };
        let mut s = path.project(self.position() - floor_of(cell));
        let (_, mut t) = path.at(s);
        let along = v.dot(t);
        let mut signed = along;
        self.on_rail = true;

        let ridden = drive.is_some();
        let drive = drive.unwrap_or_default();
        let mut wish = 0.0;
        if drive.push.length() > 0.1 {
            let get = |q: IVec3| ground.get(q);
            if along.abs() < 0.3 {
                if let Some(over) = branch(&get, cell, path, s, drive.push) {
                    // Standing on a junction: swing onto the track the rider looks along.
                    let old = path.at(s).0;
                    path = over;
                    s = path.project(old);
                    let (new, tangent) = path.at(s);
                    self.slip = self.slip + old - new;
                    (t, signed) = (tangent, 0.0);
                }
            }
            // Measured against the rider's view, which trails the wheels through a bend.
            let yaw = self.view_yaw();
            let front = if t.x * self.yaw.cos() + t.z * self.yaw.sin() < 0.0 { -1.0 } else { 1.0 };
            let ahead = (drive.push.z.atan2(drive.push.x) - yaw).cos() * front;
            // Looking straight out to the side keeps the cart rolling, or sends it to a branch there.
            wish = if ahead.abs() > 0.2 { ahead.signum() }
                else if signed.abs() > 0.3 { signed.signum() }
                else { lead(&get, cell, path, drive.push).unwrap_or(if ahead < 0.0 { -1.0 } else { 1.0 }) };
        }
        let against = wish * signed < 0.0;
        let holding = rail.booster && !rail.on;
        if !holding {
            signed -= SLOPE_PULL * t.y * h;
        }
        if wish != 0.0 && signed * wish < if holding { 1.5 } else { PUSH_SPEED } {
            // Pushing alone climbs a slope, slowly. Turning back is quick.
            signed += wish * (if against { 14.0 } else if t.y * wish > 0.0 { SLOPE_PULL * t.y.abs() + 3.0 } else { 5.0 }) * h;
        } else if holding {
            signed -= signed.signum() * (34.0 * h).min(signed.abs());
        }
        if rail.booster && rail.on && !against {
            if signed.abs() > 0.04 {
                if signed.abs() < BOOST_SPEED {
                    signed = signed.signum() * (signed.abs() + 15.0 * h).min(BOOST_SPEED);
                }
            } else {
                // A cart resting against a block is sent the other way.
                let wall = |i: usize| {
                    let e = path.ends()[i];
                    !e.up && link(&|q| ground.get(q), cell, e).is_none() && ground.solid(step(cell, e.dir, 0))
                };
                signed = match (wall(0), wall(1)) {
                    (true, false) => 0.5,
                    (false, true) => -0.5,
                    _ => signed,
                };
            }
        }
        if drive.brake {
            signed -= signed.signum() * (22.0 * h).min(signed.abs());
        }
        let drag = if ridden { 0.07 } else { 0.22 };
        signed *= (-drag * h).exp();
        if signed.abs() < 0.03 && t.y.abs() < 0.1 && wish == 0.0 { signed = 0.0; }
        let mut way = if signed < 0.0 { -1.0 } else { 1.0 };
        let mut speed = signed.abs().min(TOP_SPEED);

        let mut left = speed * h;
        let mut stopped = false;
        for _ in 0..8 {
            if left <= 0.0 { break; }
            let length = path.length();
            let exit = path.ends()[usize::from(way > 0.0)];
            let onward = self.enter(ground, cell, exit, ridden, drive);
            let mut room = if way > 0.0 { length - s } else { s };
            if matches!(onward, Onward::Wall) {
                // Stop in the middle of the last piece, with the nose against the block.
                room = (room - length * 0.5).max(0.0);
            }
            if left < room {
                s += left * way;
                break;
            }
            s += room * way;
            left -= room;
            match onward {
                Onward::Rail(q, over, from, dir, steered) => {
                    self.rolled = true;
                    if steered { self.steer = (0, 0.0); }
                    (cell, path, s, way) = (q, over, from, dir);
                }
                Onward::Wall => { stopped = true; break; }
                Onward::Wait => break,
                Onward::Open => {
                    // Off the end: carry on through the air or along the ground.
                    let (q, t) = path.at(s);
                    let t = t * way;
                    let at = floor_of(cell) + q + DVec3::new(t.x, 0.0, t.z).normalized() * 0.02 + DVec3::new(0.0, 0.005, 0.0);
                    self.pos = [at.x, at.y, at.z];
                    let v = t * speed;
                    self.vel = [v.x, v.y, v.z];
                    self.on_rail = false;
                    return;
                }
            }
        }
        if stopped {
            if speed > 2.5 {
                events.push(CartEvent::Bump(self.position()));
                speed *= 0.22;
                way = -way;
            } else {
                speed = 0.0;
            }
        }
        let (q, t) = path.at(s.clamp(1e-3, path.length() - 1e-3));
        let at = floor_of(cell) + q;
        self.pos = [at.x, at.y, at.z];
        let v = t * (speed * way);
        self.vel = [v.x, v.y, v.z];
        self.way = Rail::from_id(ground.get(cell)).map(|r| (cell, r.form, path.form));
        self.face(t);
        if std::mem::take(&mut self.rolled) {
            events.push(CartEvent::Joint(at, speed));
        }
    }

    /// What lies past the end of a piece.
    fn enter(&self, ground: &Ground, cell: IVec3, exit: rail::End, ridden: bool, drive: Drive) -> Onward {
        let get = |q: IVec3| ground.get(q);
        let next = step(cell, exit.dir, i32::from(exit.up));
        if !ground.loaded(next) { return Onward::Wait; }
        let linked = link(&get, cell, exit);
        let q = linked.map_or(next, |l| l.0);
        if let Some(rail) = Rail::from_id(get(q)) {
            // A slope can only be entered by its ends; level pieces are also met from the side.
            if ground.blocked(q, rail, ridden) || linked.is_none() && matches!(rail.form, Form::Rise(_)) { return Onward::Wall; }
            // Left and right are the rider's, whichever way the cart rolls under them.
            let (x, z) = rail::DIRS[usize::from((exit.dir + 1) % 4)];
            let side = DVec3::new(f64::from(x), 0.0, f64::from(z));
            let mirrored = drive.right.dot(side) < -0.2;
            let steer = match self.steer.0 {
                // No key pressed: pushing while looking down a branch takes it.
                0 if drive.push.dot(side).abs() > 0.57 && drive.push.dot(rail::vector(exit.dir)) > -0.25 => {
                    drive.push.dot(side).signum() as i8
                }
                s if mirrored => -s,
                s => s,
            };
            let entry = rail::opposite(exit.dir);
            let (form, steered) = rail::route(&get, q, rail, entry, steer);
            let over = Rail { form, ..rail };
            return if over.ends()[0].dir == entry {
                Onward::Rail(q, over, 0.0, 1.0, steered)
            } else {
                Onward::Rail(q, over, over.length(), -1.0, steered)
            };
        }
        if ground.solid(next) { Onward::Wall } else { Onward::Open }
    }

    fn slide(&mut self, ground: &Ground, drive: Option<Drive>, h: f64, events: &mut Vec<CartEvent>) {
        self.on_rail = false;
        self.way = None;
        let cfg = PlayerCollisionConfig { half_width: 0.42, height: 0.75, eye_height: 0.0, ..Default::default() };
        let mut v = self.velocity();
        let p = self.position();
        let wet = is_fluid(ground.get(IVec3::new(p.x.floor() as i32, (p.y + 0.2).floor() as i32, p.z.floor() as i32)));
        v.y = (v.y - 22.0 * h).max(if wet { -2.0 } else { -40.0 });
        let moved = move_player_in_world(ground.world, ground.blocks, p, v * h, &cfg);
        let grounded = moved.hit_y && v.y < 0.0;
        if (moved.hit_x || moved.hit_z) && v.length() > 3.0 {
            events.push(CartEvent::Bump(p));
        }
        if moved.hit_x { v.x = 0.0; }
        if moved.hit_z { v.z = 0.0; }
        if moved.hit_y { v.y = 0.0; }
        if grounded || wet {
            let brake = drive.is_some_and(|d| d.brake);
            let k = (-(if brake { 9.0 } else { 3.4 }) * h).exp();
            v.x *= k;
            v.z *= k;
        }
        let at = moved.eye_position;
        self.pos = [at.x, at.y, at.z];
        self.vel = [v.x, v.y, v.z];
        self.pitch *= (-10.0 * h).exp();
    }
}

enum Onward {
    /// Cell, the path taken through it, distance along that path, direction, and whether the
    /// rider's steering chose it.
    Rail(IVec3, Rail, f64, f64, bool),
    Wall,
    /// Not loaded yet.
    Wait,
    Open,
}

/// Side of a cell a rider pushes toward, if they do so clearly.
fn aim(push: DVec3) -> Option<u8> {
    let dir = rail::facing(push.z.atan2(push.x));
    (push.dot(rail::vector(dir)) > 0.8).then_some(dir)
}

/// The way from where a cart stands on `path` onto another track meeting in the same cell.
fn branch(get: &impl Fn(IVec3) -> BlockId, cell: IVec3, path: Rail, s: f64, push: DVec3) -> Option<Rail> {
    let dir = aim(push)?;
    let ends = path.ends();
    if path.booster || matches!(path.form, Form::Rise(_)) || ends.iter().any(|e| e.dir == dir) || !rail::arms(get, cell)[usize::from(dir)] {
        return None;
    }
    let from = ends[usize::from(s > path.length() * 0.5)].dir;
    Some(Rail { form: rail::between(from, dir), ..path })
}

/// Direction along `path` that reaches a track leading where the rider looks.
fn lead(get: &impl Fn(IVec3) -> BlockId, cell: IVec3, path: Rail, push: DVec3) -> Option<f64> {
    let dir = aim(push)?;
    let way = |i: usize| if i == 1 { 1.0 } else { -1.0 };
    if let Some(i) = path.ends().iter().position(|e| e.dir == dir) {
        return Some(way(i));
    }
    let far = |i: usize| {
        let (mut at, mut exit) = (cell, path.ends()[i]);
        (1..=6).find(|_| {
            let Some((q, back)) = link(get, at, exit) else { return false };
            let Some(rail) = Rail::from_id(get(q)) else { return false };
            (at, exit) = (q, rail.ends()[1 - back]);
            !rail.booster && !matches!(rail.form, Form::Rise(_)) && rail::arms(get, q)[usize::from(dir)]
        })
    };
    [0, 1].into_iter().filter_map(|i| Some((far(i)?, way(i)))).min_by_key(|f| f.0).map(|f| f.1)
}

/// The path a cart moving at `v` takes: a level piece met side-on is simply crossed.
fn crossing(rail: Rail, v: DVec3) -> Rail {
    if let Form::Flat(axis) = rail.form {
        let (along, across) = if axis == 0 { (v.x.abs(), v.z.abs()) } else { (v.z.abs(), v.x.abs()) };
        if across > 0.6 && along < across * 0.3 {
            return Rail { form: Form::Flat(1 - axis), ..rail };
        }
    }
    rail
}

/// Moves every nearby cart of `dimension`. `rider` is the cart the player sits in.
#[allow(clippy::too_many_arguments)]
pub fn update(carts: &mut Vec<Cart>, world: &World, blocks: &BlockRegistry, dimension: DimensionId, around: DVec3,
    rider: Option<(u32, Drive)>, dt: f64) -> Vec<CartEvent>
{
    let mut events = Vec::new();
    let ground = Ground { world, blocks };
    let active: Vec<usize> = (0..carts.len())
        .filter(|&i| carts[i].dimension == dimension && (carts[i].position() - around).length() < ACTIVE).collect();
    if active.is_empty() { return events; }
    let dt = dt.clamp(0.0, 0.1);
    let steps = (dt / STEP).ceil().max(1.0);
    let h = dt / steps;
    for _ in 0..steps as usize {
        for &i in &active {
            let id = carts[i].id;
            let drive = rider.filter(|r| r.0 == id).map(|r| r.1);
            carts[i].advance(&ground, drive, h, &mut events);
        }
        for (n, &i) in active.iter().enumerate() {
            for &j in &active[n + 1..] {
                let d = carts[j].position() - carts[i].position();
                let gap = d.length();
                if !(1e-6..GAP).contains(&gap) { continue; }
                let d = d * (1.0 / gap);
                let (a, b) = (carts[i].velocity(), carts[j].velocity());
                // Equal carts share their speed when they meet, then drift apart.
                let closing = (a - b).dot(d).max(0.0) * 0.55 + (GAP - gap) * 4.0 * h * 10.0;
                let (a, b) = (a - d * closing, b + d * closing);
                carts[i].vel = [a.x, a.y, a.z];
                carts[j].vel = [b.x, b.y, b.z];
            }
        }
    }
    for &i in &active {
        carts[i].hurt = (carts[i].hurt - dt as f32 * 0.35).max(0.0);
    }
    carts.retain(|c| c.pos[1] > f64::from(WORLD_MIN_Y) - 24.0);
    events
}

/// A free place to stand beside a cart: feet position with room for a body over solid ground.
pub fn step_out(world: &World, blocks: &BlockRegistry, pos: DVec3, yaw: f64) -> Option<DVec3> {
    let ground = Ground { world, blocks };
    let base = (pos.y + 0.02).floor() as i32;
    for (side, along) in [(1.0, 0.0), (-1.0, 0.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (0.0, 1.5), (0.0, -1.5), (0.0, 0.0)] {
        let x = (pos.x - yaw.sin() * side * 1.1 + yaw.cos() * along).floor() as i32;
        let z = (pos.z + yaw.cos() * side * 1.1 + yaw.sin() * along).floor() as i32;
        for y in [base, base + 1, base - 1, base - 2] {
            let at = IVec3::new(x, y, z);
            let free = |dy: i32| {
                let q = IVec3::new(x, y + dy, z);
                ground.loaded(q) && !ground.solid(q) && !crate::world::block::is_lava(ground.get(q))
            };
            let below = IVec3::new(x, y - 1, z);
            if free(0) && free(1) && ground.solid(below) && ground.get(below) != block_id::MAGMA {
                return Some(floor_of(at) + DVec3::new(0.0, 0.02, 0.0));
            }
        }
    }
    None
}
