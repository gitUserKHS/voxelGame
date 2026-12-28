//! Moving life of the metropolis: cars that obey traffic lights, the monorail ring, river
//! boats, the ferris wheel and an airship. Purely visual and local to the player, except
//! that the player can ride the monorail and the wheel.

use crate::game::entities::{emit_part_fx, emit_segment, EntityVertex};
use crate::world::metro::{self, axis, gap_center, gap_start, gap_width, Axis, HALF, LOTS_PER_SIDE, STREET_Y};
use crate::world::terrain::hash64;
use crate::world::types::{DVec3, SEA_LEVEL};
use std::f64::consts::{PI, TAU};

const MAX_CARS: usize = 72;
const RANGE: f64 = 150.0;
const CAR_LENGTH: f64 = 3.7;
/// Seconds of one full traffic light cycle; each direction gets half.
const CYCLE: f64 = 18.0;
const YELLOW: f64 = 1.6;
const TRAIN_CARS: usize = 3;
const TRAIN_CAR_LENGTH: f64 = 9.4;
const TRAIN_SPEED: f64 = 17.0;
const DWELL: f64 = 9.0;
const BOATS: usize = 7;
pub const GONDOLAS: usize = 16;

/// A straight road: whether it runs along Z, and which gap it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Road {
    along_z: bool,
    gap: i32,
}

impl Road {
    fn wide(self) -> bool {
        metro::WIDE_GAPS.contains(&self.gap)
    }

    /// Whether cars may drive at `along` on this road (no river, no landmark site).
    fn open(self, along: f64) -> bool {
        let limit = f64::from(HALF) - 3.0;
        if along.abs() > limit {
            return false;
        }
        let across = gap_center(self.gap);
        let (x, z) = if self.along_z { (across, along) } else { (along, across) };
        let (x, z) = (x.floor() as i32, z.floor() as i32);
        if metro::site_at(x, z).is_some() {
            return false;
        }
        let river = metro::in_river_rows(z);
        !river || (self.along_z && self.wide())
    }

    /// Sideways offset of a lane; traffic keeps to the right.
    fn lane(self, dir: f64, inner: bool) -> f64 {
        let off = if !self.wide() { 1.0 } else if inner { 1.95 } else { 4.0 };
        // Facing +Z the right side is -X; facing +X it is +Z.
        if self.along_z { -dir * off } else { dir * off }
    }

    fn point(self, along: f64, across: f64) -> (f64, f64) {
        let c = gap_center(self.gap) + across;
        if self.along_z { (c, along) } else { (along, c) }
    }
}

#[derive(Clone, Copy, Debug)]
struct Car {
    road: Road,
    dir: f64,
    inner: bool,
    along: f64,
    speed: f64,
    yaw: f64,
    look: u32,
    /// Next junction and the road taken there (`None` = straight on).
    turn: Option<(i32, Road, f64, bool)>,
    /// The last junction decided on, so each is decided once.
    decided: i32,
    blocked: f32,
}

impl Car {
    fn pos(&self) -> (f64, f64) {
        self.road.point(self.along, self.road.lane(self.dir, self.inner))
    }

    fn heading(road: Road, dir: f64) -> f64 {
        match (road.along_z, dir > 0.0) {
            (true, true) => PI * 0.5,
            (true, false) => -PI * 0.5,
            (false, true) => 0.0,
            (false, false) => PI,
        }
    }
}

