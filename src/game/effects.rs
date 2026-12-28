//! Short-lived visual effects: voxel debris, sparks, fireworks, floating combat text and
//! camera shake. Everything here is cosmetic and never touches the simulation.

use crate::game::entities::EntityVertex;
use crate::world::types::DVec3;

/// Upper bound on live particles, so a huge explosion never costs a frame.
pub const MAX_PARTICLES: usize = 2600;
const MAX_TEXTS: usize = 40;

/// Saturated firework colours in linear light.
pub const FIREWORK_COLORS: [[f32; 3]; 8] = [
    [1.0, 0.22, 0.16], [1.0, 0.62, 0.12], [0.98, 0.92, 0.34], [0.30, 1.0, 0.36],
    [0.20, 0.78, 1.0], [0.42, 0.36, 1.0], [1.0, 0.32, 0.86], [1.0, 0.96, 0.88],
];

#[derive(Clone, Copy, Debug)]
struct Particle {
    pos: DVec3,
    vel: DVec3,
    color: [f32; 3],
    /// Emission multiplier at birth; fades out with age.
    glow: f32,
    size: f32,
    age: f32,
    life: f32,
    gravity: f32,
    drag: f32,
    /// Cubes tumble as debris; the rest are camera-facing squares.
    cube: bool,
    /// Trails leave smaller sparks behind while they fly.
    trail: bool,
}

#[derive(Clone, Copy, Debug)]
struct Rocket {
    pos: DVec3,
    vel: DVec3,
    fuse: f32,
    color: usize,
    shape: u8,
    trail: f32,
}

#[derive(Clone, Debug)]
pub struct FloatText {
    pub pos: DVec3,
    pub text: String,
    pub color: [u8; 3],
    pub age: f32,
    pub life: f32,
    pub big: bool,
}

/// Something that should be heard, reported by [`Effects::update`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectEvent {
    Launch(DVec3),
    Burst(DVec3),
}

