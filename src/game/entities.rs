use crate::world::block::{block_id, is_flora, is_fluid, is_lava, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::terrain::{hash64, Biome};
use crate::world::types::{DVec3, SEA_LEVEL};
use crate::world::world::World;
use bytemuck::{Pod, Zeroable};

/// Compact 40-byte vertex for living articulated voxel entities (sheep, deer, fox, songbirds, villagers, wisps).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EntityVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    /// rgb = linear albedo tint, a = emissive glow multiplier
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    MeadowSheep,
    WoodlandDeer,
    ForestFox,
    SkySongbird,
    Villager,
    EmberWisp,
    StarlightWisp,
}

impl EntityKind {
    pub const ALL: [EntityKind; 7] = [
        EntityKind::MeadowSheep,
        EntityKind::WoodlandDeer,
        EntityKind::ForestFox,
        EntityKind::SkySongbird,
        EntityKind::Villager,
        EntityKind::EmberWisp,
        EntityKind::StarlightWisp,
    ];

    pub fn id_name(self) -> &'static str {
        match self {
            EntityKind::MeadowSheep => "sheep",
            EntityKind::WoodlandDeer => "deer",
            EntityKind::ForestFox => "fox",
            EntityKind::SkySongbird => "songbird",
            EntityKind::Villager => "villager",
            EntityKind::EmberWisp => "ember_wisp",
            EntityKind::StarlightWisp => "starlight_wisp",
        }
    }

    pub fn name_ko(self) -> &'static str {
        match self {
            EntityKind::MeadowSheep => "초원 양",
            EntityKind::WoodlandDeer => "숲 사슴",
            EntityKind::ForestFox => "여우",
            EntityKind::SkySongbird => "하늘 새",
            EntityKind::Villager => "마을 주민",
            EntityKind::EmberWisp => "불꽃 위습",
            EntityKind::StarlightWisp => "별빛 위습",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let q = s.trim().to_lowercase();
        let clean = q.strip_prefix("minecraft:").unwrap_or(&q);
        match clean {
            "sheep" | "meadow_sheep" | "양" | "초원양" => Some(EntityKind::MeadowSheep),
            "deer" | "woodland_deer" | "사슴" => Some(EntityKind::WoodlandDeer),
            "fox" | "forest_fox" | "여우" => Some(EntityKind::ForestFox),
            "bird" | "songbird" | "sky_songbird" | "parrot" | "새" => Some(EntityKind::SkySongbird),
            "villager" | "주민" => Some(EntityKind::Villager),
            "ember_wisp" | "wisp" | "blaze" | "불꽃위습" => Some(EntityKind::EmberWisp),
            "starlight_wisp" | "allay" | "별빛위습" => Some(EntityKind::StarlightWisp),
            _ => None,
        }
    }

    pub fn max_hp(self) -> f32 {
        match self {
            EntityKind::MeadowSheep => 8.0,
            EntityKind::WoodlandDeer => 12.0,
            EntityKind::ForestFox => 10.0,
            EntityKind::SkySongbird => 6.0,
            EntityKind::Villager => 20.0,
            EntityKind::EmberWisp | EntityKind::StarlightWisp => 14.0,
        }
    }

    pub fn hitbox_half_and_height(self) -> (f64, f64) {
        match self {
            EntityKind::MeadowSheep => (0.55, 1.25),
            EntityKind::WoodlandDeer => (0.55, 1.85),
            EntityKind::ForestFox => (0.45, 0.78),
            EntityKind::SkySongbird => (0.38, 0.45),
            EntityKind::Villager => (0.42, 1.98),
            EntityKind::EmberWisp | EntityKind::StarlightWisp => (0.42, 0.78),
        }
    }

    #[inline]
    pub fn is_flying(self) -> bool {
        matches!(
            self,
            EntityKind::SkySongbird | EntityKind::EmberWisp | EntityKind::StarlightWisp
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EntityHit {
    pub id: u64,
    pub kind: EntityKind,
    pub distance: f64,
    pub hp: f32,
    pub max_hp: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct EntityDamageResult {
    pub applied: bool,
    pub killed: bool,
    pub kind: EntityKind,
    pub remaining_hp: f32,
    pub max_hp: f32,
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: u64,
    pub kind: EntityKind,
    pub pos: DVec3,
    pub yaw: f32,
    pub walk_phase: f32,
    pub wing_phase: f32,
    pub state_timer: f32,
    pub moving: bool,
    pub speed: f32,
    pub home: DVec3,
    pub variant: u8,
    pub hp: f32,
    pub max_hp: f32,
    pub vel: DVec3,
    pub hurt_timer: f32,
    pub panic_timer: f32,
    pub death_timer: f32,
}

pub struct EntityManager {
    pub entities: Vec<Entity>,
    next_id: u64,
    spawn_cooldown: f32,
    seed: u64,
}

impl EntityManager {
    pub fn new(seed: u64) -> Self {
        Self {
            entities: Vec::with_capacity(48),
            next_id: 1,
            spawn_cooldown: 0.0,
            seed,
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.spawn_cooldown = 0.0;
    }

    pub fn count(&self) -> usize {
        self.entities.len()
    }

    #[inline]
    fn rand01(&mut self, salt: u64) -> f64 {
        self.next_id = self.next_id.wrapping_add(1);
        let h = hash64(self.seed ^ self.next_id.wrapping_mul(0x9e3779b97f4a7c15) ^ salt);
        ((h >> 11) as f64) * (1.0 / 9007199254740992.0)
    }

    /// Spawns ambient biome/dimension wildlife and villagers near loaded terrain around `player_pos`.
    pub fn ensure_initial_population(
        &mut self,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
    ) {
        let dim = world.dimension();
        let villages = world.nearby_village_centers(player_pos);

        // Populate villagers inside nearby village squares
        for &vc in &villages {
            let d2 = (vc.x as f64 - player_pos.x).powi(2) + (vc.z as f64 - player_pos.z).powi(2);
            if d2 < 180.0 * 180.0 {
                let existing = self
                    .entities
                    .iter()
                    .filter(|e| {
                        e.kind == EntityKind::Villager
                            && (e.home.x - vc.x as f64).abs() < 34.0
                            && (e.home.z - vc.z as f64).abs() < 34.0
                    })
                    .count();
                for idx in existing..8 {
                    let ang = (idx as f64 / 8.0) * std::f64::consts::TAU + 0.4;
                    let radius = if idx < 4 { 7.5 } else { 13.5 };
                    let sx = vc.x as f64 + ang.cos() * radius;
                    let sz = vc.z as f64 + ang.sin() * radius;
                    let sy = find_entity_ground(world, blocks, dim, sx.floor() as i32, sz.floor() as i32, vc.y);
                    if let Some(gy) = sy {
                        let yaw = (self.rand01(101) * std::f64::consts::TAU) as f32;
                        let variant = (idx % 3) as u8;
                        let id = self.next_id;
                        let max_hp = EntityKind::Villager.max_hp();
                        self.entities.push(Entity {
                            id,
                            kind: EntityKind::Villager,
                            pos: DVec3::new(sx, gy + 1.0, sz),
                            yaw,
                            walk_phase: 0.0,
                            wing_phase: 0.0,
                            state_timer: 1.5 + idx as f32 * 0.7,
                            moving: true,
                            speed: 1.55,
                            home: DVec3::new(vc.x as f64 + 0.5, gy + 1.0, vc.z as f64 + 0.5),
                            variant,
                            hp: max_hp,
                            max_hp,
                            vel: DVec3::default(),
                            hurt_timer: 0.0,
                            panic_timer: 0.0,
                            death_timer: 0.0,
                        });
                    }
                }
            }
        }

        while self.entities.len() < 44 {
            if !self.try_spawn_one(player_pos, world, blocks, dim, 12.0, 72.0) {
                break;
            }
        }
    }

    fn try_spawn_one(
        &mut self,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
        dim: DimensionId,
        min_r: f64,
        max_r: f64,
    ) -> bool {
        let ang = self.rand01(201) * std::f64::consts::TAU;
        let dist = min_r + self.rand01(203) * (max_r - min_r);
        let sx = player_pos.x + ang.cos() * dist;
        let sz = player_pos.z + ang.sin() * dist;
        let ix = sx.floor() as i32;
        let iz = sz.floor() as i32;
        let hint_y = match dim {
            DimensionId::EmberDepths => 52,
            DimensionId::AetherIsles => 110,
            DimensionId::Overworld => world.generator().surface_height(ix, iz),
        };
        let Some(gy) = find_entity_ground(world, blocks, dim, ix, iz, hint_y) else {
            return false;
        };

        let r = self.rand01(211);
        let kind = match dim {
            DimensionId::EmberDepths => EntityKind::EmberWisp,
            DimensionId::AetherIsles => {
                if r < 0.55 {
                    EntityKind::StarlightWisp
                } else {
                    EntityKind::SkySongbird
                }
            }
            DimensionId::Overworld => {
                let biome = world.generator().biome_at(ix, iz);
                match biome {
                    Biome::Meadow | Biome::CherryHills => {
                        if r < 0.45 {
                            EntityKind::MeadowSheep
                        } else if r < 0.78 {
                            EntityKind::SkySongbird
                        } else {
                            EntityKind::ForestFox
                        }
                    }
                    Biome::OakBirchForest | Biome::AutumnGrove | Biome::AlpineTaiga => {
                        if r < 0.42 {
                            EntityKind::WoodlandDeer
                        } else if r < 0.75 {
                            EntityKind::ForestFox
                        } else {
                            EntityKind::SkySongbird
                        }
                    }
                    Biome::Savanna | Biome::SnowyPeaks => {
                        if r < 0.55 {
                            EntityKind::WoodlandDeer
                        } else {
                            EntityKind::SkySongbird
                        }
                    }
                    _ => {
                        if r < 0.65 {
                            EntityKind::SkySongbird
                        } else {
                            EntityKind::MeadowSheep
                        }
                    }
                }
            }
        };

        let spawn_y = match kind {
            EntityKind::SkySongbird => gy + 5.0 + self.rand01(221) * 7.0,
            EntityKind::EmberWisp | EntityKind::StarlightWisp => gy + 2.2 + self.rand01(223) * 3.5,
            _ => gy + 1.0,
        };
        let yaw = (self.rand01(227) * std::f64::consts::TAU) as f32;
        let variant = (self.rand01(229) * 4.0) as u8;
        let speed = match kind {
            EntityKind::MeadowSheep => 1.35,
            EntityKind::WoodlandDeer => 2.15,
            EntityKind::ForestFox => 2.35,
            EntityKind::Villager => 1.55,
            EntityKind::SkySongbird => 5.2,
            EntityKind::EmberWisp | EntityKind::StarlightWisp => 2.0,
        };
        let id = self.next_id;
        let pos = DVec3::new(sx, spawn_y, sz);
        let state_timer = 1.5 + (self.rand01(233) * 4.0) as f32;
        let max_hp = kind.max_hp();
        self.entities.push(Entity {
            id,
            kind,
            pos,
            yaw,
            walk_phase: (id as f32) * 1.1,
            wing_phase: (id as f32) * 2.3,
            state_timer,
            moving: true,
            speed,
            home: pos,
            variant,
            hp: max_hp,
            max_hp,
            vel: DVec3::default(),
            hurt_timer: 0.0,
            panic_timer: 0.0,
            death_timer: 0.0,
        });
        true
    }

    pub fn summon(&mut self, kind: EntityKind, pos: DVec3) -> u64 {
        let yaw = (self.rand01(307) * std::f64::consts::TAU) as f32;
        let variant = (self.rand01(311) * 4.0) as u8;
        let id = self.next_id;
        let speed = match kind {
            EntityKind::MeadowSheep => 1.35,
            EntityKind::WoodlandDeer => 2.15,
            EntityKind::ForestFox => 2.35,
            EntityKind::Villager => 1.55,
            EntityKind::SkySongbird => 5.2,
            EntityKind::EmberWisp | EntityKind::StarlightWisp => 2.0,
        };
        let max_hp = kind.max_hp();
        self.entities.push(Entity {
            id,
            kind,
            pos,
            yaw,
            walk_phase: (id as f32) * 1.1,
            wing_phase: (id as f32) * 2.3,
            state_timer: 2.0,
            moving: true,
            speed,
            home: pos,
            variant,
            hp: max_hp,
            max_hp,
            vel: DVec3::default(),
            hurt_timer: 0.0,
            panic_timer: 0.0,
            death_timer: 0.0,
        });
        id
    }

    pub fn kill_matching(&mut self, filter: Option<EntityKind>) -> usize {
        let before = self.entities.len();
        match filter {
            Some(kind) => self.entities.retain(|e| e.kind != kind),
            None => self.entities.clear(),
        }
        before - self.entities.len()
    }

    /// Slab ray-AABB intersection against all living entity hitboxes within `max_dist`.
    pub fn raycast_entity(&self, origin: DVec3, dir: DVec3, max_dist: f64) -> Option<EntityHit> {
        let len = dir.length();
        if len < 1e-9 || max_dist <= 0.0 {
            return None;
        }
        let d = DVec3::new(dir.x / len, dir.y / len, dir.z / len);
        let mut best: Option<EntityHit> = None;

        for e in &self.entities {
            if e.death_timer > 0.0 || e.hp <= 0.0 {
                continue;
            }
            let (hw, h) = e.kind.hitbox_half_and_height();
            let bmin = [e.pos.x - hw, e.pos.y, e.pos.z - hw];
            let bmax = [e.pos.x + hw, e.pos.y + h, e.pos.z + hw];
            let ro = [origin.x, origin.y, origin.z];
            let rd = [d.x, d.y, d.z];

            let mut tmin = 0.0_f64;
            let mut tmax = max_dist;
            let mut missed = false;
            for axis in 0..3 {
                if rd[axis].abs() < 1e-9 {
                    if ro[axis] < bmin[axis] || ro[axis] > bmax[axis] {
                        missed = true;
                        break;
                    }
                } else {
                    let inv = 1.0 / rd[axis];
                    let mut t1 = (bmin[axis] - ro[axis]) * inv;
                    let mut t2 = (bmax[axis] - ro[axis]) * inv;
                    if t1 > t2 {
                        std::mem::swap(&mut t1, &mut t2);
                    }
                    tmin = tmin.max(t1);
                    tmax = tmax.min(t2);
                    if tmin > tmax {
                        missed = true;
                        break;
                    }
                }
            }
            if !missed && tmin >= 0.0 && tmin <= max_dist {
                if best.as_ref().is_none_or(|b| tmin < b.distance) {
                    best = Some(EntityHit {
                        id: e.id,
                        kind: e.kind,
                        distance: tmin,
                        hp: e.hp,
                        max_hp: e.max_hp,
                    });
                }
            }
        }
        best
    }

    pub fn damage_entity(
        &mut self,
        id: u64,
        amount: f32,
        attack_dir: DVec3,
    ) -> Option<EntityDamageResult> {
        let e = self.entities.iter_mut().find(|e| e.id == id)?;
        if e.death_timer > 0.0 || e.hurt_timer > 0.12 {
            return Some(EntityDamageResult {
                applied: false,
                killed: false,
                kind: e.kind,
                remaining_hp: e.hp,
                max_hp: e.max_hp,
            });
        }
        e.hp = (e.hp - amount).max(0.0);
        e.hurt_timer = 0.35;
        e.panic_timer = 3.5;

        let hlen = (attack_dir.x * attack_dir.x + attack_dir.z * attack_dir.z).sqrt();
        let (kx, kz) = if hlen > 1e-4 {
            (attack_dir.x / hlen, attack_dir.z / hlen)
        } else {
            (1.0, 0.0)
        };
        e.vel.x = kx * 6.5;
        e.vel.z = kz * 6.5;
        e.vel.y = 4.6;
        e.yaw = (kz as f32).atan2(kx as f32);
        e.moving = true;
        e.state_timer = 2.5;

        let killed = e.hp <= 0.0;
        if killed {
            e.death_timer = 0.001;
        }
        Some(EntityDamageResult {
            applied: true,
            killed,
            kind: e.kind,
            remaining_hp: e.hp,
            max_hp: e.max_hp,
        })
    }

    pub fn update(
        &mut self,
        dt: f64,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
    ) {
        self.update_with_spawning(dt, player_pos, world, blocks, true);
    }

    pub fn update_with_spawning(
        &mut self,
        dt: f64,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
        allow_spawning: bool,
    ) {
        let dt_f = dt.clamp(0.001, 0.05) as f32;
        let dim = world.dimension();

        // Despawn distant entities past 115m or completed death animation
        self.entities.retain(|e| {
            let dx = e.pos.x - player_pos.x;
            let dz = e.pos.z - player_pos.z;
            dx * dx + dz * dz < 115.0 * 115.0 && e.death_timer < 0.55
        });

        self.spawn_cooldown -= dt_f;
        if allow_spawning && self.spawn_cooldown <= 0.0 {
            self.spawn_cooldown = 0.35;
            if self.entities.len() < 38 {
                let _ = self.try_spawn_one(player_pos, world, blocks, dim, 18.0, 82.0);
            }
        }

        let mut i = 0;
        while i < self.entities.len() {
            let seed_val = self.entities[i].id;
            let e = &mut self.entities[i];
            e.hurt_timer = (e.hurt_timer - dt_f).max(0.0);
            e.panic_timer = (e.panic_timer - dt_f).max(0.0);

            if e.death_timer > 0.0 {
                e.death_timer += dt_f;
                e.walk_phase *= 0.8;
                e.pos.x += e.vel.x * dt * 0.35;
                e.pos.z += e.vel.z * dt * 0.35;
                e.vel.x *= (-6.0 * dt).exp();
                e.vel.z *= (-6.0 * dt).exp();
                e.vel.y = (e.vel.y - 22.0 * dt).max(-18.0);
                let new_y = e.pos.y + e.vel.y * dt;
                let foot_b = world.get_block(
                    e.pos.x.floor() as i32,
                    (new_y - 0.05).floor() as i32,
                    e.pos.z.floor() as i32,
                    false,
                );
                if blocks.get(foot_b).collidable && e.vel.y <= 0.0 {
                    e.vel.y = 0.0;
                    e.pos.y = (new_y - 0.05).floor() + 1.0;
                } else {
                    e.pos.y = new_y;
                }
                i += 1;
                continue;
            }

            e.state_timer -= dt_f;
            e.wing_phase += dt_f * 11.5;

            if e.state_timer <= 0.0 {
                let h = hash64(seed_val ^ (e.pos.x.to_bits().wrapping_mul(17)));
                let roll = ((h >> 11) & 0xFF) as f32 / 255.0;
                match e.kind {
                    EntityKind::SkySongbird | EntityKind::EmberWisp | EntityKind::StarlightWisp => {
                        e.moving = true;
                        e.state_timer = 2.0 + roll * 3.0;
                        e.yaw += (roll - 0.5) * 1.8;
                    }
                    _ => {
                        e.moving = e.panic_timer > 0.0 || roll > 0.35;
                        e.state_timer = 1.6 + roll * 3.5;
                        if e.moving {
                            let to_home_x = e.home.x - e.pos.x;
                            let to_home_z = e.home.z - e.pos.z;
                            if e.panic_timer <= 0.0
                                && to_home_x * to_home_x + to_home_z * to_home_z > 24.0 * 24.0
                            {
                                e.yaw = (to_home_z as f32).atan2(to_home_x as f32);
                            } else {
                                e.yaw += (roll - 0.5) * 2.4;
                            }
                        }
                    }
                }
            }

            let has_knock = e.vel.x.abs() > 0.02 || e.vel.z.abs() > 0.02 || e.vel.y.abs() > 0.02;
            if has_knock {
                let kx = e.pos.x + e.vel.x * dt;
                let kz = e.pos.z + e.vel.z * dt;
                let test_y = (e.pos.y + 0.5).floor() as i32;
                let wall_b = world.get_block(kx.floor() as i32, test_y, kz.floor() as i32, false);
                if !blocks.get(wall_b).collidable {
                    e.pos.x = kx;
                    e.pos.z = kz;
                } else {
                    e.vel.x = 0.0;
                    e.vel.z = 0.0;
                }
                e.vel.x *= (-5.0 * dt).exp();
                e.vel.z *= (-5.0 * dt).exp();

                if e.kind.is_flying() {
                    e.pos.y += e.vel.y * dt;
                    e.vel.y *= (-4.0 * dt).exp();
                    e.home.y = e.pos.y;
                } else {
                    e.vel.y = (e.vel.y - 22.0 * dt).max(-22.0);
                    let ny = e.pos.y + e.vel.y * dt;
                    let ix = e.pos.x.floor() as i32;
                    let iz = e.pos.z.floor() as i32;
                    let floor_y = (ny - 0.05).floor() as i32;
                    let floor_b = world.get_block(ix, floor_y, iz, false);
                    if e.vel.y <= 0.0 && blocks.get(floor_b).collidable {
                        e.pos.y = floor_y as f64 + 1.0;
                        e.vel.y = 0.0;
                    } else {
                        e.pos.y = ny;
                    }
                }
            }

            if e.moving {
                let cur_speed = if e.panic_timer > 0.0 {
                    e.speed * 1.85
                } else {
                    e.speed
                };
                let dir_x = (e.yaw as f64).cos();
                let dir_z = (e.yaw as f64).sin();
                let nx = e.pos.x + dir_x * (cur_speed as f64) * dt;
                let nz = e.pos.z + dir_z * (cur_speed as f64) * dt;

                match e.kind {
                    EntityKind::SkySongbird => {
                        e.yaw += dt_f * 0.45;
                        let bob = (e.wing_phase * 0.35).sin() as f64 * 0.6;
                        e.pos.x = nx;
                        e.pos.z = nz;
                        e.pos.y = (e.home.y + bob).clamp(SEA_LEVEL as f64 + 6.0, 220.0);
                    }
                    EntityKind::EmberWisp | EntityKind::StarlightWisp => {
                        e.yaw += dt_f * 0.65;
                        e.pos.x = nx;
                        e.pos.z = nz;
                        e.pos.y = e.home.y + (e.wing_phase * 0.25).sin() as f64 * 0.85;
                    }
                    _ => {
                        let ix = nx.floor() as i32;
                        let iz = nz.floor() as i32;
                        let cur_y = e.pos.y.floor() as i32;
                        let mut found_ground = None;
                        for dy in [-1_i32, 0, -2, 1] {
                            let test_y = cur_y + dy - 1;
                            let floor_b = world.get_block(ix, test_y, iz, false);
                            let body_b = world.get_block(ix, test_y + 1, iz, false);
                            let head_b = world.get_block(ix, test_y + 2, iz, false);
                            if blocks.get(floor_b).collidable
                                && floor_b != block_id::MAGMA
                                && !is_lava(floor_b)
                                && !blocks.get(body_b).collidable
                                && !is_fluid(body_b)
                                && !blocks.get(head_b).collidable
                            {
                                found_ground = Some((test_y + 1) as f64);
                                break;
                            }
                        }
                        if let Some(target_y) = found_ground {
                            e.pos.x = nx;
                            e.pos.z = nz;
                            if e.vel.y.abs() < 0.1 {
                                e.pos.y += (target_y - e.pos.y) * (dt_f * 12.0).min(1.0) as f64;
                            }
                            e.walk_phase += dt_f * cur_speed * 4.2;
                        } else {
                            e.yaw += 2.2;
                        }
                    }
                }
            } else {
                e.walk_phase *= 0.88;
            }
            i += 1;
        }
    }

    pub fn build_mesh(&self, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        verts.clear();
        indices.clear();
        for e in &self.entities {
            emit_entity_model(e, verts, indices);
        }
    }
}

fn find_entity_ground(
    world: &World,
    blocks: &BlockRegistry,
    dim: DimensionId,
    bx: i32,
    bz: i32,
    hint_y: i32,
) -> Option<f64> {
    let range = match dim {
        DimensionId::EmberDepths => (hint_y - 6)..=(hint_y + 10),
        DimensionId::AetherIsles => (hint_y - 12)..=(hint_y + 12),
        DimensionId::Overworld => (hint_y - 6)..=(hint_y + 10),
    };
    for wy in range.rev() {
        let floor_b = world.get_block(bx, wy, bz, false);
        let def = blocks.get(floor_b);
        if def.collidable && !def.is_leaf && floor_b != block_id::MAGMA {
            let above1 = world.get_block(bx, wy + 1, bz, false);
            let above2 = world.get_block(bx, wy + 2, bz, false);
            if (above1 == block_id::AIR || is_flora(above1))
                && (above2 == block_id::AIR || is_flora(above2))
            {
                return Some(wy as f64);
            }
        }
    }
    None
}

/// Appends a rotated 3D box (local X/Y/Z extents, local X-pitch limb swing around `pivot`,
/// rotated around entity origin by `yaw`) with outward CCW winding.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn emit_part_fx(
    verts: &mut Vec<EntityVertex>,
    indices: &mut Vec<u32>,
    origin: [f32; 3],
    yaw: f32,
    pivot: [f32; 3],
    local_offset: [f32; 3],
    size: [f32; 3],
    limb_pitch: f32,
    death_roll: f32,
    hurt_flash: f32,
    color: [f32; 4],
) {
    let hx = size[0] * 0.5;
    let hy = size[1] * 0.5;
    let hz = size[2] * 0.5;

    let cp = limb_pitch.cos();
    let sp = limb_pitch.sin();
    let cr = death_roll.cos();
    let sr = death_roll.sin();
    // Forward direction at yaw=0 is +X, right at yaw=0 is +Z (matching camera_basis)
    let cy = yaw.cos();
    let sy = yaw.sin();

    let final_color = if hurt_flash > 0.005 {
        let f = hurt_flash.clamp(0.0, 1.0) * 0.65;
        [
            color[0] * (1.0 - f) + 0.96 * f,
            color[1] * (1.0 - f) + 0.20 * f,
            color[2] * (1.0 - f) + 0.16 * f,
            color[3] + hurt_flash * 0.35,
        ]
    } else {
        color
    };

    let xform_dir = |v: [f32; 3]| -> [f32; 3] {
        // Rotate limb pitch around local Z axis, then topple death_roll around local X axis
        let px = v[0] * cp - v[1] * sp;
        let py0 = v[0] * sp + v[1] * cp;
        let pz0 = v[2];
        let py = py0 * cr - pz0 * sr;
        let pz = py0 * sr + pz0 * cr;
        // Rotate by entity yaw around +Y so yaw=0 points +X
        [px * cy - pz * sy, py, px * sy + pz * cy]
    };

    let xform_pt = |c: [f32; 3]| -> [f32; 3] {
        let lx = c[0] + local_offset[0];
        let ly = c[1] + local_offset[1];
        let lz = c[2] + local_offset[2];
        let px = lx * cp - ly * sp + pivot[0];
        let py0 = lx * sp + ly * cp + pivot[1];
        let pz0 = lz + pivot[2];
        let py = py0 * cr - pz0 * sr;
        let pz = py0 * sr + pz0 * cr;
        [
            origin[0] + px * cy - pz * sy,
            origin[1] + py,
            origin[2] + px * sy + pz * cy,
        ]
    };

    // 6 faces in local space, outward CCW
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([1.0, 0.0, 0.0], [[hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz], [hx, -hy, hz]]),
        ([-1.0, 0.0, 0.0], [[-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz], [-hx, -hy, -hz]]),
        ([0.0, 1.0, 0.0], [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]]),
        ([0.0, -1.0, 0.0], [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]]),
        ([0.0, 0.0, 1.0], [[hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz], [-hx, -hy, hz]]),
        ([0.0, 0.0, -1.0], [[-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz], [hx, -hy, -hz]]),
    ];

    for (n_local, corners) in faces {
        let n = xform_dir(n_local);
        let base = verts.len() as u32;
        for c in corners {
            verts.push(EntityVertex {
                pos: xform_pt(c),
                normal: n,
                color: final_color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn emit_entity_model(e: &Entity, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let hurt_flash = (e.hurt_timer / 0.35).clamp(0.0, 1.0);
    let death_roll = if e.death_timer > 0.0 {
        (e.death_timer / 0.42).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    let o = [e.pos.x as f32, e.pos.y as f32 + if death_roll > 0.0 { 0.25 } else { 0.0 }, e.pos.z as f32];
    let swing = if e.moving { e.walk_phase.sin() * 0.55 } else { 0.0 };
    let yaw = e.yaw;
    let emit = |verts: &mut Vec<EntityVertex>,
                indices: &mut Vec<u32>,
                o: [f32; 3],
                yaw: f32,
                pivot: [f32; 3],
                local_offset: [f32; 3],
                size: [f32; 3],
                limb_pitch: f32,
                col: [f32; 4]| {
        emit_part_fx(
            verts,
            indices,
            o,
            yaw,
            pivot,
            local_offset,
            size,
            limb_pitch,
            death_roll,
            hurt_flash,
            col,
        );
    };

    match e.kind {
        EntityKind::MeadowSheep => {
            let wool = match e.variant {
                0 => [0.92, 0.90, 0.86, 0.0],
                1 => [0.94, 0.87, 0.78, 0.0],
                2 => [0.76, 0.74, 0.72, 0.0],
                _ => [0.22, 0.21, 0.23, 0.0],
            };
            let skin = [0.78, 0.64, 0.54, 0.0];
            for &(lx, lz, s) in &[
                (0.28, -0.18, swing),
                (0.28, 0.18, -swing),
                (-0.28, -0.18, -swing),
                (-0.28, 0.18, swing),
            ] {
                emit(verts, indices, o, yaw, [lx, 0.45, lz], [0.0, -0.22, 0.0], [0.18, 0.45, 0.18], s, skin);
            }
            emit(verts, indices, o, yaw, [0.0, 0.76, 0.0], [0.0, 0.0, 0.0], [0.92, 0.62, 0.66], 0.0, wool);
            emit(verts, indices, o, yaw, [0.56, 0.86, 0.0], [0.0, 0.0, 0.0], [0.38, 0.36, 0.36], 0.0, skin);
        }
        EntityKind::WoodlandDeer => {
            let coat = [0.56, 0.32, 0.16, 0.0];
            let belly = [0.80, 0.66, 0.50, 0.0];
            let antler = [0.78, 0.70, 0.56, 0.0];
            for &(lx, lz, s) in &[
                (0.32, -0.16, swing * 1.1),
                (0.32, 0.16, -swing * 1.1),
                (-0.32, -0.16, -swing * 1.1),
                (-0.32, 0.16, swing * 1.1),
            ] {
                emit(verts, indices, o, yaw, [lx, 0.68, lz], [0.0, -0.34, 0.0], [0.14, 0.68, 0.14], s, coat);
            }
            emit(verts, indices, o, yaw, [0.0, 0.90, 0.0], [0.0, 0.0, 0.0], [0.95, 0.44, 0.46], 0.0, coat);
            emit(verts, indices, o, yaw, [0.38, 1.24, 0.0], [0.0, 0.0, 0.0], [0.22, 0.42, 0.22], 0.12, coat);
            emit(verts, indices, o, yaw, [0.54, 1.48, 0.0], [0.0, 0.0, 0.0], [0.36, 0.24, 0.26], 0.0, belly);
            if e.variant % 2 == 0 {
                emit(verts, indices, o, yaw, [0.46, 1.72, -0.14], [0.0, 0.0, 0.0], [0.08, 0.32, 0.08], -0.25, antler);
                emit(verts, indices, o, yaw, [0.46, 1.72, 0.14], [0.0, 0.0, 0.0], [0.08, 0.32, 0.08], -0.25, antler);
            }
        }
        EntityKind::ForestFox => {
            let fur = if e.variant == 0 {
                [0.86, 0.34, 0.12, 0.0]
            } else {
                [0.88, 0.46, 0.18, 0.0]
            };
            let white = [0.95, 0.94, 0.90, 0.0];
            for &(lx, lz, s) in &[
                (0.22, -0.11, swing * 1.2),
                (0.22, 0.11, -swing * 1.2),
                (-0.22, -0.11, -swing * 1.2),
                (-0.22, 0.11, swing * 1.2),
            ] {
                emit(verts, indices, o, yaw, [lx, 0.26, lz], [0.0, -0.13, 0.0], [0.10, 0.26, 0.10], s, [0.16, 0.14, 0.14, 0.0]);
            }
            emit(verts, indices, o, yaw, [0.0, 0.40, 0.0], [0.0, 0.0, 0.0], [0.64, 0.28, 0.30], 0.0, fur);
            emit(verts, indices, o, yaw, [0.42, 0.50, 0.0], [0.0, 0.0, 0.0], [0.28, 0.24, 0.28], 0.0, fur);
            emit(verts, indices, o, yaw, [-0.48, 0.42, 0.0], [0.0, 0.0, 0.0], [0.38, 0.18, 0.18], 0.22, fur);
            emit(verts, indices, o, yaw, [-0.70, 0.47, 0.0], [0.0, 0.0, 0.0], [0.14, 0.16, 0.16], 0.22, white);
        }
        EntityKind::SkySongbird => {
            let plumage = match e.variant {
                0 => [0.28, 0.62, 0.94, 0.0],
                1 => [0.96, 0.58, 0.22, 0.0],
                2 => [0.96, 0.84, 0.32, 0.0],
                _ => [0.92, 0.95, 0.98, 0.0],
            };
            let flap = e.wing_phase.sin() * 0.72;
            emit(verts, indices, o, yaw, [0.0, 0.15, 0.0], [0.0, 0.0, 0.0], [0.36, 0.20, 0.22], 0.0, plumage);
            emit(verts, indices, o, yaw, [0.22, 0.24, 0.0], [0.0, 0.0, 0.0], [0.18, 0.16, 0.18], 0.0, plumage);
            emit(verts, indices, o, yaw, [0.34, 0.22, 0.0], [0.0, 0.0, 0.0], [0.12, 0.06, 0.06], 0.0, [0.95, 0.68, 0.18, 0.0]);
            emit(verts, indices, o, yaw, [0.0, 0.20, -0.22], [0.0, 0.0, -0.14], [0.24, 0.05, 0.32], flap, plumage);
            emit(verts, indices, o, yaw, [0.0, 0.20, 0.22], [0.0, 0.0, 0.14], [0.24, 0.05, 0.32], -flap, plumage);
        }
        EntityKind::Villager => {
            let robe = match e.variant {
                0 => [0.54, 0.30, 0.20, 0.0],
                1 => [0.20, 0.48, 0.42, 0.0],
                _ => [0.46, 0.34, 0.58, 0.0],
            };
            let skin = [0.84, 0.66, 0.52, 0.0];
            let hat = [0.76, 0.62, 0.34, 0.0];
            emit(verts, indices, o, yaw, [0.0, 0.68, -0.11], [0.0, -0.34, 0.0], [0.20, 0.68, 0.20], swing, [0.28, 0.22, 0.18, 0.0]);
            emit(verts, indices, o, yaw, [0.0, 0.68, 0.11], [0.0, -0.34, 0.0], [0.20, 0.68, 0.20], -swing, [0.28, 0.22, 0.18, 0.0]);
            emit(verts, indices, o, yaw, [0.0, 1.05, 0.0], [0.0, 0.0, 0.0], [0.28, 0.74, 0.44], 0.0, robe);
            emit(verts, indices, o, yaw, [0.0, 1.32, -0.30], [0.0, -0.28, 0.0], [0.16, 0.56, 0.16], -swing * 0.7, robe);
            emit(verts, indices, o, yaw, [0.0, 1.32, 0.30], [0.0, -0.28, 0.0], [0.16, 0.56, 0.16], swing * 0.7, robe);
            emit(verts, indices, o, yaw, [0.0, 1.66, 0.0], [0.0, 0.0, 0.0], [0.38, 0.42, 0.38], 0.0, skin);
            emit(verts, indices, o, yaw, [0.0, 1.90, 0.0], [0.0, 0.0, 0.0], [0.56, 0.10, 0.56], 0.0, hat);
        }
        EntityKind::EmberWisp | EntityKind::StarlightWisp => {
            let core_col = if e.kind == EntityKind::EmberWisp {
                [1.0, 0.45, 0.12, 3.4]
            } else {
                [0.48, 0.92, 1.0, 3.2]
            };
            let orbit = e.wing_phase * 0.35;
            emit(verts, indices, o, orbit, [0.0, 0.35, 0.0], [0.0, 0.0, 0.0], [0.36, 0.36, 0.36], 0.25, core_col);
            emit(verts, indices, o, -orbit * 1.4, [0.32, 0.42, 0.0], [0.0, 0.0, 0.0], [0.14, 0.14, 0.14], 0.0, core_col);
            emit(verts, indices, o, -orbit * 1.4, [-0.32, 0.28, 0.0], [0.0, 0.0, 0.0], [0.14, 0.14, 0.14], 0.0, core_col);
        }
    }
}