/// What the player sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ride {
    Train { train: usize, car: usize },
    Wheel(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrafficEvent {
    Horn(DVec3),
    TrainArrives(DVec3),
}

pub struct Traffic {
    cars: Vec<Car>,
    clock: f64,
    train_s: f64,
    train_speed: f64,
    dwell: f64,
    wheel: f64,
    rng: u64,
    filled: bool,
}

impl Default for Traffic {
    fn default() -> Self {
        Self { cars: Vec::new(), clock: 0.0, train_s: 0.0, train_speed: 0.0, dwell: DWELL, wheel: 0.0, rng: 0x51CA_7711, filled: false }
    }
}

/// `true` while traffic along Z may enter a junction.
fn green_z(t: f64) -> (bool, bool) {
    let p = t.rem_euclid(CYCLE);
    let half = CYCLE * 0.5;
    if p < half { (true, p > half - YELLOW) } else { (false, p > CYCLE - YELLOW) }
}

fn ring_side() -> f64 {
    gap_center(18) - gap_center(3)
}

/// Point on the monorail ring in city coordinates; `s` runs clockwise from the middle of
/// the north side.
fn ring_point(s: f64) -> (f64, f64) {
    let side = ring_side();
    let (lo, hi) = (gap_center(3), gap_center(18));
    let s = (s + side * 0.5).rem_euclid(side * 4.0);
    let (edge, t) = ((s / side) as i32, s % side);
    match edge {
        0 => (lo + t, lo),
        1 => (hi, lo + t),
        2 => (hi - t, hi),
        _ => (lo, hi - t),
    }
}

fn world(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(f64::from(metro::CENTER.x) + x, f64::from(STREET_Y) + y, f64::from(metro::CENTER.z) + z)
}

fn wrap_angle(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Traffic {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn car_count(&self) -> usize {
        self.cars.len()
    }

    fn rand(&mut self) -> f64 {
        self.rng = hash64(self.rng.wrapping_add(0x9E37_79B9));
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    fn spawn_car(&mut self, px: f64, pz: f64, near: f64) {
        let along_z = self.rand() < 0.5;
        // Boulevards carry most of the traffic.
        let gap = if self.rand() < 0.62 {
            metro::WIDE_GAPS[(self.rand() * 4.0) as usize % 4]
        } else {
            (self.rand() * f64::from(LOTS_PER_SIDE + 1)) as i32 % (LOTS_PER_SIDE + 1)
        };
        let road = Road { along_z, gap };
        let along = (if along_z { pz } else { px }) + (self.rand() * 2.0 - 1.0) * RANGE;
        let dir = if self.rand() < 0.5 { 1.0 } else { -1.0 };
        let inner = road.wide() && self.rand() < 0.5;
        let (x, z) = road.point(along, 0.0);
        let d = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
        // Never on a junction, never on top of another car.
        let a = along.floor() as i32;
        let on_lot = matches!(axis(a), Some(Axis::Lot(_, 2..=13)));
        if d < near || d > RANGE || !on_lot || !road.open(along)
            || self.cars.iter().any(|c| { let (cx, cz) = c.pos(); (cx - x).abs() + (cz - z).abs() < 9.0 })
        {
            return;
        }
        let look = (self.rand() * 4_000_000.0) as u32;
        self.cars.push(Car {
            road, dir, inner, along, speed: 6.0, yaw: Car::heading(road, dir), look, turn: None, decided: -1, blocked: 0.0,
        });
    }

    /// Picks what a car does at `junction`: straight on, or a turn onto the crossing road.
    fn choose(&mut self, car: &mut Car, junction: i32) {
        car.decided = junction;
        car.turn = None;
        let past = |road: Road, dir: f64, gap: i32| {
            let edge = if dir > 0.0 { gap_start(gap) + gap_width(gap) } else { gap_start(gap) - 1 };
            road.open(f64::from(edge - HALF) + 0.5 + dir * 4.0)
        };
        let straight = past(car.road, car.dir, junction);
        if straight && self.rand() < 0.72 {
            return;
        }
        let side = Road { along_z: !car.road.along_z, gap: junction };
        let first = if self.rand() < 0.5 { 1.0 } else { -1.0 };
        for dir in [first, -first] {
            if past(side, dir, car.road.gap) {
                let inner = side.wide() && self.rand() < 0.5;
                car.turn = Some((junction, side, dir, inner));
                return;
            }
        }
        if !straight {
            // Dead end: turn around on the spot at the junction.
            car.turn = Some((junction, car.road, -car.dir, car.inner));
        }
    }

    /// Advances everything around the player. `walkers` are people cars must not hit.
    pub fn update(&mut self, dt: f64, player: DVec3, walkers: &[DVec3]) -> Vec<TrafficEvent> {
        let mut events = Vec::new();
        self.clock += dt;
        self.wheel = (self.wheel + dt * 0.055).rem_euclid(TAU);
        self.update_trains(dt, &mut events);

        let (px, pz) = (player.x - f64::from(metro::CENTER.x), player.z - f64::from(metro::CENTER.z));
        self.cars.retain(|c| {
            let (x, z) = c.pos();
            (x - px).powi(2) + (z - pz).powi(2) < (RANGE + 25.0).powi(2) && c.blocked < 40.0
        });
        if px.abs() < f64::from(HALF) + RANGE && pz.abs() < f64::from(HALF) + RANGE {
            let tries = if self.filled { 3 } else { 500 };
            for _ in 0..tries {
                if self.cars.len() < MAX_CARS {
                    let near = if self.filled { 70.0 } else { 14.0 };
                    self.spawn_car(px, pz, near);
                }
            }
            self.filled = true;
        }

        let snapshot: Vec<(f64, f64, f64)> = self.cars.iter().map(|c| { let (x, z) = c.pos(); (x, z, c.yaw) }).collect();
        let mut cars = std::mem::take(&mut self.cars);
        for (i, car) in cars.iter_mut().enumerate() {
            let (x, z) = car.pos();
            let heading = Car::heading(car.road, car.dir);
            let (fx, fz) = (heading.cos(), heading.sin());
            // Distance to whatever is ahead in this lane.
            let mut free = 60.0_f64;
            for (j, &(ox, oz, _)) in snapshot.iter().enumerate() {
                if i == j { continue; }
                let ahead = (ox - x) * fx + (oz - z) * fz;
                let side = ((ox - x) * fz - (oz - z) * fx).abs();
                if ahead > 0.5 && side < 1.5 { free = free.min(ahead - CAR_LENGTH - 1.2); }
            }
            let mut person = false;
            if (player.y - 1.62 - f64::from(STREET_Y) - 1.0).abs() < 2.5 {
                let ahead = (px - x) * fx + (pz - z) * fz;
                let side = ((px - x) * fz - (pz - z) * fx).abs();
                if ahead > 0.0 && ahead < 14.0 && side < 1.7 { free = free.min(ahead - CAR_LENGTH * 0.5 - 2.0); person = true; }
            }
            for w in walkers {
                let (wx, wz) = (w.x - f64::from(metro::CENTER.x), w.z - f64::from(metro::CENTER.z));
                let ahead = (wx - x) * fx + (wz - z) * fz;
                let side = ((wx - x) * fz - (wz - z) * fx).abs();
                if ahead > 0.0 && ahead < 9.0 && side < 1.3 { free = free.min(ahead - CAR_LENGTH * 0.5 - 1.2); }
            }
            // Junction ahead: decide early, stop at the line on red.
            let cell = axis(car.along.floor() as i32);
            if let Some(Axis::Lot(c, _)) = cell {
                let junction = if car.dir > 0.0 { c + 1 } else { c };
                let edge = if car.dir > 0.0 { gap_start(junction) - HALF } else { gap_start(junction) + gap_width(junction) - HALF };
                let to_edge = (f64::from(edge) - car.along) * car.dir;
                if car.decided != junction { self.choose(car, junction); }
                let (z_go, yellow) = green_z(self.clock);
                let go = z_go == car.road.along_z && !(yellow && to_edge > 4.0);
                let line = to_edge - 1.6 - CAR_LENGTH * 0.5;
                if !go && line > -0.6 { free = free.min(line.max(0.0)); }
            } else {
                // Clear the junction, but do not decide the same one again on the way out.
                if let Some(Axis::Gap(g, _)) = cell { if car.turn.is_none_or(|t| t.0 != g) { car.decided = -1; } }
            }
            let top = if car.road.wide() { 12.5 } else { 8.0 };
            let cruise = if car.turn.is_some() && matches!(cell, Some(Axis::Gap(..))) { 4.5 } else { top };
            let want = if free <= 0.3 { 0.0 } else { (free * 1.25).min(cruise) };
            let rate = if want < car.speed { 16.0 } else { 4.5 };
            car.speed += (want - car.speed).clamp(-rate * dt, rate * dt);
            if car.speed < 0.05 && want <= 0.0 { car.speed = 0.0; }
            let before = car.blocked;
            car.blocked = if person && car.speed < 0.3 { car.blocked + dt as f32 } else if car.speed > 0.5 { 0.0 } else { car.blocked };
            if before < 1.8 && car.blocked >= 1.8 { events.push(TrafficEvent::Horn(world(x, 1.5, z))); }
            car.along += car.speed * car.dir * dt;
            if let Some((_, road, dir, inner)) = car.turn {
                // Cross onto the new lane where the two lanes meet.
                let pivot = if road == car.road { gap_center(car.turn.map_or(0, |t| t.0)) } else { gap_center(road.gap) + road.lane(dir, inner) };
                if (pivot - car.along) * car.dir <= 0.0 {
                    let (cx, cz) = car.road.point(pivot, car.road.lane(car.dir, car.inner));
                    let decided = if road == car.road { -1 } else { car.road.gap };
                    car.along = if road == car.road { pivot } else if road.along_z { cz } else { cx };
                    car.road = road;
                    car.dir = dir;
                    car.inner = inner;
                    car.turn = None;
                    car.decided = decided;
                }
            }
            let goal = Car::heading(car.road, car.dir);
            car.yaw += wrap_angle(goal - car.yaw) * (1.0 - (-dt * 6.5).exp());
        }
        cars.retain(|c| c.road.open(c.along) || matches!(axis(c.along.floor() as i32), Some(Axis::Gap(..))));
        self.cars = cars;
        events
    }

    fn update_trains(&mut self, dt: f64, events: &mut Vec<TrafficEvent>) {
        let side = ring_side();
        if self.dwell > 0.0 {
            self.dwell -= dt;
            self.train_speed = 0.0;
            return;
        }
        // All four trains sit a quarter ring apart, so they stop at the same moment.
        let next = (self.train_s / side).floor() * side + side;
        let left = next - self.train_s;
        let want = (2.0 * 3.2 * left).sqrt().min(TRAIN_SPEED).max(0.6);
        let before = self.train_s;
        self.train_speed += (want - self.train_speed).clamp(-9.0 * dt, 3.6 * dt);
        self.train_s += self.train_speed * dt;
        if next - before > 45.0 && next - self.train_s <= 45.0 {
            for train in 0..4 {
                let (x, z) = ring_point(self.train_s + train as f64 * side);
                events.push(TrafficEvent::TrainArrives(world(x, f64::from(metro::RAIL_Y), z)));
            }
        }
        if next - self.train_s < 0.05 {
            self.train_s = next.rem_euclid(side * 4.0);
            self.dwell = DWELL;
            self.train_speed = 0.0;
        }
    }

    pub fn train_stopped(&self) -> bool {
        self.dwell > 0.0
    }

    /// Floor centre and heading of one monorail car.
    fn train_car(&self, train: usize, car: usize) -> (DVec3, f64) {
        let s = self.train_s + train as f64 * ring_side() - (car as f64 - (TRAIN_CARS as f64 - 1.0) * 0.5) * TRAIN_CAR_LENGTH;
        let (ax, az) = ring_point(s - 3.0);
        let (bx, bz) = ring_point(s + 3.0);
        (world((ax + bx) * 0.5, f64::from(metro::RAIL_Y) + 1.0, (az + bz) * 0.5), (bz - az).atan2(bx - ax))
    }

    fn gondola(&self, index: usize) -> DVec3 {
        let ((hx, hy, hz), radius) = metro::wheel();
        let a = self.wheel + index as f64 / GONDOLAS as f64 * TAU;
        world(hx + a.cos() * radius, hy + a.sin() * radius - 2.2, hz)
    }

    /// Something the player can board from `feet`.
    pub fn boardable(&self, feet: DVec3) -> Option<Ride> {
        if self.train_stopped() {
            for train in 0..4 {
                for car in 0..TRAIN_CARS {
                    let (p, _) = self.train_car(train, car);
                    let d = feet - p;
                    if d.x * d.x + d.z * d.z < 6.0 * 6.0 && d.y.abs() < 3.0 { return Some(Ride::Train { train, car }); }
                }
            }
        }
        let low = (0..GONDOLAS).min_by(|a, b| self.gondola(*a).y.total_cmp(&self.gondola(*b).y))?;
        let d = feet - self.gondola(low);
        (d.x * d.x + d.z * d.z < 7.0 * 7.0 && d.y.abs() < 5.0).then_some(Ride::Wheel(low))
    }

    /// Where a rider's feet are, whether they may step off, and where that puts them.
    pub fn seat(&self, ride: Ride) -> (DVec3, Option<DVec3>) {
        match ride {
            Ride::Train { train, car } => {
                let (p, yaw) = self.train_car(train, car);
                // The platform lies on the outer side of the ring's right-hand edge.
                let exit = p + DVec3::new(-yaw.sin() * 3.4, 0.0, yaw.cos() * 3.4);
                (p + DVec3::new(0.0, 0.35, 0.0), self.train_stopped().then_some(DVec3::new(exit.x, f64::from(STREET_Y + metro::RAIL_Y), exit.z)))
            }
            Ride::Wheel(i) => {
                let p = self.gondola(i);
                let ground = f64::from(STREET_Y) + 1.0;
                (p, (p.y < ground + 5.0).then_some(DVec3::new(p.x, ground, p.z + 7.0)))
            }
        }
    }

    /// Appends all vehicles near `eye` to the entity mesh. `night` runs 0..1.
    pub fn emit(&self, eye: DVec3, seed: u64, night: f32, skip: Option<Ride>, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        for car in &self.cars {
            let (x, z) = car.pos();
            emit_car(world(x, 1.0, z), car, night, verts, indices);
        }
        let (cx, cz) = (eye.x - f64::from(metro::CENTER.x), eye.z - f64::from(metro::CENTER.z));
        self.emit_lights(cx, cz, verts, indices);
        for train in 0..4 {
            for car in 0..TRAIN_CARS {
                let (p, yaw) = self.train_car(train, car);
                if (p - eye).length() < 420.0 {
                    let riding = skip == Some(Ride::Train { train, car });
                    emit_train_car(p, yaw, car, night, riding, verts, indices);
                }
            }
        }
        self.emit_boats(eye, seed, night, verts, indices);
        self.emit_wheel(eye, night, verts, indices);
        self.emit_airship(night, verts, indices);
    }

    fn emit_lights(&self, cx: f64, cz: f64, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        let (z_go, yellow) = green_z(self.clock);
        let color = |go: bool| -> [f32; 4] {
            if !go { [1.0, 0.10, 0.08, 6.0] } else if yellow { [1.0, 0.66, 0.10, 6.0] } else { [0.14, 1.0, 0.42, 6.0] }
        };
        for gx in 0..=LOTS_PER_SIDE {
            for gz in 0..=LOTS_PER_SIDE {
                let wide = metro::WIDE_GAPS.contains(&gx) || metro::WIDE_GAPS.contains(&gz);
                let (x, z) = (gap_center(gx), gap_center(gz));
                if !wide || (x - cx).abs() > 95.0 || (z - cz).abs() > 95.0 { continue; }
                let (hx, hz) = (f64::from(gap_width(gx)) * 0.5 + 0.45, f64::from(gap_width(gz)) * 0.5 + 0.45);
                for (sx, sz, along_z) in [(-1.0, -1.0, true), (1.0, 1.0, true), (1.0, -1.0, false), (-1.0, 1.0, false)] {
                    let (lx, lz) = (x + sx * hx, z + sz * hz);
                    if metro::site_at(lx.floor() as i32, lz.floor() as i32).is_some() || metro::in_river_rows(lz.floor() as i32) { continue; }
                    let foot = world(lx, 1.0, lz);
                    let top = foot + DVec3::new(0.0, 4.2, 0.0);
                    emit_segment(foot, top, 0.14, [0.05, 0.055, 0.065, 0.0], verts, indices);
                    // The arm reaches over the lane this light controls.
                    let arm = if along_z { DVec3::new(-sx * 2.2, 0.0, 0.0) } else { DVec3::new(0.0, 0.0, -sz * 2.2) };
                    emit_segment(top, top + arm, 0.11, [0.05, 0.055, 0.065, 0.0], verts, indices);
                    let lamp = top + arm - DVec3::new(0.0, 0.35, 0.0);
                    cube(lamp, 0.34, [0.03, 0.03, 0.035, 0.0], verts, indices);
                    cube(lamp, 0.24, [0.03, 0.03, 0.035, 0.0], verts, indices);
                    let c = color(z_go == along_z);
                    let across = if along_z { DVec3::new(0.0, 0.0, 0.18) } else { DVec3::new(0.18, 0.0, 0.0) };
                    cube(lamp + across, 0.20, c, verts, indices);
                    cube(lamp - across, 0.20, c, verts, indices);
                }
            }
        }
    }

    fn emit_boats(&self, eye: DVec3, seed: u64, night: f32, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        let span = f64::from(HALF) * 2.0 + 240.0;
        for i in 0..BOATS {
            let h = hash64(seed ^ (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
            let speed = 3.2 + (h % 100) as f64 * 0.018;
            let x = (dir * self.clock * speed + (h >> 8 & 0xFFFF) as f64 / 65535.0 * span).rem_euclid(span) - span * 0.5;
            let lane = |x: f64| metro::river(seed, x).0 + dir * 5.0;
            let (z, ahead) = (lane(x), lane(x + dir * 4.0));
            let bob = (self.clock * 1.3 + i as f64 * 2.0).sin() * 0.06;
            let p = DVec3::new(f64::from(metro::CENTER.x) + x, f64::from(SEA_LEVEL) + 0.72 + bob, f64::from(metro::CENTER.z) + z);
            if (p - eye).length() > 340.0 { continue; }
            let yaw = (ahead - z).atan2(dir * 4.0) as f32;
            let o = [p.x as f32, p.y as f32, p.z as f32];
            let hull = [[0.80, 0.82, 0.84], [0.62, 0.12, 0.10], [0.08, 0.20, 0.38], [0.84, 0.60, 0.20]][(h >> 24) as usize % 4];
            let mut part = |c: [f32; 3], s: [f32; 3], col: [f32; 4]| emit_part_fx(verts, indices, o, yaw, c, [0.0; 3], s, 0.0, 0.0, 0.0, col);
            part([0.0, 0.15, 0.0], [8.4, 0.9, 2.9], [hull[0], hull[1], hull[2], 0.0]);
            part([4.6, 0.25, 0.0], [1.2, 0.7, 1.7], [hull[0], hull[1], hull[2], 0.0]);
            part([0.0, 0.64, 0.0], [8.0, 0.1, 2.5], [0.42, 0.27, 0.14, 0.0]);
            part([-0.8, 1.35, 0.0], [4.6, 1.3, 2.0], [0.86, 0.87, 0.88, 0.0]);
            part([-0.8, 1.45, 0.0], [4.7, 0.5, 2.06], [0.90, 0.72, 0.42, 0.25 + night * 3.2]);
            part([-0.8, 2.06, 0.0], [5.0, 0.14, 2.3], [0.92, 0.92, 0.92, 0.0]);
            for k in 0..5 {
                part([-2.8 + k as f32 * 1.0, 2.24, 0.0], [0.12, 0.12, 0.12], [1.0, 0.74, 0.34, 1.0 + night * 6.0]);
            }
            part([-3.9, 1.0, 0.0], [0.1, 0.9, 0.1], [0.3, 0.3, 0.32, 0.0]);
            // Foam at the bow and stern.
            part([4.4, -0.22, 0.0], [1.6, 0.06, 2.6], [0.86, 0.92, 0.95, 0.0]);
            part([-5.2, -0.24, 0.0], [2.4, 0.05, 2.2], [0.80, 0.88, 0.92, 0.0]);
        }
    }

    fn emit_wheel(&self, eye: DVec3, night: f32, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        let ((hx, hy, hz), radius) = metro::wheel();
        let hub = world(hx + 0.5, hy + 0.5, hz + 0.5);
        if (hub - eye).length() > 520.0 { return; }
        let glow = 0.6 + night * 6.5;
        let n = 32;
        let rim = |k: usize, r: f64, z: f64| {
            let a = self.wheel + k as f64 / f64::from(n) * TAU;
            hub + DVec3::new(a.cos() * r, a.sin() * r, z)
        };
        const NEON: [[f32; 3]; 4] = [[0.20, 0.85, 1.0], [1.0, 0.36, 0.72], [1.0, 0.76, 0.26], [0.50, 1.0, 0.46]];
        for k in 0..n as usize {
            // Colours chase around the rim at night.
            let c = NEON[((k as f64 / 4.0 + self.clock * 0.8) as usize) % 4];
            for z in [-1.4, 1.4] {
                emit_segment(rim(k, radius, z), rim(k + 1, radius, z), 0.26, [c[0], c[1], c[2], glow], verts, indices);
                if k % 2 == 0 {
                    emit_segment(hub + DVec3::new(0.0, 0.0, z), rim(k, radius, z), 0.13, [0.82, 0.84, 0.88, night * 0.5], verts, indices);
                }
            }
            if k % 2 == 0 {
                emit_segment(rim(k, radius, -1.4), rim(k, radius, 1.4), 0.12, [0.82, 0.84, 0.88, 0.0], verts, indices);
            }
        }
        emit_segment(hub - DVec3::new(0.0, 0.0, 2.4), hub + DVec3::new(0.0, 0.0, 2.4), 1.5, [1.0, 0.82, 0.42, night * 3.0], verts, indices);
        for i in 0..GONDOLAS {
            let p = self.gondola(i) + DVec3::new(0.5, 0.0, 0.5);
            let o = [p.x as f32, p.y as f32, p.z as f32];
            let c = NEON[i % 4];
            let mut part = |at: [f32; 3], s: [f32; 3], col: [f32; 4]| emit_part_fx(verts, indices, o, 0.0, at, [0.0; 3], s, 0.0, 0.0, 0.0, col);
            part([0.0, 0.05, 0.0], [2.0, 0.12, 1.9], [0.72, 0.74, 0.78, 0.0]);
            part([0.0, 0.45, 0.95], [2.0, 0.7, 0.08], [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8, 0.0]);
            part([0.0, 0.45, -0.95], [2.0, 0.7, 0.08], [c[0] * 0.8, c[1] * 0.8, c[2] * 0.8, 0.0]);
            for (x, z) in [(-0.95, -0.92), (0.95, -0.92), (-0.95, 0.92), (0.95, 0.92)] {
                part([x, 1.2, z], [0.08, 2.2, 0.08], [0.82, 0.84, 0.88, 0.0]);
            }
            part([0.0, 2.32, 0.0], [2.2, 0.14, 2.1], [c[0], c[1], c[2], night * 1.4]);
        }
    }

    fn emit_airship(&self, night: f32, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        let a = self.clock * 0.018;
        let p = world(a.cos() * 190.0, 226.0, a.sin() * 170.0);
        let yaw = (a.cos() * 170.0).atan2(-a.sin() * 190.0) as f32;
        let o = [p.x as f32, p.y as f32, p.z as f32];
        let mut part = |c: [f32; 3], s: [f32; 3], col: [f32; 4]| emit_part_fx(verts, indices, o, yaw, c, [0.0; 3], s, 0.0, 0.0, 0.0, col);
        let skin = [0.88, 0.86, 0.82, 0.0];
        for (len, wide) in [(24.0, 4.0), (19.0, 6.4), (13.0, 7.8)] {
            part([0.0, 0.0, 0.0], [len, wide, wide], skin);
        }
        part([0.0, 0.0, 0.0], [16.0, 1.0, 7.9], [0.90, 0.32, 0.18, night * 3.0]);
        part([-11.0, 0.0, 0.0], [3.2, 9.0, 0.5], [0.90, 0.32, 0.18, 0.0]);
        part([-11.0, 0.0, 0.0], [3.2, 0.5, 9.0], [0.90, 0.32, 0.18, 0.0]);
        part([1.0, -4.8, 0.0], [6.0, 1.7, 2.2], [0.30, 0.33, 0.38, 0.0]);
        part([1.0, -4.7, 0.0], [6.1, 0.6, 2.3], [1.0, 0.80, 0.46, 0.4 + night * 3.5]);
        let blink = if self.clock.rem_euclid(1.6) < 0.2 { 12.0 } else { 0.0 };
        part([0.0, 4.2, 0.0], [0.4, 0.4, 0.4], [1.0, 0.12, 0.10, blink]);
    }
}

fn cube(at: DVec3, size: f32, color: [f32; 4], verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    crate::game::effects::emit_cube([at.x as f32, at.y as f32, at.z as f32], size * 0.5, color, verts, indices);
}

fn emit_car(p: DVec3, car: &Car, night: f32, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    const PAINT: [[f32; 3]; 9] = [
        [0.80, 0.82, 0.84], [0.05, 0.055, 0.065], [0.42, 0.44, 0.47], [0.62, 0.06, 0.05], [0.06, 0.16, 0.48],
        [0.86, 0.87, 0.86], [0.92, 0.58, 0.06], [0.10, 0.36, 0.26], [0.84, 0.72, 0.52],
    ];
    let o = [p.x as f32, p.y as f32, p.z as f32];
    let yaw = car.yaw as f32;
    let kind = car.look % 10;
    let taxi = kind == 0;
    let c = if taxi { [0.95, 0.62, 0.05] } else { PAINT[(car.look / 10) as usize % PAINT.len()] };
    let body = [c[0], c[1], c[2], 0.0];
    let window = [0.05, 0.07, 0.10, 0.0];
    let mut part = |at: [f32; 3], s: [f32; 3], col: [f32; 4]| emit_part_fx(verts, indices, o, yaw, at, [0.0; 3], s, 0.0, 0.0, 0.0, col);
    let (len, tall) = match kind { 1 | 2 => (4.3, 1.75), 3 => (5.2, 2.35), _ => (3.7, 1.22) };
    part([0.0, 0.52, 0.0], [len, 0.56, 1.62], body);
    if kind == 3 {
        // Delivery truck: cab in front, box behind.
        part([-0.55, 1.55, 0.0], [len - 1.5, 1.70, 1.66], [0.88, 0.89, 0.90, 0.0]);
        part([len * 0.5 - 0.75, 1.15, 0.0], [1.3, 0.95, 1.56], body);
        part([len * 0.5 - 0.40, 1.28, 0.0], [0.68, 0.48, 1.60], window);
    } else if kind <= 2 && !taxi {
        part([-0.10, 1.22, 0.0], [len - 0.7, 0.92, 1.56], body);
        part([-0.06, 1.34, 0.0], [len - 0.62, 0.48, 1.60], window);
    } else {
        part([-0.18, 1.00, 0.0], [2.05, 0.46, 1.42], window);
        part([-0.18, tall, 0.0], [1.75, 0.10, 1.40], body);
        if taxi { part([-0.10, tall + 0.14, 0.0], [0.34, 0.18, 0.60], [1.0, 0.86, 0.42, 0.8 + night * 5.0]); }
    }
    for x in [-len * 0.31, len * 0.31] {
        for z in [-0.74, 0.74] {
            part([x, 0.30, z], [0.62, 0.60, 0.22], [0.025, 0.025, 0.028, 0.0]);
            part([x, 0.30, z * 1.02], [0.26, 0.26, 0.22], [0.55, 0.56, 0.58, 0.0]);
        }
    }
    let lamp = 0.35 + night * 9.0;
    let brake = if car.speed < 1.0 { 5.5 } else { 0.25 + night * 1.8 };
    for z in [-0.58, 0.58] {
        part([len * 0.5, 0.58, z], [0.06, 0.18, 0.32], [1.0, 0.93, 0.76, lamp]);
        part([-len * 0.5, 0.62, z], [0.06, 0.16, 0.32], [1.0, 0.07, 0.05, brake]);
    }
    if night > 0.2 {
        // Pools of light on the road ahead.
        for (d, s, k) in [(1.6, 1.4, 0.20), (3.2, 1.8, 0.11), (5.0, 2.2, 0.05)] {
            part([len * 0.5 + d, 0.025, 0.0], [1.7, 0.02, s], [1.0, 0.88, 0.66, k * night]);
        }
    }
}

fn emit_train_car(p: DVec3, yaw: f64, index: usize, night: f32, riding: bool, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let o = [p.x as f32, p.y as f32, p.z as f32];
    let mut part = |at: [f32; 3], s: [f32; 3], col: [f32; 4]| emit_part_fx(verts, indices, o, yaw as f32, at, [0.0; 3], s, 0.0, 0.0, 0.0, col);
    let shell = [0.88, 0.90, 0.92, 0.0];
    let trim = [0.05, 0.42, 0.72, 0.0];
    let len = TRAIN_CAR_LENGTH as f32 - 0.5;
    part([0.0, -0.15, 0.0], [len, 0.5, 2.5], trim);
    part([0.0, 0.16, 0.0], [len, 0.12, 2.6], [0.40, 0.42, 0.45, 0.0]);
    part([0.0, 2.75, 0.0], [len, 0.16, 2.6], shell);
    for z in [-1.27, 1.27] {
        part([0.0, 0.62, z], [len, 0.85, 0.10], shell);
        part([0.0, 0.98, z * 1.01], [len, 0.10, 0.10], [0.20, 0.80, 1.0, 0.3 + night * 4.0]);
        part([0.0, 2.52, z], [len, 0.34, 0.10], shell);
        for i in 0..6 {
            let x = -len * 0.5 + 0.05 + i as f32 * (len - 0.1) / 5.0;
            part([x, 1.7, z], [0.22, 1.35, 0.10], shell);
        }
        if !riding {
            // Lit windows from outside; riders look through open ones instead.
            part([0.0, 1.68, z * 0.985], [len - 0.2, 1.32, 0.05], [0.95, 0.80, 0.52, 0.12 + night * 2.6]);
        }
    }
    let ends: &[f32] = match index { 0 => &[1.0], i if i + 1 == TRAIN_CARS => &[-1.0], _ => &[] };
    for &e in ends {
        part([e * (len * 0.5 + 0.35), 0.75, 0.0], [0.8, 1.5, 2.3], shell);
        if !riding { part([e * (len * 0.5 + 0.12), 1.95, 0.0], [0.5, 1.1, 2.2], [0.04, 0.06, 0.09, 0.0]); }
        for z in [-0.8, 0.8] {
            let c = if e > 0.0 { [1.0, 0.94, 0.80, 2.0 + night * 9.0] } else { [1.0, 0.08, 0.06, 1.5 + night * 4.0] };
            part([e * (len * 0.5 + 0.76), 0.62, z], [0.06, 0.22, 0.4], c);
        }
    }
    if riding {
        part([0.0, 2.64, 0.0], [len - 1.0, 0.06, 0.3], [1.0, 0.92, 0.76, 1.2 + night * 2.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cars_stay_on_open_roads() {
        let mut traffic = Traffic::default();
        let player = world(30.0, 2.62, 60.0);
        let mut moved = 0.0;
        for step in 0..3600 {
            traffic.update(1.0 / 30.0, player, &[]);
            assert!(traffic.car_count() <= MAX_CARS);
            for car in &traffic.cars {
                let (x, z) = car.pos();
                let cell = (axis(x.floor() as i32), axis(z.floor() as i32));
                assert!(matches!(cell, (Some(Axis::Gap(..)), _) | (_, Some(Axis::Gap(..)))), "step {step}: {car:?} at {x} {z}");
                assert!(car.speed.is_finite() && car.speed >= 0.0);
                moved += car.speed;
            }
        }
        assert!(traffic.car_count() > 30, "{}", traffic.car_count());
        assert!(moved / 3600.0 / 40.0 > 1.5, "traffic is jammed: {moved}");
    }

    #[test]
    fn a_car_stops_for_the_player_and_honks() {
        let mut traffic = Traffic::default();
        let road = Road { along_z: false, gap: 8 };
        let lane = road.lane(1.0, false);
        let start = 40.0;
        assert!(road.open(start) && road.open(start + 12.0));
        let (x, z) = road.point(start + 10.0, lane);
        let player = world(x, 2.62, z);
        traffic.filled = true;
        traffic.cars.push(Car {
            road, dir: 1.0, inner: false, along: start, speed: 8.0, yaw: 0.0, look: 5, turn: None, decided: -1, blocked: 0.0,
        });
        let mut honked = false;
        for _ in 0..240 {
            honked |= traffic.update(1.0 / 60.0, player, &[]).iter().any(|e| matches!(e, TrafficEvent::Horn(_)));
            let along = traffic.cars[0].along;
            assert!(along < start + 10.0 - CAR_LENGTH * 0.5, "ran the player over at {along}");
        }
        assert!(honked);
    }

    #[test]
    fn the_monorail_stops_at_all_stations() {
        let mut traffic = Traffic::default();
        let mut stops = 0;
        let mut was = true;
        for _ in 0..60 * 240 {
            traffic.update_trains(1.0 / 60.0, &mut Vec::new());
            let now = traffic.train_stopped();
            if now && !was {
                stops += 1;
                let (p, _) = traffic.train_car(0, 1);
                let (x, z) = (p.x - f64::from(metro::CENTER.x), p.z - f64::from(metro::CENTER.z));
                assert!(x.abs() < 1.0 || z.abs() < 1.0, "stopped away from a platform: {x} {z}");
                assert!(traffic.boardable(DVec3::new(p.x, p.y, p.z)).is_some());
                let (_, exit) = traffic.seat(Ride::Train { train: 0, car: 1 });
                assert!(exit.is_some());
            }
            was = now;
        }
        assert!(stops >= 4, "{stops}");
    }
}