pub struct Effects {
    particles: Vec<Particle>,
    rockets: Vec<Rocket>,
    /// Rockets waiting to launch: seconds left and launch point.
    queue: Vec<(f32, DVec3)>,
    pub texts: Vec<FloatText>,
    trauma: f32,
    clock: f32,
    rng: u64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            rockets: Vec::new(),
            queue: Vec::new(),
            texts: Vec::new(),
            trauma: 0.0,
            clock: 0.0,
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl Effects {
    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    fn spread(&mut self) -> f64 {
        f64::from(self.rand()) * 2.0 - 1.0
    }

    /// Uniform random direction.
    fn sphere(&mut self) -> DVec3 {
        let y = self.spread();
        let a = f64::from(self.rand()) * std::f64::consts::TAU;
        let r = (1.0 - y * y).max(0.0).sqrt();
        DVec3::new(a.cos() * r, y, a.sin() * r)
    }

    fn push(&mut self, p: Particle) {
        if self.particles.len() < MAX_PARTICLES {
            self.particles.push(p);
        }
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.rockets.clear();
        self.queue.clear();
        self.texts.clear();
        self.trauma = 0.0;
    }

    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Chips of a broken block filling its cell.
    pub fn block_debris(&mut self, center: DVec3, color: [f32; 3], count: usize) {
        for _ in 0..count {
            let offset = DVec3::new(self.spread() * 0.42, self.spread() * 0.42, self.spread() * 0.42);
            let tone = 0.70 + self.rand() * 0.55;
            let vel = offset * 4.2 + DVec3::new(self.spread() * 0.7, 1.4 + f64::from(self.rand()) * 1.9, self.spread() * 0.7);
            let size = 0.055 + self.rand() * 0.075;
            let life = 0.45 + self.rand() * 0.45;
            self.push(Particle {
                pos: center + offset, vel, color: color.map(|c| c * tone), glow: 0.0,
                size, age: 0.0, life, gravity: 15.0, drag: 0.8, cube: true, trail: false,
            });
        }
    }

    /// A few chips knocked off the face being dug.
    pub fn dig_chips(&mut self, at: DVec3, normal: DVec3, color: [f32; 3]) {
        for _ in 0..3 {
            let jitter = DVec3::new(self.spread(), self.spread(), self.spread()) * 0.22;
            let vel = normal * (1.2 + f64::from(self.rand())) + jitter * 5.0 + DVec3::new(0.0, 0.8, 0.0);
            let size = 0.04 + self.rand() * 0.04;
            self.push(Particle {
                pos: at + jitter, vel, color, glow: 0.0, size, age: 0.0, life: 0.35,
                gravity: 14.0, drag: 0.8, cube: true, trail: false,
            });
        }
    }

    /// Glowing sparks thrown from `at`.
    pub fn sparks(&mut self, at: DVec3, color: [f32; 3], count: usize, speed: f64) {
        for _ in 0..count {
            let vel = self.sphere() * speed * (0.35 + f64::from(self.rand()) * 0.65) + DVec3::new(0.0, speed * 0.25, 0.0);
            let size = 0.035 + self.rand() * 0.045;
            let life = 0.25 + self.rand() * 0.40;
            self.push(Particle {
                pos: at, vel, color, glow: 5.0, size, age: 0.0, life,
                gravity: 7.0, drag: 2.2, cube: false, trail: false,
            });
        }
    }

    /// A soft puff that rises and fades (smoke, dust, defeated creatures).
    pub fn puff(&mut self, at: DVec3, color: [f32; 3], count: usize, spread: f64) {
        for _ in 0..count {
            let dir = self.sphere();
            let size = 0.10 + self.rand() * 0.16;
            let life = 0.5 + self.rand() * 0.6;
            self.push(Particle {
                pos: at + dir * (spread * 0.4), vel: dir * spread * 1.4 + DVec3::new(0.0, 0.7, 0.0), color,
                glow: 0.0, size, age: 0.0, life, gravity: -1.2, drag: 2.6, cube: true, trail: false,
            });
        }
    }

    /// One drifting mote (fireflies, embers, petals) used for ambience.
    pub fn mote(&mut self, at: DVec3, vel: DVec3, color: [f32; 3], glow: f32, size: f32, life: f32) {
        self.push(Particle {
            pos: at, vel, color, glow, size, age: 0.0, life, gravity: 0.0, drag: 0.15, cube: false, trail: false,
        });
    }

    pub fn explosion(&mut self, at: DVec3) {
        for _ in 0..90 {
            let dir = self.sphere();
            let heat = self.rand();
            let speed = 4.0 + f64::from(self.rand()) * 9.0;
            let life = 0.35 + self.rand() * 0.5;
            let size = 0.10 + self.rand() * 0.16;
            self.push(Particle {
                pos: at + dir * 0.5, vel: dir * speed, color: [1.0, 0.30 + heat * 0.45, 0.06 + heat * 0.12], glow: 7.0,
                size, age: 0.0, life, gravity: 3.0, drag: 3.2, cube: false, trail: false,
            });
        }
        self.puff(at, [0.16, 0.15, 0.15], 46, 3.6);
        self.puff(at, [0.40, 0.38, 0.36], 26, 2.4);
        self.shake(0.9);
    }

    /// Queues `count` rockets around `at`, launched one after another.
    pub fn fireworks(&mut self, at: DVec3, count: usize) {
        for i in 0..count.min(24) {
            let offset = DVec3::new(self.spread() * 9.0, 0.0, self.spread() * 9.0);
            let delay = i as f32 * 0.42 + self.rand() * 0.25;
            self.queue.push((delay, at + offset));
        }
    }

    /// Launches one rocket straight away.
    pub fn launch(&mut self, at: DVec3) {
        let color = (self.rand() * FIREWORK_COLORS.len() as f32) as usize % FIREWORK_COLORS.len();
        let shape = (self.rand() * 4.0) as u8;
        let fuse = 1.15 + self.rand() * 0.45;
        let vel = DVec3::new(self.spread() * 1.8, 19.0 + f64::from(self.rand()) * 5.0, self.spread() * 1.8);
        self.rockets.push(Rocket { pos: at, vel, fuse, color, shape, trail: 0.0 });
    }

    fn burst(&mut self, r: Rocket) {
        let main = FIREWORK_COLORS[r.color];
        let second = FIREWORK_COLORS[(r.color + 3) % FIREWORK_COLORS.len()];
        let n = if r.shape == 1 { 90 } else { 170 };
        let tilt = f64::from(self.rand()) * 0.9;
        for i in 0..n {
            let t = i as f64 / f64::from(n) * std::f64::consts::TAU;
            let (dir, speed) = match r.shape {
                // Tilted ring.
                1 => (DVec3::new(t.cos(), t.sin() * tilt.sin(), t.sin() * tilt.cos()), 11.0),
                // Heart, drawn upright.
                2 => {
                    let x = 16.0 * t.sin().powi(3) / 17.0;
                    let y = (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()) / 17.0;
                    let fill = 0.45 + f64::from(self.rand()) * 0.55;
                    (DVec3::new(x * tilt.cos() * fill, y * fill, x * tilt.sin() * fill), 11.5)
                }
                // Willow and peony shells.
                _ => (self.sphere(), 7.0 + f64::from(self.rand()) * 5.5),
            };
            let color = if i % 3 == 0 { second } else { main };
            let size = 0.13 + self.rand() * 0.10;
            let life = if r.shape == 3 { 1.9 } else { 1.25 } + self.rand() * 0.6;
            self.push(Particle {
                pos: r.pos, vel: dir * speed + r.vel * 0.12, color, glow: 9.0, size, age: 0.0, life,
                gravity: if r.shape == 3 { 4.5 } else { 2.6 }, drag: 1.25, cube: false, trail: r.shape == 3 && i % 4 == 0,
            });
        }
    }

    pub fn text(&mut self, pos: DVec3, text: impl Into<String>, color: [u8; 3], big: bool) {
        if self.texts.len() >= MAX_TEXTS {
            self.texts.remove(0);
        }
        let jitter = DVec3::new(self.spread() * 0.25, 0.0, self.spread() * 0.25);
        self.texts.push(FloatText { pos: pos + jitter, text: text.into(), color, age: 0.0, life: if big { 1.3 } else { 0.95 }, big });
    }

    /// Adds camera shake; `amount` is 0..1.
    pub fn shake(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }

    /// Yaw and pitch offset (radians) of the shaking camera.
    pub fn camera_offset(&self) -> (f64, f64) {
        let power = f64::from(self.trauma * self.trauma) * 0.045;
        let t = f64::from(self.clock);
        ((t * 57.0).sin() * power + (t * 31.0).sin() * power * 0.5, (t * 49.0).cos() * power)
    }

    /// Advances everything. `solid` tells whether a point lies inside a solid block.
    pub fn update(&mut self, dt: f32, solid: impl Fn(DVec3) -> bool) -> Vec<EffectEvent> {
        let mut events = Vec::new();
        self.clock += dt;
        self.trauma = (self.trauma - dt * 1.5).max(0.0);
        let mut ready = Vec::new();
        self.queue.retain_mut(|(wait, at)| {
            *wait -= dt;
            if *wait <= 0.0 {
                ready.push(*at);
            }
            *wait > 0.0
        });
        for at in ready {
            self.launch(at);
            events.push(EffectEvent::Launch(at));
        }
        let mut rockets = std::mem::take(&mut self.rockets);
        rockets.retain_mut(|r| {
            r.fuse -= dt;
            r.vel.y -= 5.5 * f64::from(dt);
            r.pos = r.pos + r.vel * f64::from(dt);
            r.trail -= dt;
            if r.trail <= 0.0 {
                r.trail = 0.016;
                let vel = DVec3::new(self.spread() * 0.6, -1.5, self.spread() * 0.6);
                self.push(Particle {
                    pos: r.pos, vel, color: [1.0, 0.72, 0.30], glow: 5.0, size: 0.07, age: 0.0, life: 0.42,
                    gravity: 2.0, drag: 1.0, cube: false, trail: false,
                });
            }
            if r.fuse <= 0.0 {
                self.burst(*r);
                events.push(EffectEvent::Burst(r.pos));
            }
            r.fuse > 0.0
        });
        self.rockets.append(&mut rockets);

        let step = f64::from(dt);
        let mut trails = Vec::new();
        self.particles.retain_mut(|p| {
            p.age += dt;
            p.vel.y -= f64::from(p.gravity) * step;
            p.vel = p.vel * (-f64::from(p.drag) * step).exp();
            let next = p.pos + p.vel * step;
            if p.cube && p.gravity > 0.0 && solid(next) {
                // Debris settles on the ground instead of falling through it.
                p.vel = DVec3::new(p.vel.x * 0.4, 0.0, p.vel.z * 0.4);
            } else {
                p.pos = next;
            }
            if p.trail && p.age < p.life * 0.8 && trails.len() < 60 {
                trails.push((p.pos, p.color));
            }
            p.age < p.life
        });
        for (pos, color) in trails {
            self.push(Particle {
                pos, vel: DVec3::default(), color, glow: 4.0, size: 0.06, age: 0.0, life: 0.5,
                gravity: 1.0, drag: 1.0, cube: false, trail: false,
            });
        }
        self.texts.retain_mut(|t| {
            t.age += dt;
            t.pos.y += step * f64::from(1.5 * (1.0 - t.age / t.life).max(0.0));
            t.age < t.life
        });
        events
    }

    /// Appends all particles to the entity mesh. `right` and `up` span the camera plane.
    pub fn emit(&self, right: DVec3, up: DVec3, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        let r = [right.x as f32, right.y as f32, right.z as f32];
        let u = [up.x as f32, up.y as f32, up.z as f32];
        let toward = right.cross(up);
        let facing = [toward.x as f32, toward.y as f32, toward.z as f32];
        for p in &self.particles {
            let left = 1.0 - p.age / p.life;
            let half = p.size * 0.5 * if p.cube { left.sqrt() } else { 0.35 + 0.65 * left };
            let c = [p.pos.x as f32, p.pos.y as f32, p.pos.z as f32];
            let color = [p.color[0], p.color[1], p.color[2], p.glow * left];
            if p.cube {
                emit_cube(c, half, color, verts, indices);
            } else {
                quad(c, r, u, half, facing, color, verts, indices);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn quad(
    c: [f32; 3], r: [f32; 3], u: [f32; 3], half: f32, normal: [f32; 3], color: [f32; 4],
    verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>,
) {
    let base = verts.len() as u32;
    for (a, b) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
        let pos = [c[0] + r[0] * a + u[0] * b, c[1] + r[1] * a + u[1] * b, c[2] + r[2] * a + u[2] * b];
        verts.push(EntityVertex { pos, normal, color });
    }
    // Both windings, so the square shows whichever way the pipeline culls.
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
}

/// An axis-aligned cube centred on `c`.
pub fn emit_cube(c: [f32; 3], half: f32, color: [f32; 4], verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    emit_box([c[0] - half, c[1] - half, c[2] - half], [c[0] + half, c[1] + half, c[2] + half], color, verts, indices);
}

/// An axis-aligned box from `a` to `b` with outward counter-clockwise faces.
pub fn emit_box(a: [f32; 3], b: [f32; 3], color: [f32; 4], verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([1.0, 0.0, 0.0], [[b[0], a[1], a[2]], [b[0], b[1], a[2]], [b[0], b[1], b[2]], [b[0], a[1], b[2]]]),
        ([-1.0, 0.0, 0.0], [[a[0], a[1], b[2]], [a[0], b[1], b[2]], [a[0], b[1], a[2]], [a[0], a[1], a[2]]]),
        ([0.0, 1.0, 0.0], [[a[0], b[1], b[2]], [b[0], b[1], b[2]], [b[0], b[1], a[2]], [a[0], b[1], a[2]]]),
        ([0.0, -1.0, 0.0], [[a[0], a[1], a[2]], [b[0], a[1], a[2]], [b[0], a[1], b[2]], [a[0], a[1], b[2]]]),
        ([0.0, 0.0, 1.0], [[b[0], a[1], b[2]], [b[0], b[1], b[2]], [a[0], b[1], b[2]], [a[0], a[1], b[2]]]),
        ([0.0, 0.0, -1.0], [[a[0], a[1], a[2]], [a[0], b[1], a[2]], [b[0], b[1], a[2]], [b[0], a[1], a[2]]]),
    ];
    for (normal, corners) in faces {
        let base = verts.len() as u32;
        for pos in corners {
            verts.push(EntityVertex { pos, normal, color });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_expire_and_stay_bounded() {
        let mut fx = Effects::default();
        fx.fireworks(DVec3::new(0.0, 80.0, 0.0), 12);
        fx.explosion(DVec3::new(0.0, 64.0, 0.0));
        fx.text(DVec3::default(), "12", [255, 255, 255], true);
        let mut bursts = 0;
        for _ in 0..1200 {
            for event in fx.update(1.0 / 60.0, |p| p.y < 60.0) {
                bursts += usize::from(matches!(event, EffectEvent::Burst(_)));
            }
            assert!(fx.particle_count() <= MAX_PARTICLES);
            let (yaw, pitch) = fx.camera_offset();
            assert!(yaw.abs() < 0.08 && pitch.abs() < 0.08);
        }
        assert_eq!(bursts, 12);
        assert_eq!(fx.particle_count(), 0);
        assert!(fx.texts.is_empty());
    }
}
