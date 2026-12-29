//! Rails the player lays by hand: the shape stored in each block id, how neighbouring
//! pieces join, and the path a cart follows through a cell.

use super::block::{block_id, BlockRegistry};
use super::types::{BlockId, DVec3, IVec3};
use std::f64::consts::{FRAC_PI_2, SQRT_2};

/// Clockwise from +X, the turning order of every direction index here.
pub const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Boosters pass a signal this far along the track.
pub const BOOST_REACH: u8 = 8;
const FLAT: BlockId = 0;
const RISE: BlockId = 2;
const CURVE: BlockId = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Level along X (0) or Z (1).
    Flat(u8),
    /// Climbs one block toward a direction.
    Rise(u8),
    /// Joins a direction and the next one clockwise.
    Curve(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub dir: u8,
    pub up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rail {
    pub form: Form,
    pub booster: bool,
    pub on: bool,
}

#[inline]
pub const fn is_rail(id: BlockId) -> bool {
    id >= block_id::RAIL && id < block_id::BOOSTER_RAIL + 12
}

#[inline]
pub const fn is_booster(id: BlockId) -> bool {
    id >= block_id::BOOSTER_RAIL && id < block_id::BOOSTER_RAIL + 12
}

pub const fn opposite(dir: u8) -> u8 {
    (dir + 2) % 4
}

pub fn vector(dir: u8) -> DVec3 {
    let (x, z) = DIRS[usize::from(dir % 4)];
    DVec3::new(f64::from(x), 0.0, f64::from(z))
}

pub fn step(p: IVec3, dir: u8, dy: i32) -> IVec3 {
    let (x, z) = DIRS[usize::from(dir % 4)];
    IVec3::new(p.x + x, p.y + dy, p.z + z)
}

/// The direction index closest to a view yaw.
pub fn facing(yaw: f64) -> u8 {
    (yaw / FRAC_PI_2).round().rem_euclid(4.0) as u8
}

/// The form that serves both ends, or one end alone.
fn joined(a: End, b: Option<End>, curves: bool) -> Option<Form> {
    let straight = |e: End| if e.up { Form::Rise(e.dir) } else { Form::Flat(e.dir % 2) };
    let Some(b) = b else { return Some(straight(a)) };
    if b.dir == opposite(a.dir) {
        return match (a.up, b.up) {
            (true, true) => None,
            (false, true) => Some(straight(b)),
            _ => Some(straight(a)),
        };
    }
    if !curves || a.up || b.up || a.dir == b.dir {
        return None;
    }
    Some(Form::Curve(if (a.dir + 1) % 4 == b.dir { a.dir } else { b.dir }))
}

impl Rail {
    pub const fn plain(form: Form) -> Self {
        Self { form, booster: false, on: false }
    }

    pub fn from_id(id: BlockId) -> Option<Self> {
        if !is_rail(id) {
            return None;
        }
        let booster = is_booster(id);
        let (code, on) = if booster {
            let n = id - block_id::BOOSTER_RAIL;
            (n % 6, n >= 6)
        } else {
            (id - block_id::RAIL, false)
        };
        let form = match code {
            0..RISE => Form::Flat(code as u8),
            RISE..CURVE => Form::Rise((code - RISE) as u8),
            _ => Form::Curve((code - CURVE) as u8),
        };
        Some(Self { form, booster, on })
    }

    pub fn id(self) -> BlockId {
        let code = match self.form {
            Form::Flat(a) => FLAT + BlockId::from(a % 2),
            Form::Rise(d) => RISE + BlockId::from(d % 4),
            Form::Curve(k) => CURVE + BlockId::from(k % 4),
        };
        if self.booster {
            block_id::BOOSTER_RAIL + code.min(5) + if self.on { 6 } else { 0 }
        } else {
            block_id::RAIL + code
        }
    }

    pub fn ends(self) -> [End; 2] {
        let flat = |dir| End { dir: dir % 4, up: false };
        match self.form {
            Form::Flat(a) => [flat(a + 2), flat(a)],
            Form::Rise(d) => [flat(d + 2), End { dir: d, up: true }],
            Form::Curve(k) => [flat(k), flat(k + 1)],
        }
    }

    /// The same piece after every direction index went through `f` (a turn or a mirror).
    pub fn map(self, f: impl Fn(u8) -> u8) -> Self {
        let [a, b] = self.ends().map(|e| End { dir: f(e.dir) % 4, ..e });
        Self { form: joined(a, Some(b), true).unwrap_or(self.form), ..self }
    }

    pub fn length(self) -> f64 {
        match self.form {
            Form::Flat(_) => 1.0,
            Form::Rise(_) => SQRT_2,
            Form::Curve(_) => FRAC_PI_2 * 0.5,
        }
    }

    /// Point (from the middle of the cell floor) and unit tangent `s` along the piece,
    /// measured from its first end.
    pub fn at(self, s: f64) -> (DVec3, DVec3) {
        if let Form::Curve(k) = self.form {
            let (a, b) = (vector(k), vector(k + 1));
            let (sin, cos) = (s / 0.5).sin_cos();
            return ((a + b) * 0.5 - b * (0.5 * cos) - a * (0.5 * sin), b * sin - a * cos);
        }
        let point = |e: End| vector(e.dir) * 0.5 + DVec3::new(0.0, f64::from(u8::from(e.up)), 0.0);
        let [a, b] = self.ends().map(point);
        let t = (b - a) * (1.0 / self.length());
        (a + t * s, t)
    }

    /// Distance along the piece closest to a point given from the middle of the cell floor.
    pub fn project(self, p: DVec3) -> f64 {
        let s = if let Form::Curve(k) = self.form {
            let v = (vector(k) + vector(k + 1)) * 0.5 - p;
            v.dot(vector(k)).atan2(v.dot(vector(k + 1))) * 0.5
        } else {
            let (a, t) = self.at(0.0);
            (p - a).dot(t)
        };
        s.clamp(0.0, self.length())
    }
}

/// Rail reached through `end` of the piece at `p`, with the index of its end that points back.
pub fn link(get: &impl Fn(IVec3) -> BlockId, p: IVec3, end: End) -> Option<(IVec3, usize)> {
    let back = opposite(end.dir);
    let meet = |dy: i32, up: bool| {
        let q = step(p, end.dir, dy);
        let ends = Rail::from_id(get(q))?.ends();
        ends.iter().position(|e| e.dir == back && e.up == up).map(|i| (q, i))
    };
    if end.up { meet(1, false) } else { meet(0, false).or_else(|| meet(-1, true)) }
}

/// The piece at `q` after giving it an end toward `want`. None when both its ends are taken
/// or the bend is impossible.
fn turned(get: &impl Fn(IVec3) -> BlockId, q: IVec3, want: End) -> Option<Rail> {
    let rail = Rail::from_id(get(q))?;
    if rail.ends().contains(&want) {
        return Some(rail);
    }
    let mut kept = rail.ends().into_iter().filter(|e| e.dir != want.dir && link(get, q, *e).is_some());
    let first = kept.next();
    if kept.next().is_some() {
        return None;
    }
    Some(Rail { form: joined(want, first, !rail.booster)?, ..rail })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// A bend toward the player's right (`true`) or left when nothing nearby decides it.
    Curved(bool),
    Booster,
}

/// Every block that changes when a rail is laid at `p`; the new piece comes first.
/// `ahead` is the way the player looks, `powered` flips a three-way junction.
pub fn place(get: impl Fn(IVec3) -> BlockId, p: IVec3, kind: Kind, ahead: u8, powered: bool) -> Vec<(IVec3, BlockId)> {
    // Whatever lies here now does not count as a neighbour's connection.
    let get = |q: IVec3| if q == p { block_id::AIR } else { get(q) };
    let near: [Option<(IVec3, Rail, End)>; 4] = std::array::from_fn(|d| {
        let dir = d as u8;
        [0, 1, -1].into_iter().find_map(|dy| {
            let q = step(p, dir, dy);
            let rail = turned(&get, q, End { dir: opposite(dir), up: dy == -1 })?;
            Some((q, rail, End { dir, up: dy == 1 }))
        })
    });
    let end = |d: u8| near[usize::from(d % 4)].map(|n| n.2);
    let curves = kind != Kind::Booster;
    let pair = |a: u8, b: u8| joined(end(a)?, Some(end(b)?), curves);
    let count = near.iter().flatten().count();
    let across = (0..4).map(|i| ahead + i).find_map(|a| pair(a, a + 2));
    let bends = |first: u8| (0..4).map(|i| first + i).find_map(|a| if curves { pair(a, a + 1) } else { None });
    let form = match kind {
        Kind::Curved(right) => bends(ahead).unwrap_or_else(|| {
            let from = (0..4).map(|i| ahead + 2 + i).find(|&d| end(d).is_some_and(|e| !e.up)).unwrap_or(ahead + 2) % 4;
            let to = (from + if right { 3 } else { 1 }) % 4;
            Form::Curve(if (from + 1) % 4 == to { from } else { to })
        }),
        _ => {
            // A three-way junction bends from its stem to one side; a signal picks the other.
            let fork = (0..4u8).find(|&d| count == 3 && end(d).is_none()).and_then(|gap| {
                let stem = gap + 2;
                let sides = if powered { [stem + 1, stem + 3] } else { [stem + 3, stem + 1] };
                sides.into_iter().find_map(|side| if curves { pair(stem, side) } else { None })
            });
            fork.or(across).or_else(|| bends(ahead)).or_else(|| {
                (0..4).map(|i| ahead + i).find_map(end).and_then(|e| joined(e, None, curves))
            }).unwrap_or(Form::Flat(ahead % 2))
        }
    };
    let rail = Rail { form, booster: kind == Kind::Booster, on: false };
    let mut out = vec![(p, rail.id())];
    for e in rail.ends() {
        if let Some((q, joined, there)) = near[usize::from(e.dir)] {
            if there.up == e.up && get(q) != joined.id() {
                out.push((q, joined.id()));
            }
        }
    }
    out
}

/// Sides from which a neighbouring piece runs into the level cell `p`.
pub fn arms(get: &impl Fn(IVec3) -> BlockId, p: IVec3) -> [bool; 4] {
    std::array::from_fn(|d| {
        let dir = d as u8;
        [0, -1].into_iter().any(|dy| {
            Rail::from_id(get(step(p, dir, dy))).is_some_and(|r| r.ends().contains(&End { dir: opposite(dir), up: dy == -1 }))
        })
    })
}

/// The level piece joining two sides of a cell.
pub fn between(a: u8, b: u8) -> Form {
    let flat = |dir: u8| End { dir: dir % 4, up: false };
    joined(flat(a), Some(flat(b)), true).unwrap_or(Form::Flat(a % 2))
}

/// The way a cart takes through the piece at `p` when it comes in from side `entry`, and
/// whether `steer` (-1 left, 1 right) decided it. Without steering a cart keeps to the way the
/// piece is laid, or runs straight on, or turns where the only track leads.
pub fn route(get: &impl Fn(IVec3) -> BlockId, p: IVec3, rail: Rail, entry: u8, steer: i8) -> (Form, bool) {
    let ends = rail.ends();
    let own = ends.iter().position(|e| e.dir == entry).map(|i| ends[1 - i].dir);
    if rail.booster || matches!(rail.form, Form::Rise(_)) {
        return (if own.is_some() { rail.form } else { Form::Flat(entry % 2) }, false);
    }
    let arms = arms(get, p);
    let open = |d: &u8| *d != entry && arms[usize::from(*d)];
    let [left, ahead, right] = [1, 2, 3].map(|i| (entry + i) % 4);
    if steer != 0 && [left, ahead, right].iter().filter(|d| open(d)).count() > 1 {
        if let Some(exit) = [if steer < 0 { left } else { right }, ahead].into_iter().find(open) {
            return (between(entry, exit), true);
        }
    }
    let exit = own.into_iter().chain([ahead, right, left]).find(open).or(own).unwrap_or(ahead);
    (between(entry, exit), false)
}

/// New state of a junction at `p` whose signal is now `powered`. None for any other piece.
pub fn switch(get: impl Fn(IVec3) -> BlockId, p: IVec3, powered: bool) -> Option<BlockId> {
    let old = Rail::from_id(get(p)).filter(|r| !r.booster)?;
    if arms(&get, p).into_iter().filter(|&a| a).count() != 3 {
        return None;
    }
    let ahead = old.ends()[0].dir;
    place(get, p, Kind::Plain, ahead, powered).first().map(|c| c.1).filter(|&id| id != old.id())
}

/// Whether a rail may lie on `below`.
pub fn supports(blocks: &BlockRegistry, below: BlockId) -> bool {
    super::block::has_valid_ground_support(block_id::RAIL, below) && blocks.get(below).collidable
}
